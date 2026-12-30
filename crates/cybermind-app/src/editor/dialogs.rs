//! Modal dialogs: search, command palette, templates, export and shortcuts.

use cybermind_core::export::Format;
use cybermind_core::templates::TEMPLATES;
use cybermind_core::xmind::Report;
use cybermind_core::{Theme, TopicId};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Focusable, FontWeight, MouseButton, Window, div, px};

use super::Editor;
use super::panels::shortcut;
use crate::commands::{COMMANDS, Command, Group};
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, hsla, icon_button};

const MAX_RESULTS: usize = 12;

pub enum Dialog {
    Search {
        kind: SearchKind,
        /// Highlighted result.
        index: usize,
    },
    Templates,
    Export,
    Shortcuts,
    Update,
    /// Who can use the open map.
    Share,
    /// Opens a map of someone else.
    Join,
    /// What of an opened file is not on the map.
    Report(Report),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    Commands,
    Topics,
    /// To link the selected topics to.
    Sheets,
}

impl Dialog {
    pub fn commands() -> Self {
        Dialog::Search {
            kind: SearchKind::Commands,
            index: 0,
        }
    }

    pub fn sheets() -> Self {
        Dialog::Search {
            kind: SearchKind::Sheets,
            index: 0,
        }
    }

    pub fn topics() -> Self {
        Dialog::Search {
            kind: SearchKind::Topics,
            index: 0,
        }
    }
}

#[derive(Clone, Copy)]
enum Hit {
    Command(Command),
    Topic(TopicId),
    Sheet(usize),
}

/// Every word of the query must appear; matches at the start come first.
fn score(text: &str, query: &str) -> Option<usize> {
    let text = text.to_lowercase();
    let mut total = 0;
    for word in query.to_lowercase().split_whitespace() {
        total += text.find(word)?;
    }
    Some(total)
}

impl Editor {
    pub(super) fn open_dialog(
        &mut self,
        dialog: Dialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.title_edit.is_some() {
            self.finish_editing(window, cx);
        }
        if matches!(dialog, Dialog::Search { .. }) {
            self.fields
                .query
                .update(cx, |field, cx| field.set_text("", cx));
            window.focus(&self.fields.query.focus_handle(cx), cx);
        }
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn hits(&self, kind: SearchKind, query: &str) -> Vec<(Hit, String)> {
        let mut hits: Vec<(usize, Hit, String)> = match kind {
            SearchKind::Commands => COMMANDS
                .iter()
                .filter(|entry| entry.group != Group::Navigate)
                .filter(|entry| entry.command != Command::Palette)
                .filter(|entry| entry.command.fits(self.kind()) && self.offers(entry.command))
                .filter_map(|entry| {
                    let hit = Hit::Command(entry.command);
                    let name = entry.command.name(self.kind());
                    Some((score(name, query)?, hit, name.to_owned()))
                })
                .collect(),
            SearchKind::Topics => {
                let sheet = self.current();
                let search = |id: TopicId| {
                    let content = sheet.content(id);
                    let title = content.caption().replace('\n', " ");
                    let labels = content.labels.join(" ");
                    // Titles win over labels, labels over notes.
                    let rank = score(&title, query)
                        .or_else(|| Some(score(&labels, query)? + 1_000))
                        .or_else(|| Some(score(&content.note, query)? + 100_000))?;
                    Some((rank, Hit::Topic(id), title))
                };
                let all = if sheet.is_diagram() {
                    sheet.shapes()
                } else {
                    sheet.all()
                };
                all.into_iter().filter_map(search).collect()
            }
            SearchKind::Sheets => {
                let sheets = self.history.document().sheets.iter().enumerate();
                let others = sheets.filter(|(index, _)| *index != self.sheet);
                let hit = |(index, sheet): (usize, &cybermind_core::Sheet)| {
                    let rank = score(&sheet.title, query)?;
                    Some((rank, Hit::Sheet(index), sheet.title.clone()))
                };
                others.filter_map(hit).collect()
            }
        };
        hits.sort_by_key(|(rank, ..)| *rank);
        hits.truncate(MAX_RESULTS);
        hits.into_iter().map(|(_, hit, name)| (hit, name)).collect()
    }

    pub(super) fn query_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = field.read(cx).text().to_owned();
        let Some(Dialog::Search { kind, index }) = &self.dialog else {
            return;
        };
        let (kind, current) = (*kind, *index);
        let hits = self.hits(kind, &query);
        let next = match event {
            InputEvent::Changed => 0,
            InputEvent::Next | InputEvent::Tab => (current + 1) % hits.len().max(1),
            InputEvent::Previous => (current + hits.len().max(1) - 1) % hits.len().max(1),
            InputEvent::Submit => {
                if let Some((hit, _)) = hits.get(current) {
                    self.choose(*hit, window, cx);
                }
                return;
            }
            InputEvent::Cancel => return self.close_dialog(window, cx),
        };
        self.dialog = Some(Dialog::Search { kind, index: next });
        cx.notify();
    }

    fn choose(&mut self, hit: Hit, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        match hit {
            Hit::Command(command) => self.run(command, window, cx),
            Hit::Topic(id) => self.go_to(id, cx),
            Hit::Sheet(index) => self.link_to_sheet(index, cx),
        }
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn render_dialog(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (title, width, body) = match self.dialog.as_ref()? {
            Dialog::Search { kind, index } => {
                let title = match kind {
                    SearchKind::Commands => "Commands",
                    SearchKind::Topics if self.current().is_sequence() => "Find step",
                    SearchKind::Topics if self.in_diagram() => "Find shape",
                    SearchKind::Topics => "Find topic",
                    SearchKind::Sheets => "Link to sheet",
                };
                (title, 520., self.search_body(*kind, *index, palette, cx))
            }
            Dialog::Templates => ("New map", 640., self.templates_body(palette, cx)),
            Dialog::Export => ("Export", 640., self.export_body(palette, cx)),
            Dialog::Report(report) => (
                "Not everything is shown",
                460.,
                report_body(report, palette),
            ),
            Dialog::Update => ("New version", 460., self.update_body(palette, cx)),
            Dialog::Share => ("Share", 560., self.share_body(palette, cx)),
            Dialog::Join => ("Open shared map", 520., self.join_body(palette, cx)),
            Dialog::Shortcuts => ("Keyboard shortcuts", 830., shortcuts_body(palette, cx)),
        };
        let close = cx.listener(|this: &mut Self, _: &gpui::ClickEvent, window, cx| {
            this.close_dialog(window, cx);
        });
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(icon_button("close", "x", "Close", false, palette, close));
        // Low windows have no room for all of it.
        let body = div()
            .id("dialog-body")
            .debug_selector(|| "dialog-body".into())
            .min_h_0()
            .overflow_y_scroll()
            .child(body);
        let card = div()
            .id("dialog")
            .debug_selector(|| "dialog".into())
            .w(px(width))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(13.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .shadow_xl()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_dialog(window, cx)))
            .child(header)
            .child(body);
        Some(
            div()
                .absolute()
                .size_full()
                .top_0()
                .left_0()
                .flex()
                .items_start()
                .justify_center()
                .px(px(20.))
                .py(px(70.))
                .bg(palette.shadow)
                .occlude()
                .child(card),
        )
    }

    fn search_body(
        &self,
        kind: SearchKind,
        index: usize,
        palette: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let query = self.fields.query.read(cx).text().to_owned();
        let hits = self.hits(kind, &query);
        let empty = hits.is_empty();
        let rows = hits.into_iter().enumerate().map(|(row, (hit, name))| {
            let keys = match hit {
                Hit::Command(command) => shortcut(command, cx),
                Hit::Topic(id) => self.breadcrumb(id),
                Hit::Sheet(_) => String::new(),
            };
            div()
                .id(("hit", row))
                .flex()
                .gap(px(14.))
                .justify_between()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(row == index, |item| item.bg(palette.active))
                .hover(|style| style.bg(palette.hover))
                .child(div().min_w_0().truncate().child(name))
                .child(
                    div()
                        .flex_none()
                        .max_w(px(220.))
                        .truncate()
                        .text_color(palette.muted)
                        .child(keys),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.choose(hit, window, cx)))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(self.field_box(&self.fields.query, palette))
            .child(div().children(rows).when(empty, |list| {
                list.p(px(10.))
                    .text_color(palette.muted)
                    .child("Nothing found")
            }))
            .into_any_element()
    }

    fn breadcrumb(&self, id: TopicId) -> String {
        let sheet = self.current();
        let mut path = sheet.ancestors(id);
        path.retain(|id| !(sheet.is_diagram() && *id == sheet.root));
        path.truncate(2);
        path.reverse();
        let titles = path
            .iter()
            .map(|id| sheet.content(*id).caption().replace('\n', " "));
        titles.collect::<Vec<_>>().join(" › ")
    }

    fn templates_body(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let cards = TEMPLATES.iter().map(|template| {
            let document = template.document();
            let colors = &Theme::by_id(&document.sheets[0].theme).branches;
            tile(template.name, palette)
                .child(
                    div().flex().gap(px(4.)).children(
                        colors
                            .iter()
                            .take(5)
                            .map(|c| div().size(px(12.)).rounded(px(6.)).bg(hsla(*c))),
                    ),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(template.name))
                .child(div().text_color(palette.muted).child(template.description))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_dialog(window, cx);
                    this.new_document(template.document(), cx);
                }))
        });
        let warning = self.unsaved.then(|| {
            div().text_color(palette.muted).child(
                "The open map has unsaved changes. A new map replaces it; Undo brings it back.",
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(warning)
            .child(div().flex().flex_wrap().gap(px(10.)).children(cards))
            .into_any_element()
    }

    /// Starts a new map as an undoable change, so nothing unsaved is lost.
    fn new_document(&mut self, document: cybermind_core::Document, cx: &mut Context<Self>) {
        if self.is_sharing_now(cx) {
            return;
        }
        self.stop_answer(cx);
        self.clipboard_leaves_document();
        self.leave_shared(false);
        self.history.change(|current| *current = document);
        self.file_name.clear();
        self.path = None;
        self.show_sheet(0, cx);
        self.document_changed(cx);
    }

    fn export_body(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let formats = Format::ALL.into_iter();
        let formats = formats.filter(|format| format.fits(self.current()));
        let in_diagram = self.in_diagram();
        let cards = formats.map(|format| {
            let name = match format {
                // Each kind of diagram has its own text.
                Format::MermaidFlowchart if in_diagram => "Mermaid",
                _ => format.name(),
            };
            let copy = icon_button(
                "copy",
                "copy",
                "Copy to clipboard",
                false,
                palette,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_dialog(window, cx);
                    this.copy_export(format, cx);
                }),
            );
            tile(name, palette)
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(
                            div()
                                .text_color(palette.muted)
                                .child(format!(".{}", format.extension())),
                        ),
                )
                .when(format.is_text(), |card| card.child(copy))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_dialog(window, cx);
                    this.save_as(format, cx);
                }))
        });
        let scope = if self.focus.is_some() {
            "Exports the focused branch. CyberMind and XMind files always contain every sheet."
        } else {
            "Exports this sheet. CyberMind and XMind files contain every sheet."
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().text_color(palette.muted).child(scope))
            .child(div().flex().flex_wrap().gap(px(10.)).children(cards))
            .into_any_element()
    }
}

fn tile(id: &'static str, palette: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w(px(193.))
        .min_h(px(54.))
        .p(px(11.))
        .flex()
        .flex_col()
        .gap(px(5.))
        .rounded(px(9.))
        .border_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover).border_color(palette.accent))
        // Clicks inside must not count as clicks on what is behind.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn report_body(report: &Report, palette: Palette) -> AnyElement {
    let list = |text: &'static str, kinds: &std::collections::BTreeMap<&'static str, usize>| {
        let rows = kinds.iter().map(|(kind, count)| {
            div()
                .flex()
                .justify_between()
                .px(px(10.))
                .child(*kind)
                .child(div().text_color(palette.muted).child(count.to_string()))
        });
        let list = div().flex().flex_col().gap(px(6.));
        (!kinds.is_empty()).then(|| list.child(text).children(rows.collect::<Vec<_>>()))
    };
    let from_xmind = !report.hidden.is_empty() || !report.lost.is_empty();
    let skipped = (!report.skipped.is_empty()).then(|| {
        let lines = report.skipped.iter();
        let lines = lines.map(|line| {
            div()
                .px(px(10.))
                .text_color(palette.muted)
                .child(line.clone())
        });
        div()
            .id("skipped")
            .flex()
            .flex_col()
            .gap(px(6.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .child("These parts of the diagram text are not supported and were left out:")
            .children(lines)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .children(list(
            "This map contains parts that CyberMind cannot show yet. They are kept, and return \
             when you export the map to XMind:",
            &report.hidden,
        ))
        .children(list(
            "These parts could not be read and are missing. The file you opened is unchanged:",
            &report.lost,
        ))
        .children(skipped)
        .children(from_xmind.then(|| {
            div()
                .text_color(palette.muted)
                .child("Colours and layout can also differ from XMind.")
        }))
        .into_any_element()
}

fn shortcuts_body(palette: Palette, cx: &App) -> AnyElement {
    let entries = COMMANDS.iter().filter(|entry| !entry.keys.is_empty());
    let rows = entries.map(|entry| {
        div()
            .flex()
            .justify_between()
            .w(px(245.))
            .child(entry.name)
            .child(
                div()
                    .text_color(palette.muted)
                    .child(shortcut(entry.command, cx)),
            )
    });
    div()
        .id("shortcuts-list")
        .flex()
        .flex_wrap()
        .gap_x(px(24.))
        .gap_y(px(7.))
        .max_h(px(560.))
        .overflow_y_scroll()
        .children(rows)
        .into_any_element()
}
