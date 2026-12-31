//! Colours and small building blocks of the interface around the map.

use cybermind_core::{Color, Theme};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Div, Hsla, Render, SharedString, Stateful, Window, div,
    linear_color_stop, linear_gradient, px, rgb, rgba, svg,
};

pub fn hsla(color: Color) -> Hsla {
    rgba(color.to_u32()).into()
}

/// Interface colours, derived from the map theme so both always match.
#[derive(Clone, Copy)]
pub struct Palette {
    pub panel: Hsla,
    pub raised: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub shadow: Hsla,
}

impl Palette {
    pub fn new(theme: &Theme) -> Self {
        let dark = theme.is_dark();
        let (white, black) = (Color::hex(0xffffff), Color::hex(0x0c0d12));
        let base = theme.background;
        let ink = if dark { white } else { Color::hex(0x1f222b) };
        let panel = if dark {
            base.mix(black, 0.25)
        } else {
            base.mix(white, 0.35)
        };
        let raised = if dark { base.mix(white, 0.07) } else { white };
        let accent = Color::hex(if dark { 0x7a9dff } else { 0x3a63e0 });
        Palette {
            panel: hsla(panel),
            raised: hsla(raised),
            border: hsla(ink.alpha(0.12)),
            text: hsla(ink),
            muted: hsla(ink.alpha(0.62)),
            hover: hsla(ink.alpha(0.07)),
            active: hsla(accent.alpha(0.18)),
            accent: hsla(accent),
            on_accent: hsla(accent.readable_text()),
            shadow: hsla(black.alpha(0.25)),
        }
    }
}

pub fn icon(name: &str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

/// The logo of the project, as in `packaging/icon.svg` and on the website.
pub fn logo(size: f32) -> impl IntoElement {
    let light = linear_color_stop(rgb(0x5a7dff), 0.);
    let dark = linear_color_stop(rgb(0x2a2f7a), 1.);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(size * 0.225))
        .bg(linear_gradient(135., light, dark))
        .child(icon("brain-circuit", size * 0.73, gpui::white()))
}

/// A square button with an icon and a tooltip.
pub fn icon_button(
    id: impl Into<gpui::ElementId>,
    name: &str,
    hint: impl Into<SharedString>,
    on: bool,
    palette: Palette,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hint = hint.into();
    let color = if on { palette.accent } else { palette.text };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.))
        .rounded(px(7.))
        .cursor_pointer()
        .when(on, |button| button.bg(palette.active))
        .hover(|style| style.bg(palette.hover))
        .child(icon(name, 17., color))
        .tooltip(move |_, cx| Tooltip::view(hint.clone(), palette, cx))
        .on_click(click)
}

/// A selectable tile, used for every grid of choices.
fn button(id: impl Into<gpui::ElementId>, border: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(border)
        .cursor_pointer()
}

pub fn chip(id: impl Into<gpui::ElementId>, on: bool, palette: Palette) -> Stateful<Div> {
    button(id, if on { palette.accent } else { palette.border })
        .when(on, |chip| chip.bg(palette.active))
        .hover(|style| style.bg(palette.hover))
}

/// The button for what a dialog is there for.
pub fn main_button(id: impl Into<gpui::ElementId>, palette: Palette) -> Stateful<Div> {
    button(id, palette.accent)
        .bg(palette.accent)
        .text_color(palette.on_accent)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .hover(|style| style.opacity(0.9))
}

pub fn section(title: &'static str, palette: Palette) -> Div {
    div().flex().flex_col().gap(px(8.)).child(
        div()
            .text_size(px(11.5))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(palette.muted)
            .child(title),
    )
}

pub fn row() -> Div {
    div().flex().flex_wrap().gap(px(6.))
}

pub struct Tooltip {
    text: SharedString,
    palette: Palette,
}

impl Tooltip {
    pub fn view(text: SharedString, palette: Palette, cx: &mut App) -> gpui::AnyView {
        cx.new(|_| Tooltip { text, palette }).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .mt(px(6.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(self.palette.text)
            .text_color(self.palette.raised)
            .text_size(px(12.))
            .child(self.text.clone())
    }
}

/// What keyboards of this system call the Alt key.
pub fn alt_key(cx: &App) -> &'static str {
    match cx.platform_info().os {
        gpui::OperatingSystem::Mac => "Option",
        _ => "Alt",
    }
}
