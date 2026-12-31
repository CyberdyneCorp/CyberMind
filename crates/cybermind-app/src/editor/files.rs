//! Opening, saving, exporting and the session that survives a restart.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use cybermind_core::export::{Format, board, export};
use cybermind_core::{Document, Theme, import};
use gpui::{AppContext, ClipboardItem, Context, Window};
use serde::{Deserialize, Serialize};

use super::Editor;
use super::book::Book;
use super::dialogs::Dialog;
use super::sharing::{Recent, Stored};
use super::stage::Settings;
use crate::platform::{self, OpenedFile, SavedFile};

/// What is stored between runs, so closing the window or tab loses nothing.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub document: String,
    pub file_name: String,
    pub path: Option<PathBuf>,
    pub unsaved: bool,
    /// Themes the user made.
    pub themes: Vec<Theme>,
    /// The model of the assistant.
    pub model: String,
    /// Other assistants may use the open map.
    pub live: bool,
    /// How to present.
    pub stage: Settings,
    /// The user does not want to look for updates at every start.
    pub skip_updates: bool,
    /// The open map, if several people edit it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<Stored>,
    /// Shared maps that were open before.
    pub recent: Vec<Recent>,
}

impl Session {
    pub async fn load() -> Option<Session> {
        let mut session: Session = serde_json::from_str(&platform::load_session().await?).ok()?;
        session.themes.retain(|theme| theme.validate().is_ok());
        Some(session)
    }
}

fn written(document: Document, mut session: Session) -> Result<String> {
    session.document = serde_json::to_string(&document)?;
    Ok(serde_json::to_string(&session)?)
}

/// A tour of the app, for people who only have a look at it in the browser.
const WELCOME: &str = include_str!("welcome.md");
/// A small map to start from, for people who installed the app.
const GREAT_IDEA: &str = include_str!("great_idea.md");

/// The map shown on the very first start.
pub fn first_map() -> Document {
    let is_web = cfg!(target_family = "wasm");
    read_outline(if is_web { WELCOME } else { GREAT_IDEA })
}

fn read_outline(outline: &str) -> Document {
    import::open("Map 1.md", outline.as_bytes()).expect("the first map is valid")
}

impl Editor {
    pub(super) fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        // Tests must not overwrite the user's session.
        if cfg!(test) {
            return;
        }
        let timer = cx.background_executor().timer(Duration::from_millis(800));
        // Others may change a shared map all the time, so there the first timer
        // counts. Replacing the task cancels the previous one.
        if self.autosave_due && self.history.shared().is_some() {
            return;
        }
        self.autosave_due = true;
        self.autosave = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let session = this.update(cx, |this, _| {
                this.autosave_due = false;
                this.session()
            });
            let Ok((document, session)) = session else {
                return;
            };
            // Maps with many images take a while to write.
            let text = cx.background_spawn(async move { written(document, session) });
            let stored = match text.await {
                Ok(text) => platform::store_session(text).await,
                Err(error) => Err(error),
            };
            if let Err(error) = stored {
                let message = format!("Autosave failed: {error:#}");
                this.update(cx, |this, cx| this.show_message(message, cx))
                    .ok();
            }
        }));
    }

    /// What to restore next time, with the document still to be written.
    pub(super) fn session(&self) -> (Document, Session) {
        let session = Session {
            document: String::new(),
            file_name: self.file_name.clone(),
            path: self.path.clone(),
            unsaved: self.unsaved,
            themes: self.themes.clone(),
            model: self.assistant.model.id.to_owned(),
            live: self.live.is_some(),
            stage: self.stage_settings,
            skip_updates: !self.updates.automatic,
            shared: self.stored(),
            recent: self.sharing.recent.clone(),
        };
        let document = match self.history.shared() {
            Some(live) => live.settled_document(),
            None => self.history.document(),
        };
        (document.clone(), session)
    }

    pub(super) fn session_text(&self) -> Result<String> {
        let (document, session) = self.session();
        written(document, session)
    }

    /// Name without extension, falling back to the central topic.
    pub(super) fn document_name(&self) -> String {
        let stem = self.file_name.rsplit_once('.').map(|(stem, _)| stem);
        let name = stem.unwrap_or(&self.file_name).trim();
        if !name.is_empty() {
            return name.to_owned();
        }
        let first = &self.history.document().sheets[0];
        let title = if first.is_diagram() {
            &first.title
        } else {
            &first.content(first.root).title
        };
        let title: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_".contains(c) {
                    c
                } else {
                    ' '
                }
            })
            .take(60)
            .collect();
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            "Untitled".to_owned()
        } else {
            title
        }
    }

    pub(super) fn replace_document(
        &mut self,
        document: Document,
        file_name: String,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.stop_answer(cx);
        self.pending = None;
        self.clipboard_leaves_document();
        if self.leave_shared(false) || self.unsaved {
            // Undo brings back what was never saved.
            let old = self.history.document().clone();
            self.history.change(|current| *current = document.clone());
            self.replaced = Some((old, document));
        } else {
            self.history = Book::new(document);
            self.replaced = None;
        }
        self.file_name = file_name;
        self.path = path;
        self.unsaved = false;
        self.show_sheet(0, cx);
        self.schedule_autosave(cx);
    }

    pub(super) fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = platform::pick_file(cx, &import::EXTENSIONS);
        cx.spawn_in(window, async move |this, cx| {
            let picked = picked.await.transpose();
            if let Some(opened) = picked {
                this.update_in(cx, |this, window, cx| this.opened(opened, window, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn opened(
        &mut self,
        file: Result<OpenedFile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let document = file.and_then(|file| {
            let (document, report) = import::open_with_report(&file.name, &file.bytes)?;
            Ok((document, report, file))
        });
        match document {
            Ok(_) if self.is_sharing_now(cx) => {}
            Ok((document, report, file)) => {
                // Imported formats are saved as new CyberMind files.
                let native = file.name.ends_with(".cybermind");
                let had_changes = self.unsaved;
                let path = file.path.filter(|_| native);
                self.close_dialog(window, cx);
                self.replace_document(document, file.name, path, cx);
                if had_changes {
                    self.show_message("Undo brings back the map that was not saved", cx);
                }
                if !report.is_empty() {
                    self.open_dialog(Dialog::Report(report), window, cx);
                }
            }
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        self.keep_changes(cx);
        if self.history.shared().is_some() {
            let text = "Everyone's changes are saved all the time. “Save As” makes a file";
            return self.show_message(text, cx);
        }
        let Some(path) = self.path.clone() else {
            return self.save_as(Format::CyberMind, cx);
        };
        let result = export(self.history.document(), 0, None, Format::CyberMind)
            .and_then(|bytes| platform::write_file(&path, &bytes));
        match result {
            Ok(()) => {
                self.unsaved = false;
                self.schedule_autosave(cx);
                self.show_message(format!("Saved {}", self.file_name), cx);
            }
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }

    fn exported(&self, format: Format) -> Result<Vec<u8>> {
        if format.is_board() {
            return board(self.current(), self.focus, self.grouping(), format);
        }
        export(self.history.document(), self.sheet, self.focus, format)
    }

    /// Writes any format to a place the user chooses.
    pub(super) fn save_as(&mut self, format: Format, cx: &mut Context<Self>) {
        let bytes = self.exported(format);
        let bytes = match bytes {
            Ok(bytes) => bytes,
            Err(error) => return self.show_message(format!("Export failed: {error:#}"), cx),
        };
        let saved = self.history.document().clone();
        let name = format!("{}.{}", self.document_name(), format.extension());
        let done = platform::save_as(cx, &name, bytes);
        cx.spawn(async move |this, cx| {
            let result = done.await;
            this.update(cx, |this, cx| this.saved(result, format, &saved, cx))
                .ok();
        })
        .detach();
    }

    fn saved(
        &mut self,
        result: Result<Option<SavedFile>>,
        format: Format,
        saved: &Document,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(None) => {}
            Ok(Some(file)) => {
                let missing = self.not_included(format);
                self.show_message(format!("Saved {}{missing}", file.name), cx);
                // A file of a shared map is only a copy.
                if format == Format::CyberMind && self.history.shared().is_none() {
                    self.file_name = file.name;
                    self.path = file.path;
                    // The map may have changed while the dialog was open.
                    self.unsaved = self.history.document() != saved;
                    self.schedule_autosave(cx);
                }
            }
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }

    /// Added to messages, so nobody misses something only later.
    fn not_included(&self, format: Format) -> String {
        let missing = self.history.shared().map_or(0, |live| live.missing_files());
        if missing > 0 {
            return format!(". {missing} pictures or files have not arrived yet and are missing");
        }
        if let Some(note) = format.missing(self.history.document(), self.current()) {
            return format!(". {note}");
        }
        let mut topics = self.current().topics.values();
        if !format.has_images() && topics.any(|topic| topic.content.image.is_some()) {
            ". This format has no images.".to_owned()
        } else {
            String::new()
        }
    }

    pub(super) fn copy_export(&mut self, format: Format, cx: &mut Context<Self>) {
        let text = self
            .exported(format)
            .and_then(|bytes| Ok(String::from_utf8(bytes)?));
        match text {
            Ok(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                let missing = self.not_included(format);
                self.show_message(format!("{} copied{missing}", format.name()), cx);
            }
            Err(error) => self.show_message(format!("Export failed: {error:#}"), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(document: &Document) -> Vec<&str> {
        let sheet = &document.sheets[0];
        let topics = &sheet.topic(sheet.root).children;
        let ids = std::iter::once(&sheet.root).chain(topics);
        ids.map(|id| sheet.content(*id).title.as_str()).collect()
    }

    #[test]
    fn the_desktop_app_starts_with_a_simple_map() {
        let expected = ["Great Idea", "Idea 1", "Idea 2", "Idea 3", "Idea 4"];
        assert_eq!(titles(&first_map()), expected);
    }

    #[test]
    fn the_browser_starts_with_a_tour() {
        assert_eq!(
            titles(&read_outline(WELCOME))[..2],
            ["CyberMind", "Start here"]
        );
    }
}
