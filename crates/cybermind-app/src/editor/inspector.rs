//! The format panel on the right.

use cybermind_core::diagram::{Connector, Direction, Kind, LineKind, Mark, RELATIONS, Route, Row};
use cybermind_core::xmind::hidden_in;
use cybermind_core::{Color, Content, Date, Flag, Shape, Structure, TopicStyle};
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, Entity, Focusable, SharedString, Window, div, px};

use super::{Editor, Selection};
use crate::commands::Command;
use crate::platform;
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, Tooltip, chip, hsla, icon, icon_button, row, section};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Style,
    Markers,
    Notes,
    Map,
}

pub(super) const SWATCHES: [u32; 14] = [
    0xffffff, 0x1f222b, 0x7a7f8a, 0xe5484d, 0xf0702b, 0xe0a100, 0x30a46c, 0x0d9b8a, 0x2f7fe0,
    0x5b5bd6, 0x8e4ec6, 0xd6409f, 0xfde9c8, 0xd9ecff,
];

const STICKERS: [&str; 24] = [
    "💡", "🚀", "🎯", "🔥", "✅", "❌", "⚠️", "❓", "📌", "📅", "💰", "📈", "🧠", "🛠️", "🐞", "🔒",
    "👍", "👎", "🎉", "❤️", "☕", "🌍", "📚", "🏆",
];

/// Which colour of a topic a swatch row changes.
#[derive(Clone, Copy)]
enum ColorOf {
    Fill,
    Text,
    Branch,
}

impl ColorOf {
    fn slot(self, style: &mut TopicStyle) -> &mut Option<Color> {
        match self {
            ColorOf::Fill => &mut style.fill,
            ColorOf::Text => &mut style.text,
            ColorOf::Branch => &mut style.branch,
        }
    }
}

fn parse_labels(text: &str) -> Vec<String> {
    let labels = text.split(',').map(str::trim);
    labels
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `Some(None)` for an empty text, and `None` while a date is being typed.
fn parse_date(text: &str) -> Option<Option<Date>> {
    match text.trim() {
        "" => Some(None),
        text => text.parse().ok().map(Some),
    }
}

/// The two dates of a task.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Start,
    Due,
}

impl End {
    fn of(self, content: &Content) -> Option<Date> {
        match self {
            End::Start => content.start,
            End::Due => content.due,
        }
    }

    fn set(self, content: &mut Content, date: Option<Date>) {
        match self {
            End::Start => content.set_start(date),
            End::Due => content.set_due(date),
        }
    }
}

impl Editor {
    // ---- text fields ---------------------------------------------------

    /// Shows the values of the selection in the text fields. Fields the user
    /// is typing in already match, so this never disturbs them.
    pub(super) fn sync_fields(&mut self, cx: &mut Context<Self>) {
        let content = self.primary().map(|id| self.current().content(id).clone());
        let content = content.unwrap_or_default();
        let caption = match self.selection {
            Selection::Relationship(i) => self.current().relationships[i].title.clone(),
            Selection::Boundary(id, i) => self.current().topic(id).boundaries[i].title.clone(),
            Selection::Callout(id, i) => self.current().content(id).callouts[i].title.clone(),
            Selection::Row(id, i) => {
                let kind = self.kind().unwrap_or_default();
                let row = &self.current().content(id).rows[i];
                // Half a row already means something while it is typed.
                let typed = self.fields.caption.read(cx).text().to_owned();
                if Row::parse(kind, &typed) == *row {
                    typed
                } else {
                    row.text(kind)
                }
            }
            _ => String::new(),
        };
        let ends = match self.selection {
            Selection::Relationship(i) => {
                let line = &self.current().relationships[i];
                (line.start.clone(), line.end.clone())
            }
            _ => Default::default(),
        };
        let (theme_name, color) = (self.theme().name.clone(), self.theme_color());
        let fields = &self.fields;
        fields
            .note
            .update(cx, |f, cx| f.set_text(&content.note, cx));
        fields
            .link
            .update(cx, |f, cx| f.set_text(content.address(), cx));
        fields.caption.update(cx, |f, cx| f.set_text(&caption, cx));
        fields
            .stereotype
            .update(cx, |f, cx| f.set_text(&content.stereotype, cx));
        fields
            .line_start
            .update(cx, |f, cx| f.set_text(&ends.0, cx));
        fields.line_end.update(cx, |f, cx| f.set_text(&ends.1, cx));
        fields
            .theme_name
            .update(cx, |f, cx| f.set_text(&theme_name, cx));
        fields.color.update(cx, |field, cx| {
            if field.text().parse().ok() != Some(color) {
                field.set_text(&color.to_string(), cx);
            }
        });
        for (field, date) in [(&fields.start, content.start), (&fields.due, content.due)] {
            field.update(cx, |field, cx| {
                if parse_date(field.text()) != Some(date) {
                    let text = date.map_or(String::new(), |date| date.to_string());
                    field.set_text(&text, cx);
                }
            });
        }
        fields.labels.update(cx, |field, cx| {
            // "a, " while typing means the same as "a".
            if parse_labels(field.text()) != content.labels {
                field.set_text(&content.labels.join(", "), cx);
            }
        });
    }

    /// Escape and Enter in a side field return to the map.
    pub(super) fn leave_field(
        &mut self,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            event,
            InputEvent::Cancel | InputEvent::Submit | InputEvent::Tab
        ) {
            window.focus(&self.focus_handle, cx);
        }
    }

    pub(super) fn note_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if let (InputEvent::Changed, Some(id)) = (event, self.primary()) {
            let text = field.read(cx).text().to_owned();
            let key = format!("note:{}", id.0);
            self.edit_merged(&key, cx, |s| s.edit(id, |c| c.note = text));
        }
    }

    pub(super) fn link_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if let (InputEvent::Changed, Some(id)) = (event, self.primary()) {
            let text = field.read(cx).text().to_owned();
            let key = format!("link:{}", id.0);
            self.edit_merged(&key, cx, |s| s.edit(id, |c| c.set_address(text)));
        }
    }

    pub(super) fn labels_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if let (InputEvent::Changed, Some(id)) = (event, self.primary()) {
            let labels = parse_labels(field.read(cx).text());
            let key = format!("labels:{}", id.0);
            self.edit_merged(&key, cx, |s| s.edit(id, |c| c.labels = labels));
        }
    }

    pub(super) fn date_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        let date = parse_date(field.read(cx).text());
        let end = if *field == self.fields.start {
            End::Start
        } else {
            End::Due
        };
        if let (InputEvent::Changed, Some(date)) = (event, date) {
            self.edit_selected(cx, |content| end.set(content, date));
        }
    }

    pub(super) fn caption_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if *event != InputEvent::Changed {
            return;
        }
        let mut text = field.read(cx).text().to_owned();
        if !matches!(self.selection, Selection::Callout(..)) {
            // Lines and frames have room for one line.
            text = text.replace('\n', " ");
        }
        match self.selection {
            Selection::Callout(id, i) => {
                let key = format!("callout:{}:{i}", id.0);
                self.edit_merged(&key, cx, |s| {
                    s.edit(id, |content| content.callouts[i].title = text);
                });
            }
            Selection::Relationship(i) => {
                let key = format!("relationship:{i}");
                self.edit_merged(&key, cx, |s| s.relationships[i].title = text);
            }
            Selection::Row(..) => self.type_row(&text, cx),
            Selection::Boundary(id, i) => {
                let key = format!("boundary:{}:{i}", id.0);
                self.edit_merged(&key, cx, |s| {
                    if let Some(topic) = s.topic_mut(id) {
                        topic.boundaries[i].title = text;
                    }
                });
            }
            _ => {}
        }
    }

    pub(super) fn stereotype_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if let (InputEvent::Changed, Some(id)) = (event, self.primary()) {
            let text = field.read(cx).text().to_owned();
            let key = format!("stereotype:{}", id.0);
            self.edit_merged(&key, cx, |s| s.edit(id, |c| c.stereotype = text));
        }
    }

    /// Typing the number at the start or end of a relation.
    pub(super) fn line_end_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        if let (InputEvent::Changed, Selection::Relationship(i)) = (event, &self.selection) {
            let i = *i;
            let text = field.read(cx).text().to_owned();
            let is_start = *field == self.fields.line_start;
            let key = format!("line end:{i}:{is_start}");
            self.edit_merged(&key, cx, |sheet| {
                let line = &mut sheet.relationships[i];
                *(if is_start {
                    &mut line.start
                } else {
                    &mut line.end
                }) = text;
            });
        }
    }

    pub(super) fn edit_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_inspector = true;
        self.zen = false;
        self.tab = Tab::Notes;
        window.focus(&self.fields.note.focus_handle(cx), cx);
    }

    fn edit_style(&mut self, cx: &mut Context<Self>, change: impl Fn(&mut TopicStyle)) {
        self.edit_selected(cx, |content| change(&mut content.style));
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn render_inspector(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette();
        let in_diagram = self.in_diagram();
        let tabs = [
            (Tab::Style, "Style"),
            (Tab::Markers, "Markers"),
            (Tab::Notes, "Notes"),
            (Tab::Map, if in_diagram { "Diagram" } else { "Map" }),
        ];
        let captioned = matches!(
            self.selection,
            Selection::Relationship(_)
                | Selection::Boundary(..)
                | Selection::Callout(..)
                | Selection::Row(..)
        );
        let body = match self.tab {
            Tab::Map if in_diagram => self.diagram_tab(palette, cx),
            Tab::Map => self.map_tab(palette, cx),
            _ if captioned => self.caption_tab(palette, cx),
            _ if self.primary().is_none() => div().text_color(palette.muted).child(if in_diagram {
                if self.current().is_sequence() {
                    "Select a participant or step to format it."
                } else {
                    "Select a shape or connector to format it."
                }
            } else {
                "Select a topic to format it."
            }),
            Tab::Style => self.style_tab(palette, cx),
            Tab::Markers => self.markers_tab(palette, cx),
            Tab::Notes => self.notes_tab(palette, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(272.))
            .h_full()
            .bg(palette.panel)
            .border_l_1()
            .border_color(palette.border)
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .p(px(8.))
                    .children(tabs.map(|(tab, name)| {
                        let on = self.tab == tab;
                        div()
                            .id(name)
                            .flex_1()
                            .py(px(5.))
                            .text_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .when(on, |t| t.bg(palette.active).text_color(palette.accent))
                            .hover(|style| style.bg(palette.hover))
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.tab = tab;
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .id("inspector")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(14.))
                    .py(px(8.))
                    .child(body.flex().flex_col().gap(px(20.)).pb(px(20.))),
            )
    }

    fn style_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let Some(id) = self.primary() else {
            return div();
        };
        let content = self.current().content(id);
        let style = &content.style;
        let shape = self.layout.boxes.get(&id).map(|measured| measured.shape);
        let size = self.layout.boxes.get(&id).map_or(14., |m| m.font_size);
        let bold = self.layout.boxes.get(&id).is_some_and(|m| m.bold);
        let (italic, strike) = (style.italic, style.strike);
        let in_diagram = self.in_diagram();
        let is_group = in_diagram && self.current().is_group(id);
        let kind = self.kind();
        let options = match (kind, is_group) {
            (None, _) => &Shape::ALL[..],
            (Some(Kind::Sequence), false) if content.part.is_some() => &[],
            (Some(kind), false) => kind.shapes(),
            (Some(kind), true) => kind.groups(),
        };
        let shapes = options.iter().map(|option| {
            let option = *option;
            let name = kind.map_or(option.name(), |kind| kind.shape_name(option));
            chip(option.name(), shape == Some(option), palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_style(cx, |style| style.shape = Some(option));
                }))
        });
        let resize = |by: f32| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.edit_style(cx, |style| {
                    style.font_size = Some((size + by).clamp(8., 72.));
                });
            })
        };
        let text = row()
            .items_center()
            .child(icon_button(
                "smaller",
                "minus",
                "Smaller",
                false,
                palette,
                resize(-2.),
            ))
            .child(div().w(px(26.)).text_center().child(format!("{size:.0}")))
            .child(icon_button(
                "larger",
                "plus",
                "Larger",
                false,
                palette,
                resize(2.),
            ))
            .child(icon_button(
                "bold",
                "bold",
                "Bold",
                bold,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.edit_style(cx, |style| style.bold = Some(!bold));
                }),
            ))
            .child(icon_button(
                "italic",
                "italic",
                "Italic",
                italic,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.edit_style(cx, |style| style.italic = !italic);
                }),
            ))
            .child(icon_button(
                "strike",
                "strikethrough",
                "Strikethrough",
                strike,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.edit_style(cx, |style| style.strike = !strike);
                }),
            ));
        let own = content.structure;
        let structures = std::iter::once(None)
            .chain(Structure::ALL.map(Some))
            .map(|option| {
                let name = option.map_or("As the map", Structure::name);
                chip(
                    ("branch-structure", option.map_or(0, |s| s as usize + 1)),
                    own == option,
                    palette,
                )
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_selected(cx, |content| content.structure = option);
                }))
            });
        let has_branch = !in_diagram && id != self.current().root;
        let line = if in_diagram {
            "Outline colour"
        } else {
            "Branch colour"
        };
        let own_size = style.size.map(|_| {
            chip("own-size", false, palette)
                .child("Fit to Contents")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edit_style(cx, |style| style.size = None);
                }))
        });
        let is_record = in_diagram && self.current().shape_of(id) == Shape::Record;
        let stereotype = (is_record && kind == Some(Kind::Class)).then(|| {
            section("Stereotype", palette).child(self.field_box(&self.fields.stereotype, palette))
        });
        let rows = is_record.then(|| {
            section("Rows", palette).child(row().child(self.command_button(
                Command::AddRow,
                palette,
                cx,
            )))
        });
        // There is nothing to choose from one.
        let shapes = (options.len() > 1).then(|| row().children(shapes));
        let has_shape = shapes.is_some() || own_size.is_some();
        let shape = section("Shape", palette)
            .children(shapes)
            .children(own_size);
        div()
            .children(self.step_sections(palette, cx))
            .children(rows)
            .children(stereotype)
            .when(has_shape, |tab| tab.child(shape))
            .child(self.swatches("Fill", ColorOf::Fill, style.fill, palette, cx))
            .child(self.swatches("Text colour", ColorOf::Text, style.text, palette, cx))
            .child(self.swatches(line, ColorOf::Branch, style.branch, palette, cx))
            .child(section("Text", palette).child(text))
            .child(self.image_section(content.image.is_some(), palette, cx))
            .when(has_branch, |tab| {
                tab.child(section("Branch structure", palette).child(row().children(structures)))
            })
            .child(self.command_button(Command::ResetStyle, palette, cx))
    }

    fn image_section(&self, present: bool, palette: Palette, cx: &Context<Self>) -> Div {
        let resize = |factor: f32| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                this.edit_selected(cx, |content| {
                    if let Some(image) = &mut content.image {
                        image.scale(factor);
                    }
                });
            })
        };
        let hint = "Smaller Image";
        let smaller = icon_button("image-", "minus", hint, false, palette, resize(0.8));
        let hint = "Larger Image";
        let larger = icon_button("image+", "plus", hint, false, palette, resize(1.25));
        let remove = icon_button(
            "image-remove",
            "trash",
            "Remove Image",
            false,
            palette,
            cx.listener(|this, _, _, cx| this.edit_selected(cx, |c| c.image = None)),
        );
        let tools = present.then_some([smaller, larger, remove]);
        let row = row()
            .items_center()
            .child(self.command_button(Command::AddImage, palette, cx))
            .children(tools.into_iter().flatten());
        section("Image", palette).child(row)
    }

    fn swatches(
        &self,
        title: &'static str,
        target: ColorOf,
        current: Option<Color>,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let options = std::iter::once(None).chain(SWATCHES.map(|rgb| Some(Color::hex(rgb))));
        let tiles = options.enumerate().map(|(index, option)| {
            let on = current == option;
            div()
                .id((title, index))
                .flex()
                .items_center()
                .justify_center()
                .size(px(24.))
                .rounded(px(6.))
                .border_1()
                .border_color(if on { palette.accent } else { palette.border })
                .when(on, |tile| tile.border_2())
                .cursor_pointer()
                .map(|tile| match option {
                    Some(color) => tile.bg(hsla(color)),
                    None => tile
                        .child(icon("x", 13., palette.muted))
                        .tooltip(move |_, cx| Tooltip::view("From theme".into(), palette, cx)),
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_style(cx, |style| *target.slot(style) = option);
                }))
        });
        section(title, palette).child(row().children(tiles))
    }

    fn markers_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let Some(id) = self.primary() else {
            return div();
        };
        let markers = &self.current().content(id).markers;
        let task = markers.task;
        let tasks = [(None, "None"), (Some(false), "To do"), (Some(true), "Done")];
        let tasks = tasks.map(|(value, name)| {
            chip(name, task == value, palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_selected(cx, |c| c.markers.task = value);
                }))
        });
        let priority = markers.priority;
        let priorities = (1..=7u8).map(|level| {
            let on = priority == Some(level);
            chip(("priority", usize::from(level)), on, palette)
                .child(level.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let value = (!on).then_some(level);
                    this.edit_selected(cx, |c| c.markers.priority = value);
                }))
        });
        let progress = markers.progress;
        let steps = [0u8, 2, 4, 6, 8].map(|step| {
            let on = progress == Some(step);
            chip(("progress", usize::from(step)), on, palette)
                .child(format!("{}%", u32::from(step) * 100 / 8))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let value = (!on).then_some(step);
                    this.edit_selected(cx, |c| c.markers.progress = value);
                }))
        });
        let flag = markers.flag;
        let flags = Flag::ALL.map(|option| {
            let on = flag == Some(option);
            chip(option.name(), on, palette)
                .child(icon("flag", 15., hsla(option.color())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let value = (!on).then_some(option);
                    this.edit_selected(cx, |c| c.markers.flag = value);
                }))
        });
        let star = markers.star;
        let star_chip = chip("star", star, palette)
            .child(icon("star", 15., hsla(Color::hex(0xe0a100))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_selected(cx, |c| c.markers.star = !star);
            }));
        let stickers = markers.stickers.clone();
        let sticker_chips = STICKERS.iter().enumerate().map(|(index, emoji)| {
            let on = stickers.iter().any(|s| s == emoji);
            chip(("sticker", index), on, palette)
                .w(px(36.))
                .px(px(0.))
                .text_size(px(16.))
                .child(*emoji)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_selected(cx, |content| {
                        let stickers = &mut content.markers.stickers;
                        stickers.retain(|s| s != emoji);
                        if !on {
                            stickers.push((*emoji).to_owned());
                        }
                    });
                }))
        });
        div()
            .child(section("To-do", palette).child(row().children(tasks)))
            .child(self.dates_section(palette, cx))
            .child(section("Priority", palette).child(row().children(priorities)))
            .child(section("Progress", palette).child(row().children(steps)))
            .child(section("Flag and star", palette).child(row().children(flags).child(star_chip)))
            .child(section("Stickers", palette).child(row().children(sticker_chips)))
    }

    fn notes_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let Some(id) = self.primary() else {
            return div();
        };
        let content = self.current().content(id);
        let hidden = Some(hidden_in(content)).filter(|kinds| !kinds.is_empty());
        let hidden = hidden.map(|kinds| {
            section("Kept from XMind, not shown", palette)
                .children(kinds.into_iter().map(|kind| div().child(kind)))
        });
        div()
            .child(self.note_section(&content.note, palette, cx))
            .child(self.link_section(id, palette, cx))
            .child(
                section("Labels and people", palette)
                    .child(self.field_box(&self.fields.labels, palette)),
            )
            .children(hidden)
    }

    /// Start and due date with buttons to move them.
    fn dates_section(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let move_by = |end: End, days: i32| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                let today = platform::today();
                this.edit_selected(cx, |content| {
                    let date = end.of(content).map_or(today, |date| date.plus(days));
                    end.set(content, Some(date));
                });
            })
        };
        let rows = [
            ("Start", End::Start, &self.fields.start),
            ("Due", End::Due, &self.fields.due),
        ];
        let rows = rows.map(|(name, end, field)| {
            let earlier = (name, 0usize);
            let later = (name, 1usize);
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().w(px(38.)).text_color(palette.muted).child(name))
                .child(self.field_box(field, palette).flex_1())
                .child(icon_button(
                    earlier,
                    "minus",
                    "One Day Earlier",
                    false,
                    palette,
                    move_by(end, -1),
                ))
                .child(icon_button(
                    later,
                    "plus",
                    "Today, or One Day Later",
                    false,
                    palette,
                    move_by(end, 1),
                ))
        });
        section("Dates", palette).children(rows)
    }

    fn caption_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let title = match self.selection {
            Selection::Relationship(_) if self.in_diagram() => "Label",
            Selection::Relationship(_) => "Relationship title",
            Selection::Callout(..) => "Callout text",
            Selection::Row(..) if self.kind() == Some(Kind::Entity) => "Attribute",
            Selection::Row(..) => "Member",
            _ => "Boundary title",
        };
        div()
            .child(section(title, palette).child(self.field_box(&self.fields.caption, palette)))
            .children(self.connector_sections(palette, cx))
            .children(self.row_sections(palette, cx))
            .child(self.command_button(Command::Delete, palette, cx))
    }

    /// Line, ends and route of the selected connector of a diagram.
    fn connector_sections(&self, palette: Palette, cx: &Context<Self>) -> Vec<Div> {
        let Selection::Relationship(index) = self.selection else {
            return Vec::new();
        };
        let Some(kind) = self.kind() else {
            return Vec::new();
        };
        let style = self.current().relationships[index].style;
        let option = |group: &'static str, name: &'static str, new: Connector| {
            chip(
                SharedString::from(format!("{group} {name}")),
                style == new,
                palette,
            )
            .child(name)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |sheet| sheet.relationships[index].style = new);
            }))
        };
        let relations = RELATIONS.map(|(name, relation)| {
            let route = style.route;
            option("relation", name, Connector { route, ..relation })
        });
        let relations = (kind == Kind::Class)
            .then(|| section("Relation", palette).child(row().children(relations)));
        // Only flowcharts know thick lines.
        let lines = LineKind::ALL.into_iter();
        let lines = lines.filter(|line| *line != LineKind::Thick || !kind.has_rows());
        let lines = lines.map(|line| {
            let new = Connector { line, ..style };
            option("line", line.name(), new)
        });
        let marks = kind.marks();
        let mark_section = |name: &'static str, with: fn(Connector, Mark) -> Connector| {
            let marks = marks
                .iter()
                .map(|mark| option(name, mark.name(), with(style, *mark)));
            (marks.len() > 1).then(|| section(name, palette).child(row().children(marks)))
        };
        let start = mark_section("Start", |style, start| Connector { start, ..style });
        let end = mark_section("End", |style, end| Connector { end, ..style });
        let numbers = (kind == Kind::Class).then(|| {
            let fields = [&self.fields.line_start, &self.fields.line_end];
            let fields = fields.map(|field| self.field_box(field, palette).flex_1().min_w_0());
            section("Numbers at start and end", palette)
                .child(div().flex().gap(px(6.)).children(fields))
        });
        let routes = Route::ALL.map(|route| {
            let new = Connector { route, ..style };
            option("route", route.name(), new)
        });
        let reverse = chip("reverse", false, palette)
            .child("Reverse Direction")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |sheet| {
                    let line = &mut sheet.relationships[index];
                    std::mem::swap(&mut line.from, &mut line.to);
                    std::mem::swap(&mut line.start, &mut line.end);
                });
            }));
        let line = section("Line", palette).child(row().children(lines));
        let route = section("Route", palette).child(row().children(routes));
        let sections = [relations, numbers, Some(line), Some(route), start, end];
        let reverse = div().flex().child(reverse);
        sections.into_iter().flatten().chain([reverse]).collect()
    }

    fn diagram_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let current = self.current().diagram.unwrap_or_default();
        // The others are made of other things.
        let similar = [Kind::Flowchart, Kind::ConceptMap];
        let kinds = similar.map(|kind| {
            chip(kind.name(), current.kind == kind, palette)
                .child(kind.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |sheet| {
                        if let Some(diagram) = &mut sheet.diagram {
                            diagram.kind = kind;
                        }
                    });
                }))
        });
        let directions = Direction::ALL.map(|direction| {
            chip(direction.name(), current.direction == direction, palette)
                .child(direction.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |sheet| {
                        if let Some(diagram) = &mut sheet.diagram {
                            diagram.direction = direction;
                        }
                    });
                    this.fit(cx);
                }))
        });
        let tools = [Command::TidyUp, Command::AddLane, Command::CopyMermaid];
        let tools = tools.into_iter().filter(|c| c.fits(Some(current.kind)));
        let tools = tools.map(|command| self.command_button(command, palette, cx));
        div()
            .when(similar.contains(&current.kind), |tab| {
                tab.child(section("Kind", palette).child(row().children(kinds)))
            })
            .child(match current.kind {
                Kind::Sequence => self.numbering_section(palette, cx),
                _ => section("Direction", palette).child(row().children(directions)),
            })
            .child(section("Arrange", palette).child(row().children(tools)))
            .child(self.theme_sections(palette, cx))
    }

    fn map_tab(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let current = self.current().structure;
        let structures = Structure::ALL.map(|option| {
            chip(option.name(), current == option, palette)
                .child(option.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |sheet| sheet.structure = option);
                    this.fit(cx);
                }))
        });
        div()
            .child(section("Structure", palette).child(row().children(structures)))
            .child(self.theme_sections(palette, cx))
    }

    /// A framed text field.
    pub(super) fn field_box(&self, field: &Entity<TextInput>, palette: Palette) -> Div {
        let focus = field.clone();
        div()
            .p(px(8.))
            .rounded(px(7.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .cursor_text()
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                window.focus(&focus.focus_handle(cx), cx);
            })
            .child(field.clone())
    }

    pub(super) fn command_button(
        &self,
        command: Command,
        palette: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let name = command.name(self.kind());
        chip(name, false, palette)
            .child(name)
            .on_click(cx.listener(move |this, _, window, cx| this.run(command, window, cx)))
            .into_any_element()
    }
}
