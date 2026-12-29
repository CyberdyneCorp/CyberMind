//! Formatting notes and showing how they look.

use cybermind_core::geometry::pt;
use cybermind_core::{Color, note};
use gpui::prelude::*;
use gpui::{Context, Div, Focusable, Window, canvas, div, px};

use super::Editor;
use super::camera::Camera;
use super::canvas::paint_items;
use crate::ui::{Palette, icon_button, row, section};

/// Space for text in the panel.
const WIDTH: f32 = 242.;
const SIZE: f32 = 13.;

#[derive(Clone, Copy)]
enum Format {
    /// Marks on both sides of the selected text.
    Around(&'static str),
    /// A mark at the beginning of every selected line.
    Lines(&'static str),
}

const FORMATS: [(&str, &str, Format); 7] = [
    ("bold", "Bold", Format::Around("**")),
    ("italic", "Italic", Format::Around("*")),
    ("strikethrough", "Strikethrough", Format::Around("~~")),
    ("code", "Code", Format::Around("`")),
    ("sigma", "Equation", Format::Around("$")),
    ("heading", "Heading", Format::Lines("# ")),
    ("list", "List", Format::Lines("- ")),
];

impl Editor {
    fn format_note(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.fields.note.clone();
        window.focus(&field.focus_handle(cx), cx);
        field.update(cx, |field, cx| match format {
            Format::Around(mark) => field.surround(mark, window, cx),
            Format::Lines(mark) => field.mark_lines(mark, window, cx),
        });
    }

    pub(super) fn note_section(&self, text: &str, palette: Palette, cx: &Context<Self>) -> Div {
        let tools = FORMATS.map(|(icon, hint, format)| {
            icon_button(
                hint,
                icon,
                hint,
                false,
                palette,
                cx.listener(move |this, _, window, cx| this.format_note(format, window, cx)),
            )
        });
        let field = self
            .field_box(&self.fields.note, palette)
            .id("note")
            .min_h(px(150.))
            .max_h(px(380.))
            .overflow_y_scroll();
        section("Note", palette)
            .child(row().gap(px(2.)).children(tools))
            .child(field)
            .children(note::is_formatted(text).then(|| self.note_preview(text, palette, cx)))
    }

    fn note_preview(&self, text: &str, palette: Palette, cx: &Context<Self>) -> Div {
        let dark = self.theme().is_dark();
        let colors = note::Colors {
            text: Color::hex(if dark { 0xf0f1f5 } else { 0x1f222b }),
            link: Color::hex(if dark { 0x7a9dff } else { 0x3a63e0 }),
        };
        let (items, height) = note::layout(text, WIDTH, SIZE, colors);
        let editor = cx.entity();
        let picture = canvas(
            |_, _, _| {},
            move |bounds, _, window, cx| {
                // Map coordinates begin at the top left corner.
                let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let camera = Camera {
                    center: pt(w / 2., h / 2.),
                    zoom: 1.,
                };
                paint_items(&items, &editor, camera, bounds, window, cx);
            },
        );
        let links = note::links(text).into_iter().enumerate();
        let links = links.map(|(index, (name, address))| {
            div()
                .id(("note-link", index))
                .truncate()
                .text_color(palette.accent)
                .cursor_pointer()
                .child(format!("{name} ↗"))
                .on_click(cx.listener(move |this, _, _, cx| this.follow_address(&address, cx)))
        });
        let problem = note::problem(text);
        section("Preview", palette)
            .child(picture.w_full().h(px(height)))
            .children(problem.map(|problem| div().text_color(palette.muted).child(problem)))
            .children(links)
    }
}
