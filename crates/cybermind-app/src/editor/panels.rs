//! Everything around the map: toolbar, outline, sheet tabs, overview.

use cybermind_core::diagram::{Kind, Part};
use cybermind_core::{Rect, Sheet, TopicId};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Entity, ExternalPaths, Focusable, FontWeight,
    MouseButton, Pixels, PlatformTarget, ScrollStrategy, Window, anchored, canvas, deferred, div,
    fill, outline, px, uniform_list,
};

#[cfg(not(target_family = "wasm"))]
use super::pictures::Place;
use super::{Connect, Editor, Menu, Selection};
use crate::commands::{Command, EDITOR_CONTEXT, MAP_CONTEXT, Run};
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, hsla, icon, icon_button};

const MINIMAP: (f32, f32) = (190., 124.);

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.animate(window);
        // Clicks on buttons take the focus away; shortcuts must keep working.
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        let palette = self.palette();
        self.style_fields(palette, cx);
        self.update_window_title(window);
        let plain = self.zen || self.slide.is_some();
        let map = match (&self.timeline, &self.board) {
            (Some(timeline), _) => self.render_timeline(timeline, cx).into_any_element(),
            (_, Some(board)) => self.render_board(board, cx).into_any_element(),
            _ => self.render_canvas(cx).into_any_element(),
        };
        let show_minimap = self.show_minimap && self.timeline.is_none() && self.board.is_none();
        let map = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            // Only the map itself has its shortcuts, not the title field on it.
            .child(
                div()
                    .key_context(MAP_CONTEXT)
                    .track_focus(&self.focus_handle)
                    .size_full()
                    .child(map),
            )
            .children(self.render_title_edit(cx))
            .children(self.render_message(palette))
            .children(self.render_pending(palette, cx))
            .when(!plain && show_minimap, |map| {
                map.child(self.render_minimap(palette, cx))
            })
            .children(self.render_slide_bar(palette, cx));
        let middle = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(!plain && self.show_outline, |middle| {
                middle.child(self.render_outline(palette, cx))
            })
            .child(map)
            .when(
                !plain && self.show_inspector && !self.assistant.open,
                |middle| middle.child(self.render_inspector(cx)),
            )
            .when(!plain && self.assistant.open, |middle| {
                middle.child(self.render_assistant(cx))
            });
        div()
            .key_context(EDITOR_CONTEXT)
            .on_action(cx.listener(Self::on_run))
            .on_drop(cx.listener(Self::files_dropped))
            .size_full()
            .flex()
            .flex_col()
            .font_family(cybermind_core::font::FAMILY)
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(palette.text)
            .bg(palette.panel)
            .when(!plain, |root| root.child(self.render_toolbar(palette, cx)))
            .child(middle)
            .when(!plain, |root| root.child(self.render_sheets(palette, cx)))
            .children(self.render_menu(palette, cx))
            .children(self.render_dialog(palette, cx))
    }
}

impl Editor {
    fn style_fields(&self, palette: Palette, cx: &mut Context<Self>) {
        let fields = &self.fields;
        let title = self.title_edit.as_ref().map(|edit| &edit.input);
        let all = [
            &fields.note,
            &fields.link,
            &fields.labels,
            &fields.caption,
            &fields.stereotype,
            &fields.line_start,
            &fields.line_end,
            &fields.start,
            &fields.due,
            &fields.theme_name,
            &fields.color,
            &fields.sheet_title,
            &fields.query,
            &fields.question,
            &fields.key,
            &fields.address,
            &fields.map_link,
        ];
        for field in all.into_iter().chain(title) {
            if field.read(cx).caret != palette.accent {
                field.update(cx, |field, _| field.caret = palette.accent);
            }
        }
    }

    fn update_window_title(&self, window: &mut Window) {
        let mark = if self.unsaved { "• " } else { "" };
        let title = format!("{mark}{} — CyberMind", self.document_name());
        if window.window_title() != title {
            window.set_window_title(&title);
        }
        window.set_window_edited(self.unsaved);
    }

    fn files_dropped(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(not(target_family = "wasm"))]
        for path in files.paths() {
            let at = self
                .camera
                .to_map(window.mouse_position(), self.viewport.get());
            let topic = self.layout.topic_at(at);
            let file = crate::platform::read_file(path);
            match file {
                Ok(file) if cybermind_core::picture::is_picture(&file.bytes) => {
                    let place = topic.map_or(Place::At(at), Place::With);
                    self.place_image(file.bytes, place, cx);
                }
                Ok(file) if !is_map(&file.name) => match topic {
                    Some(topic) => self.attach(topic, &file.name, file.bytes, cx),
                    None => self.show_message("Drop a file on a topic to attach it", cx),
                },
                file => return self.opened(file, window, cx),
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = (files, window, cx);
    }

    // ---- toolbar -------------------------------------------------------

    fn render_toolbar(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let in_diagram = self.in_diagram();
        let button = |icon: &str, command: Command, on: bool| {
            let name = command.name(self.kind());
            icon_button(
                name,
                icon,
                name,
                on,
                palette,
                cx.listener(move |this, _, window, cx| this.run(command, window, cx)),
            )
        };
        // Only what does something on this kind of sheet.
        let fitting = |icon: &str, command: Command, on: bool| {
            command.fits(self.kind()).then(|| button(icon, command, on))
        };
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(6.)).bg(palette.border);
        let mark = if self.unsaved { " •" } else { "" };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .h(px(46.))
            .px(px(10.))
            .border_b_1()
            .border_color(palette.border)
            .child(icon("brain-circuit", 20., palette.accent))
            .child(
                div()
                    .mx(px(8.))
                    .max_w(px(220.))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}{mark}", self.document_name())),
            )
            .child(button("file-plus", Command::New, false))
            .child(button("folder-open", Command::Open, false))
            .child(button("save", Command::Save, false))
            .child(gap())
            .child(button("undo-2", Command::Undo, false))
            .child(button("redo-2", Command::Redo, false))
            .child(div().flex_1())
            .child(button("corner-down-right", Command::AddChild, false))
            .child(button("list-plus", Command::AddSibling, false))
            .children(in_diagram.then(|| button("circle-plus", Command::AddFloating, false)))
            .child(button(
                "spline",
                Command::Relationship,
                matches!(self.connecting, Some((Connect::Line, _))),
            ))
            .child(button("square-dashed", Command::Boundary, false))
            .children(fitting("braces", Command::Summary, false))
            .children(fitting("columns-3", Command::AddLane, false))
            .children(fitting("message-square-plus", Command::AddRemark, false))
            .children(fitting("wand-sparkles", Command::TidyUp, false))
            .child(button("square-check", Command::ToggleTask, false))
            .child(button("notebook-pen", Command::EditNote, false))
            .child(button("image", Command::AddImage, false))
            .child(button("sigma", Command::AddEquation, false))
            .child(button("message-square", Command::AddCallout, false))
            .children(fitting("focus", Command::FocusBranch, self.focus.is_some()))
            .child(div().flex_1())
            .child(button(
                "chart-gantt",
                Command::Timeline,
                self.timeline.is_some(),
            ))
            .child(button(
                "square-kanban",
                Command::Board,
                self.board.is_some(),
            ))
            .child(button("sparkles", Command::Assistant, self.assistant.open))
            .child(button("search", Command::Find, false))
            .child(button("command", Command::Palette, false))
            .child(button("play", Command::Present, false))
            .child(button(
                "panel-left",
                Command::ToggleOutline,
                self.show_outline,
            ))
            .child(button(
                "panel-right",
                Command::ToggleInspector,
                self.show_inspector && !self.assistant.open,
            ))
            .children(self.render_people(palette))
            .children(self.render_connection(palette, cx))
            .children(self.render_update_button(palette, cx))
            .child(
                div()
                    .id("export")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .ml(px(8.))
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(7.))
                    .bg(palette.accent)
                    .text_color(palette.on_accent)
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(icon("download", 15., palette.on_accent))
                    .child("Export")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.run(Command::Export, window, cx);
                    })),
            )
    }

    // ---- outline -------------------------------------------------------

    fn render_outline(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let editor = cx.entity();
        let count = self.layout.order.len();
        let rows = uniform_list("outline", count, move |range, _, cx| {
            let rows = editor.read(cx).outline_rows(range);
            rows.into_iter()
                .map(|row| row.render(palette, editor.clone()))
                .collect()
        });
        div()
            .flex_none()
            .w(px(250.))
            .h_full()
            .p(px(8.))
            .border_r_1()
            .border_color(palette.border)
            .child(rows.track_scroll(&self.outline_scroll).size_full())
    }

    fn outline_rows(&self, range: std::ops::Range<usize>) -> Vec<OutlineRow> {
        let ids = self.layout.order.get(range).unwrap_or_default();
        let sheet = self.current();
        ids.iter()
            .map(|id| {
                let topic = sheet.topic(*id);
                OutlineRow {
                    id: *id,
                    depth: self.layout.nodes[id].depth,
                    title: match topic.content.part {
                        Some(part) if topic.content.title.is_empty() => part.name().to_owned(),
                        _ => topic.content.caption().replace('\n', " "),
                    },
                    open: (!sheet.is_diagram() && !topic.children.is_empty())
                        .then_some(!topic.content.collapsed),
                    selected: self.is_selected(*id),
                }
            })
            .collect()
    }

    pub(super) fn scroll_outline_to(&self, id: TopicId) {
        if let Some(index) = self.layout.order.iter().position(|other| *other == id) {
            self.outline_scroll
                .scroll_to_item(index, ScrollStrategy::Center);
        }
    }

    // ---- sheets --------------------------------------------------------

    pub(super) fn sheet_title_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            event,
            InputEvent::Submit | InputEvent::Tab | InputEvent::Cancel
        ) {
            return;
        }
        let title = field.read(cx).text().trim().to_owned();
        let index = self.renaming_sheet.take();
        if let Some(index) = index.filter(|_| *event != InputEvent::Cancel && !title.is_empty()) {
            self.edit_document(cx, |document| {
                if let Some(sheet) = document.sheets.get_mut(index) {
                    sheet.title = title;
                }
            });
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn click_sheet(
        &mut self,
        index: usize,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index != self.sheet {
            self.show_sheet(index, cx);
        } else if clicks == 2 {
            let title = self.current().title.clone();
            self.renaming_sheet = Some(index);
            self.fields.sheet_title.update(cx, |field, cx| {
                field.set_text(&title, cx);
                field.select_everything(cx);
            });
            window.focus(&self.fields.sheet_title.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn render_sheets(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let sheets = self.history.document().sheets.iter().enumerate();
        let tabs = sheets.map(|(index, sheet)| {
            let on = index == self.sheet;
            let tab = div()
                .id(("sheet", index))
                .px(px(11.))
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |tab| tab.bg(palette.active).text_color(palette.accent))
                .hover(|style| style.bg(palette.hover));
            if self.renaming_sheet == Some(index) {
                return tab.w(px(130.)).child(self.fields.sheet_title.clone());
            }
            let tab = tab.flex().items_center().gap(px(6.));
            let picture = sheet.diagram.map(|diagram| {
                let color = if on { palette.accent } else { palette.muted };
                icon(kind_icon(diagram.kind), 13., color)
            });
            let tab = tab.children(picture).child(sheet.title.clone());
            tab.on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.click_sheet(index, event.click_count(), window, cx);
                }),
            )
        });
        let run = |command: Command| {
            cx.listener(
                move |this: &mut Self,
                      _: &gpui::ClickEvent,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
                    this.run(command, window, cx);
                },
            )
        };
        let sheet = self.current();
        let size = how_many(sheet);
        let status = match sheet.task_progress(sheet.root) {
            Some((done, all)) => format!("{done}/{all} done · {size}"),
            None => size,
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(36.))
            .px(px(10.))
            .border_t_1()
            .border_color(palette.border)
            .children(tabs)
            .child(icon_button(
                "add-sheet",
                "plus",
                "New Sheet",
                false,
                palette,
                cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                    this.menu = Some((event.position(), Menu::Sheets));
                    cx.notify();
                }),
            ))
            .child(div().flex_1())
            .child(div().mr(px(8.)).text_color(palette.muted).child(status))
            .child(icon_button(
                "zoom-out",
                "minus",
                "Zoom Out",
                false,
                palette,
                run(Command::ZoomOut),
            ))
            .child(
                div()
                    .id("zoom")
                    .w(px(44.))
                    .text_center()
                    .cursor_pointer()
                    .child(format!("{:.0}%", self.zoom_shown() * 100.))
                    .on_click(run(Command::ZoomReset)),
            )
            .child(icon_button(
                "zoom-in",
                "plus",
                "Zoom In",
                false,
                palette,
                run(Command::ZoomIn),
            ))
            .child(icon_button(
                "fit",
                "maximize",
                "Fit Map",
                false,
                palette,
                run(Command::Fit),
            ))
            .child(icon_button(
                "minimap",
                "map",
                "Overview Map",
                self.show_minimap,
                palette,
                run(Command::ToggleMinimap),
            ))
            .child(icon_button(
                "shortcuts",
                "keyboard",
                "Keyboard Shortcuts",
                false,
                palette,
                run(Command::Shortcuts),
            ))
    }

    // ---- above the map -------------------------------------------------

    fn render_message(&self, palette: Palette) -> Option<impl IntoElement + use<>> {
        let message = self.message.clone()?;
        Some(
            div()
                .absolute()
                .bottom(px(20.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .max_w(px(460.))
                        .px(px(14.))
                        .py(px(8.))
                        .rounded(px(9.))
                        .bg(palette.text)
                        .text_color(palette.raised)
                        .child(message),
                ),
        )
    }

    /// Scale and offset that fit the whole map and the view into the overview.
    fn minimap_frame(&self) -> (Rect, f32) {
        let view = self.camera.visible(self.viewport.get());
        let area = self.layout.bounds().union(&view).inflate(30., 30.);
        let scale = (MINIMAP.0 / area.w).min(MINIMAP.1 / area.h);
        let (w, h) = (MINIMAP.0 / scale, MINIMAP.1 / scale);
        (Rect::centered(area.center(), w, h), scale)
    }

    fn render_minimap(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (area, scale) = self.minimap_frame();
        let view = self.camera.visible(self.viewport.get());
        let layout = self.layout.clone();
        let place = move |rect: Rect, bounds: Bounds<Pixels>| {
            Bounds::new(
                bounds.origin
                    + gpui::point(px((rect.x - area.x) * scale), px((rect.y - area.y) * scale)),
                gpui::size(px((rect.w * scale).max(1.5)), px((rect.h * scale).max(1.5))),
            )
        };
        let origin = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let known = origin.clone();
        let picture = canvas(
            move |bounds, _, _| known.set(bounds),
            move |bounds, _, window, _| {
                for node in layout.iter() {
                    window.paint_quad(fill(place(node.rect, bounds), hsla(node.color)));
                }
                let frame = place(view, bounds).intersect(&bounds);
                window.paint_quad(outline(frame, palette.accent, gpui::BorderStyle::Solid));
            },
        );
        div()
            .id("overview")
            .absolute()
            .right(px(14.))
            .bottom(px(14.))
            .w(px(MINIMAP.0))
            .h(px(MINIMAP.1))
            .rounded(px(9.))
            .overflow_hidden()
            .bg(palette.panel.opacity(0.92))
            .border_1()
            .border_color(palette.border)
            .occlude()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    let at = event.position - origin.get().origin;
                    let center = cybermind_core::geometry::pt(
                        area.x + f32::from(at.x) / scale,
                        area.y + f32::from(at.y) / scale,
                    );
                    this.camera_goal = None;
                    this.fitted = false;
                    this.camera.center = center;
                    cx.notify();
                }),
            )
            .child(picture.size_full())
    }

    fn render_slide_bar(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let (current, count) = self.slide_position()?;
        let run = |command: Command| {
            cx.listener(
                move |this: &mut Self,
                      _: &gpui::ClickEvent,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
                    this.run(command, window, cx);
                },
            )
        };
        let bar = div()
            .id("slides")
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(5.))
            .rounded(px(10.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .occlude()
            .child(icon_button(
                "previous",
                "chevron-left",
                "Previous",
                false,
                palette,
                run(Command::Left),
            ))
            .child(div().px(px(6.)).child(format!("{current} / {count}")))
            .child(icon_button(
                "next",
                "chevron-right",
                "Next",
                false,
                palette,
                run(Command::Right),
            ))
            .child(icon_button(
                "stop",
                "x",
                "End Presentation",
                false,
                palette,
                run(Command::Cancel),
            ));
        Some(
            div()
                .absolute()
                .bottom(px(18.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(bar),
        )
    }

    fn render_menu(&self, palette: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let (position, menu) = self.menu?;
        const ON_TOPIC: &[&[Command]] = &[
            &[
                Command::AddChild,
                Command::AddSibling,
                Command::AddParent,
                Command::EditTitle,
            ],
            &[
                Command::ToggleTask,
                Command::EditNote,
                Command::AddImage,
                Command::AddEquation,
                Command::AddCallout,
            ],
            &[
                Command::LinkTopic,
                Command::LinkSheet,
                Command::AttachFile,
                Command::OpenLink,
            ],
            &[
                Command::Relationship,
                Command::Boundary,
                Command::Summary,
                Command::AddLane,
                Command::AddRow,
                Command::AddRemark,
                Command::AddActivation,
                Command::AddBranch,
                Command::DeleteSingle,
            ],
            &[
                Command::ToggleCollapse,
                Command::SortChildren,
                Command::FocusBranch,
                Command::TurnIntoFlowchart,
            ],
            &[
                Command::Copy,
                Command::Cut,
                Command::Paste,
                Command::Duplicate,
            ],
            &[Command::CopyStyle, Command::PasteStyle, Command::ResetStyle],
            &[Command::Delete],
        ];
        const ON_LINE: &[&[Command]] = &[&[Command::Delete]];
        const ON_ROW: &[&[Command]] = &[
            &[Command::AddRow, Command::MoveUp, Command::MoveDown],
            &[Command::Delete],
        ];
        const SHEETS: &[&[Command]] = &[&[
            Command::AddSheet,
            Command::AddDiagram(Kind::Flowchart),
            Command::AddDiagram(Kind::ConceptMap),
            Command::AddDiagram(Kind::State),
            Command::AddDiagram(Kind::Entity),
            Command::AddDiagram(Kind::Class),
            Command::AddDiagram(Kind::Sequence),
        ]];
        const ON_MAP: &[&[Command]] = &[
            &[
                Command::AddFloating,
                Command::AddLane,
                Command::Paste,
                Command::SelectAll,
            ],
            &[
                Command::TidyUp,
                Command::CopyMermaid,
                Command::TurnIntoConceptMap,
            ],
            &[Command::Fit, Command::ExpandAll, Command::CollapseAll],
            &[Command::Present, Command::Zen, Command::Export],
        ];
        let groups = match (menu, &self.selection) {
            (Menu::Sheets, _) => SHEETS,
            (_, Selection::Topics(_)) => ON_TOPIC,
            (_, Selection::Relationship(_)) => ON_LINE,
            (_, Selection::Row(..)) => ON_ROW,
            _ => ON_MAP,
        };
        let kind = self.kind();
        let fitting = groups.iter().map(|group| {
            let commands = group.iter().copied();
            let commands = commands.filter(|command| command.fits(kind) && self.offers(*command));
            commands.collect::<Vec<_>>()
        });
        let groups: Vec<Vec<Command>> = fitting.filter(|group| !group.is_empty()).collect();
        let mut menu = div()
            .id("menu")
            .w(px(280.))
            .p(px(5.))
            .rounded(px(9.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = None;
                cx.notify();
            }));
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                menu = menu.child(div().h(px(1.)).my(px(4.)).bg(palette.border));
            }
            menu = menu.children(group.into_iter().map(|command| {
                let name = command.name(kind);
                let keys = shortcut(command, cx);
                div()
                    .id(name)
                    .flex()
                    .justify_between()
                    .px(px(9.))
                    .py(px(4.))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.active))
                    .child(name)
                    .child(div().text_color(palette.muted).child(keys))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run(command, window, cx);
                    }))
            }));
        }
        let menu = anchored().position(position).snap_to_window().child(menu);
        Some(deferred(menu).into_any_element())
    }
}

/// How much there is on a sheet. In sequences that is the number of messages.
pub(super) fn how_many(sheet: &Sheet) -> String {
    let is_message = |id: &TopicId| matches!(sheet.part(*id), Some(Part::Message { .. }));
    let (count, what) = if sheet.is_sequence() {
        let steps = sheet.steps().into_iter();
        (steps.filter(is_message).count(), "message")
    } else if sheet.is_diagram() {
        (sheet.topics.len() - 1, "shape")
    } else {
        (sheet.topics.len(), "topic")
    };
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {what}{ending}")
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Flowchart => "workflow",
        Kind::ConceptMap => "share-2",
        Kind::State => "refresh-cw",
        Kind::Entity => "database",
        Kind::Class => "boxes",
        Kind::Sequence => "arrow-right-left",
    }
}

/// The first shortcut of a command, written the way the host system does.
pub(super) fn shortcut(command: Command, cx: &App) -> String {
    let info = cx.platform_info();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let action = Run(command);
    let Some(first) = keymap.bindings_for_action(&action).next() else {
        return String::new();
    };
    let keys = first.keystrokes().iter();
    let keys = keys.map(|key| capitalized_key(&key.display(info.os).to_string()));
    let text = keys.collect::<Vec<_>>().join(" ");
    if info.target == PlatformTarget::Web {
        spell_out(&text)
    } else {
        text
    }
}

/// Turns `⌘enter` into `⌘Enter`.
fn capitalized_key(keys: &str) -> String {
    let name = keys.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let (modifiers, name) = match name.rsplit_once(['-', '+']) {
        Some((_, key)) if !key.is_empty() => keys.split_at(keys.len() - key.len()),
        _ => keys.split_at(keys.len() - name.len()),
    };
    let mut letters = name.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    format!(
        "{modifiers}{}{}",
        first.map_or(String::new(), String::from),
        letters.as_str()
    )
}

/// The bundled font has no Mac key symbols, and browsers offer no other.
fn spell_out(keys: &str) -> String {
    let names = [
        ('⌃', "Ctrl+"),
        ('⌥', "Alt+"),
        ('⇧', "Shift+"),
        ('⌘', "Cmd+"),
        ('⌫', "Backspace"),
        ('⇥', "Tab"),
        ('⎋', "Esc"),
    ];
    names.iter().fold(keys.to_owned(), |text, (symbol, name)| {
        text.replace(*symbol, name)
    })
}

#[cfg(not(target_family = "wasm"))]
fn is_map(name: &str) -> bool {
    let extension = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    cybermind_core::import::EXTENSIONS.contains(&extension.as_str())
}

struct OutlineRow {
    id: TopicId,
    depth: usize,
    title: String,
    /// `None` for topics without children.
    open: Option<bool>,
    selected: bool,
}

impl OutlineRow {
    fn render(self, palette: Palette, editor: Entity<Editor>) -> impl IntoElement {
        let id = self.id;
        let toggle = editor.clone();
        let arrow = match self.open {
            Some(true) => Some("chevron-down"),
            Some(false) => Some("chevron-right"),
            None => None,
        };
        div()
            // A `usize` has only 32 bits in the browser.
            .id(ElementId::NamedInteger("outline-row".into(), id.0))
            .flex()
            .items_center()
            .gap(px(3.))
            .w_full()
            .h(px(26.))
            .pl(px(4. + self.depth.min(12) as f32 * 14.))
            .pr(px(6.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(self.selected, |row| row.bg(palette.active))
            .hover(|style| style.bg(palette.hover))
            .child(
                div()
                    .id("arrow")
                    .size(px(16.))
                    .flex_none()
                    .children(arrow.map(|name| icon(name, 14., palette.muted)))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        toggle.update(cx, |editor, cx| editor.toggle_collapsed(id, cx));
                    }),
            )
            .child(div().flex_1().min_w_0().truncate().child(self.title))
            .on_click(move |_, window, cx| {
                editor.update(cx, |editor, cx| {
                    editor.select_topic(id, cx);
                    editor.center_on(id, cx);
                    window.focus(&editor.focus_handle, cx);
                });
            })
    }
}
