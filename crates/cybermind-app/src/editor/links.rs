//! Where topics lead, attached files, and callouts.

use cybermind_core::{Attachment, Callout, Target, TopicId};
use gpui::prelude::*;
use gpui::{Context, Div, Focusable, Window, div, px};

use super::{Connect, Editor, Selection};
use crate::commands::Command;
use crate::platform;
use crate::ui::{Palette, icon, icon_button, row, section};

impl Editor {
    pub(super) fn open_link(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.primary() {
            self.follow(id, cx);
        }
    }

    /// Opens the page, topic or file a topic leads to.
    pub(super) fn follow(&mut self, id: TopicId, cx: &mut Context<Self>) {
        match self.current().content(id).link.clone() {
            Some(Target::Address(address)) => self.follow_address(address.trim(), cx),
            Some(Target::Topic { topic }) => self.go_to(topic, cx),
            Some(Target::File(file)) => self.save_attachment(file, cx),
            Some(Target::Sheet { sheet }) => match self.history.document().sheet_with_id(sheet) {
                Some(index) => self.show_sheet(index, cx),
                None => self.show_message("The linked sheet does not exist any more", cx),
            },
            None => self.show_message("There is no link here", cx),
        }
    }

    /// Opens a web or mail link. Files from other people can contain any URL,
    /// so other schemes are not handed to the system.
    pub(super) fn follow_address(&mut self, link: &str, cx: &mut Context<Self>) {
        let lower = link.to_ascii_lowercase();
        let safe = ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| lower.starts_with(scheme));
        if safe {
            cx.open_url(link);
        } else if !link.is_empty() && !lower.contains(':') {
            cx.open_url(&format!("https://{link}"));
        } else if !link.is_empty() {
            self.show_message("Only web and mail links can be opened", cx);
        }
    }

    /// Shows a topic of this sheet, wherever it is.
    pub(super) fn go_to(&mut self, id: TopicId, cx: &mut Context<Self>) {
        let focus = self.focus;
        if focus.is_some_and(|f| f != id && !self.current().is_ancestor(f, id)) {
            self.focus = None;
        }
        self.timeline = None;
        self.edit(cx, |sheet| sheet.reveal(id));
        self.relayout(true);
        self.select_topic(id, cx);
        self.center_on(id, cx);
    }

    /// Like a relationship: two selected topics, or one and a click.
    pub(super) fn connect(&mut self, kind: Connect, window: &mut Window, cx: &mut Context<Self>) {
        match self.topics() {
            [from, to] => {
                let (from, to) = (*from, *to);
                self.connect_to(kind, from, to, window, cx);
            }
            [from] => {
                self.connecting = Some((kind, *from));
                let hint = match kind {
                    Connect::Line => "Click what to connect to",
                    Connect::Link => "Click what to link to",
                };
                self.show_message(hint, cx);
            }
            _ => self.show_message("Select one or two to connect", cx),
        }
    }

    pub(super) fn connect_to(
        &mut self,
        kind: Connect,
        from: TopicId,
        to: TopicId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connecting = None;
        match kind {
            Connect::Line if self.in_diagram() => self.join(from, to, window, cx),
            Connect::Line => {
                if self.edit(cx, |sheet| sheet.relate(from, to)) {
                    let index = self.current().relationships.len() - 1;
                    self.select(Selection::Relationship(index), cx);
                }
            }
            Connect::Link => {
                if self.edit(cx, |sheet| sheet.link_topics(from, to)) {
                    self.select(Selection::Topics(vec![from]), cx);
                    self.show_message("Linked. Click the small arrow to go there.", cx);
                }
            }
        }
    }

    /// Makes the selected topics lead to a sheet of this file.
    pub(super) fn link_to_sheet(&mut self, index: usize, cx: &mut Context<Self>) {
        let ids = self.topics().to_vec();
        let current = self.sheet;
        let (_, changed) = self.history.change(|document| {
            let sheet = document.sheet_id(index);
            for id in ids {
                document.sheets[current].edit(id, |content| {
                    content.link = Some(Target::Sheet { sheet });
                });
            }
        });
        if changed {
            self.document_changed(cx);
        }
    }

    // ---- files ---------------------------------------------------------

    pub(super) fn attach_file(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.primary() else {
            return self.show_message("Select a topic for the file", cx);
        };
        let sheet = self.sheet;
        let picked = platform::pick_file(cx, &[]);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Some(file)) if this.sheet == sheet => {
                    this.attach(id, &file.name, file.bytes, cx);
                }
                Ok(_) => {}
                Err(error) => this.show_message(format!("{error:#}"), cx),
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn attach(
        &mut self,
        id: TopicId,
        name: &str,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        match Attachment::new(name, bytes) {
            Ok(file) => {
                let message = format!("Attached {} ({})", file.name, file.size());
                self.edit(cx, |sheet| {
                    sheet.edit(id, |content| content.link = Some(Target::File(file)));
                });
                self.show_message(message, cx);
            }
            Err(error) => self.show_message(format!("The file was not attached: {error:#}"), cx),
        }
    }

    /// Attached files can come from anyone, so they are saved, never opened.
    fn save_attachment(&mut self, file: Attachment, cx: &mut Context<Self>) {
        let done = platform::save_as(cx, &file.name, file.data.to_vec());
        cx.spawn(async move |this, cx| {
            let message = match done.await {
                Ok(Some(saved)) => format!("Saved {}", saved.name),
                Ok(None) => return,
                Err(error) => format!("{error:#}"),
            };
            this.update(cx, |this, cx| this.show_message(message, cx))
                .ok();
        })
        .detach();
    }

    // ---- callouts ------------------------------------------------------

    pub(super) fn add_callout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.primary() else {
            return self.show_message("Select a topic for the callout", cx);
        };
        self.edit(cx, |sheet| {
            sheet.edit(id, |content| {
                content.callouts.push(Callout {
                    title: "Callout".to_owned(),
                    original: None,
                });
            });
        });
        let index = self.current().content(id).callouts.len() - 1;
        self.select(Selection::Callout(id, index), cx);
        self.edit_caption(window, cx);
    }

    /// Starts typing the text of the selected callout, line or frame.
    pub(super) fn edit_caption(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_inspector = true;
        self.zen = false;
        let caption = &self.fields.caption;
        caption.update(cx, |field, cx| field.select_everything(cx));
        window.focus(&caption.focus_handle(cx), cx);
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn link_section(&self, id: TopicId, palette: Palette, cx: &Context<Self>) -> Div {
        let sheet = self.current();
        let (name, picture) = match &sheet.content(id).link {
            None | Some(Target::Address(_)) => {
                return section("Link", palette)
                    .child(self.field_box(&self.fields.link, palette))
                    .child(
                        row()
                            .child(self.command_button(Command::LinkTopic, palette, cx))
                            .child(self.command_button(Command::LinkSheet, palette, cx))
                            .child(self.command_button(Command::AttachFile, palette, cx)),
                    );
            }
            Some(Target::Topic { topic }) => {
                let title = sheet.content(*topic).caption().replace('\n', " ");
                (title, "corner-down-right")
            }
            Some(Target::Sheet { sheet }) => {
                let document = self.history.document();
                let index = document.sheet_with_id(*sheet);
                let title = index.map(|index| document.sheets[index].title.clone());
                let title = title.unwrap_or_else(|| "Deleted sheet".to_owned());
                (title, "map")
            }
            Some(Target::File(file)) => (format!("{} ({})", file.name, file.size()), "paperclip"),
        };
        let target = div()
            .id("target")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(7.))
            .p(px(8.))
            .rounded(px(7.))
            .border_1()
            .border_color(palette.border)
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .child(icon(picture, 15., palette.accent))
            .child(div().min_w_0().truncate().child(name))
            .on_click(cx.listener(move |this, _, _, cx| this.follow(id, cx)));
        let remove = icon_button(
            "unlink",
            "x",
            "Remove Link",
            false,
            palette,
            cx.listener(|this, _, _, cx| this.edit_selected(cx, |content| content.link = None)),
        );
        section("Link", palette).child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(target)
                .child(remove),
        )
    }
}
