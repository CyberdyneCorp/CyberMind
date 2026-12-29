//! Choosing and making themes.

use std::borrow::Cow;
use std::sync::Arc;

use cybermind_core::theme::{LineStyle, Paint, THEMES};
use cybermind_core::{Color, Shape, Theme};
use gpui::prelude::*;
use gpui::{Context, Div, Entity, FontWeight, Stateful, Window, div, px};

use super::Editor;
use super::inspector::SWATCHES;
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, chip, hsla, icon, icon_button, row, section};

/// Which colour of the theme the swatches change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Background,
    Text,
    Root,
    Branch(usize),
}

impl Part {
    fn of(self, theme: &Theme) -> Color {
        match self {
            Part::Background => theme.background,
            Part::Text => theme.text,
            Part::Root => theme.root,
            Part::Branch(index) => theme.branches[index % theme.branches.len()],
        }
    }

    fn set(self, theme: &mut Theme, color: Color) {
        match self {
            Part::Background => theme.background = color,
            Part::Text => theme.text = color,
            Part::Root => theme.root = color,
            Part::Branch(index) => {
                if let Some(branch) = theme.branches.to_mut().get_mut(index) {
                    *branch = color;
                }
            }
        }
    }
}

impl Editor {
    fn edit_theme(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Theme)) {
        self.edit(cx, |sheet| {
            let mut theme = match &sheet.own_theme {
                Some(own) => Theme::clone(own),
                None => sheet.look().customized(),
            };
            change(&mut theme);
            sheet.own_theme = Some(Arc::new(theme));
        });
        if self.theme_part_is_gone() {
            self.theme_part = Part::default();
        }
        self.sync_fields(cx);
    }

    /// Continues from the theme in use.
    pub(super) fn start_own_theme(&mut self, cx: &mut Context<Self>) {
        self.edit_theme(cx, |_| {});
    }

    fn theme_part_is_gone(&self) -> bool {
        matches!(self.theme_part, Part::Branch(index) if index >= self.theme().branches.len())
    }

    /// The colour being edited, as text for its field.
    pub(super) fn theme_color(&self) -> Color {
        self.theme_part.of(self.theme())
    }

    pub(super) fn color_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        let color = field.read(cx).text().parse::<Color>();
        if let (InputEvent::Changed, Ok(color)) = (event, color) {
            let part = self.theme_part;
            self.edit_theme(cx, |theme| part.set(theme, color.alpha(1.)));
        }
    }

    pub(super) fn theme_name_changed(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave_field(*event, window, cx);
        let name = field.read(cx).text().to_owned();
        if *event == InputEvent::Changed && name != self.theme().name {
            self.edit_merged("theme name", cx, |sheet| {
                if let Some(own) = &mut sheet.own_theme {
                    Arc::make_mut(own).name = Cow::Owned(name);
                }
            });
        }
    }

    /// Keeps the theme of this map for others, instead of one with its name.
    pub(super) fn keep_theme(&mut self, cx: &mut Context<Self>) {
        let theme = self.theme().clone();
        let message = format!("“{}” can now be used in every map", theme.name);
        self.themes.retain(|other| other.name != theme.name);
        self.themes.push(theme);
        self.schedule_autosave(cx);
        self.show_message(message, cx);
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn theme_sections(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let sheet = self.current();
        let own = sheet.own_theme.as_deref();
        let built_in = THEMES.iter().map(|option| {
            let on = own.is_none() && option.id == self.theme().id;
            theme_card(option, on, palette).on_click(cx.listener(move |this, _, _, cx| {
                this.edit(cx, |sheet| {
                    sheet.theme = option.id.to_string();
                    sheet.own_theme = None;
                });
            }))
        });
        let kept = self.themes.iter().enumerate().map(|(index, option)| {
            let theme = option.clone();
            let remove = icon_button(
                ("forget-theme", index),
                "trash",
                "Remove from My Themes",
                false,
                palette,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.themes.remove(index);
                    this.schedule_autosave(cx);
                    cx.notify();
                }),
            );
            theme_card(option, own == Some(option), palette)
                .child(remove)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let theme = theme.clone();
                    this.edit(cx, |sheet| sheet.own_theme = Some(Arc::new(theme)));
                }))
        });
        let customize = chip("customize", false, palette)
            .child(icon("palette", 15., palette.accent))
            .child("Make My Own")
            .on_click(cx.listener(|this, _, _, cx| this.start_own_theme(cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .children(own.map(|theme| self.theme_editor(theme, palette, cx)))
            .when(!self.themes.is_empty(), |sections| {
                sections.child(section("My themes", palette).child(row().children(kept)))
            })
            .child(
                section("Theme", palette)
                    .child(row().children(built_in))
                    .when(own.is_none(), |themes| themes.child(row().child(customize))),
            )
    }

    fn theme_editor(&self, theme: &Theme, palette: Palette, cx: &Context<Self>) -> Div {
        let keep = chip("keep-theme", false, palette)
            .child(icon("bookmark", 15., palette.accent))
            .child("Keep in My Themes")
            .on_click(cx.listener(|this, _, _, cx| this.keep_theme(cx)));
        section("This map's own theme", palette)
            .gap(px(12.))
            .child(self.field_box(&self.fields.theme_name, palette))
            .child(self.theme_colors(theme, palette, cx))
            .child(self.theme_lines(theme, palette, cx))
            .children((0..3).map(|level| self.theme_level(level, theme, palette, cx)))
            .child(row().child(keep))
    }

    fn theme_colors(&self, theme: &Theme, palette: Palette, cx: &Context<Self>) -> Div {
        let count = theme.branches.len();
        let parts = [
            (Part::Background, "Background"),
            (Part::Text, "Text"),
            (Part::Root, "Centre"),
        ];
        let part_chip = |id: usize, part: Part| {
            chip(("part", id), self.theme_part == part, palette)
                .child(
                    div()
                        .size(px(14.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(palette.border)
                        .bg(hsla(part.of(theme))),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.theme_part = part;
                    this.sync_fields(cx);
                    cx.notify();
                }))
        };
        let named = parts.into_iter().enumerate();
        let named = named.map(|(id, (part, name))| part_chip(id, part).child(name));
        let branches = (0..count).map(|index| part_chip(index + 3, Part::Branch(index)));
        let add = icon_button(
            "add-branch-color",
            "plus",
            "Add Branch Colour",
            false,
            palette,
            cx.listener(move |this, _, _, cx| {
                this.edit_theme(cx, |theme| {
                    let color = theme.root;
                    theme.branches.to_mut().push(color);
                });
                this.theme_part = Part::Branch(count);
                this.sync_fields(cx);
            }),
        );
        let remove = icon_button(
            "remove-branch-color",
            "minus",
            "Remove Last Branch Colour",
            false,
            palette,
            cx.listener(|this, _, _, cx| {
                this.edit_theme(cx, |theme| {
                    theme.branches.to_mut().pop();
                });
            }),
        );
        let swatches = SWATCHES.map(|rgb| {
            div()
                .id(("theme-swatch", rgb as usize))
                .size(px(24.))
                .rounded(px(6.))
                .border_1()
                .border_color(palette.border)
                .bg(hsla(Color::hex(rgb)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    let part = this.theme_part;
                    this.edit_theme(cx, |theme| part.set(theme, Color::hex(rgb)));
                }))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(row().children(named))
            .child(
                row()
                    .items_center()
                    .children(branches)
                    .when(count < Theme::MAX_BRANCHES, |row| row.child(add))
                    .when(count > 1, |row| row.child(remove)),
            )
            .child(row().children(swatches))
            .child(self.field_box(&self.fields.color, palette))
    }

    fn theme_lines(&self, theme: &Theme, palette: Palette, cx: &Context<Self>) -> Div {
        let styles = LineStyle::ALL.map(|option| {
            chip(option.name(), theme.line == option, palette)
                .child(option.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_theme(cx, |theme| theme.line = option);
                }))
        });
        let widths = [(1.2, "Thin"), (2.2, "Medium"), (3.6, "Thick")];
        let widths = widths.map(|(width, name)| {
            let on = (theme.line_width - width).abs() < 0.3;
            chip(name, on, palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_theme(cx, |theme| theme.line_width = width);
                }))
        });
        let tapered = theme.tapered;
        let taper = chip("tapered", tapered, palette)
            .child("Tapered")
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_theme(cx, |theme| theme.tapered = !tapered);
            }));
        section("Lines", palette).child(row().children(styles).children(widths).child(taper))
    }

    fn theme_level(
        &self,
        level: usize,
        theme: &Theme,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let current = theme.levels[level];
        let names = ["Central topic", "Main topics", "Subtopics"];
        let paints = Paint::ALL.map(|option| {
            let id = ("paint", level * 10 + option as usize);
            chip(id, current.paint == option, palette)
                .child(option.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_theme(cx, |theme| theme.levels[level].paint = option);
                }))
        });
        let shapes = Shape::ALL.iter().position(|s| *s == current.shape);
        let next = Shape::ALL[(shapes.unwrap_or(0) + 1) % Shape::ALL.len()];
        let shape = chip(("shape", level), false, palette)
            .child(format!("{} ›", current.shape.name()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.edit_theme(cx, |theme| theme.levels[level].shape = next);
            }));
        let resize = |id: &'static str, icon: &str, hint: &'static str, by: f32| {
            icon_button(
                (id, level),
                icon,
                hint,
                false,
                palette,
                cx.listener(move |this, _, _, cx| {
                    this.edit_theme(cx, |theme| {
                        let size = &mut theme.levels[level].font_size;
                        *size = (*size + by).clamp(8., 72.);
                    });
                }),
            )
        };
        section(names[level], palette)
            .child(row().children(paints).child(shape))
            .child(
                row()
                    .items_center()
                    .child(resize("level-", "minus", "Smaller", -1.))
                    .child(format!("{:.0}", current.font_size))
                    .child(resize("level+", "plus", "Larger", 1.)),
            )
    }
}

fn theme_card(theme: &Theme, on: bool, palette: Palette) -> Stateful<Div> {
    let colors = theme.branches.iter().take(5);
    let colors = colors.map(|c| div().size(px(13.)).rounded(px(7.)).bg(hsla(*c)));
    div()
        .id(format!("theme {}{}", theme.id, theme.name))
        .w(px(116.))
        .p(px(9.))
        .flex()
        .flex_col()
        .gap(px(7.))
        .rounded(px(9.))
        .border_2()
        .border_color(if on { palette.accent } else { palette.border })
        .bg(hsla(theme.background))
        .text_color(hsla(theme.text))
        .cursor_pointer()
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(theme.name.to_string()),
        )
        .child(div().flex().gap(px(4.)).children(colors))
}
