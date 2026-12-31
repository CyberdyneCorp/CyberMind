//! Drawing the stage, and the controls on it.

use std::collections::HashMap;
use std::rc::Rc;

use cybermind_core::deck::{ARRANGEMENTS, LOOKS, Slide};
use cybermind_core::geometry::pt;
use cybermind_core::scene::Segment;
use cybermind_core::{Color, Point, Primitive, TopicId, note};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, BoxShadow, Context, Div, Entity, MouseButton, MouseMoveEvent,
    PinchEvent, Pixels, ScrollEvent, Stateful, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, px, quad,
};
use web_time::Instant;

use super::Editor;
use super::camera::Camera;
use super::canvas::{paint_items, scrolled, zoom_factor};
use super::ink::COLORS;
use super::presenter;
use super::stage::{
    Arrangement, Look, Movement, PAST, Panel, Reveal, Settings, Shot, Stage, TRAIL,
};
use crate::commands::{Command, MAP_CONTEXT};
use crate::ui::{Palette, chip, hsla, icon_button, row, section};

/// Intervals for playing by itself, in seconds.
const SECONDS: [u32; 5] = [3, 5, 10, 20, 30];
const LASER: u32 = 0xff2d3d;

/// How a shot is drawn.
struct Drawing<'a> {
    editor: &'a Entity<Editor>,
    background: Color,
    viewport: Bounds<Pixels>,
    /// Lines grow towards topics that appear.
    grows: bool,
}

/// Where a shot is, and how visible.
struct View {
    camera: Camera,
    alpha: f32,
    /// A topic that does not fade with the others.
    steady: Option<(TopicId, f32)>,
}

/// How one topic of it is drawn.
struct Part {
    camera: Camera,
    alpha: f32,
    /// How much of a line is there.
    length: f32,
}

impl Drawing<'_> {
    fn shot(
        &self,
        shot: &Shot,
        view: View,
        light: impl Fn(TopicId) -> f32,
        window: &mut Window,
        cx: &mut App,
    ) {
        let View {
            camera,
            alpha,
            steady,
        } = view;
        let items = &shot.scene.items;
        let whole = Part {
            camera,
            alpha,
            length: 1.,
        };
        let mut done = 0;
        for piece in &shot.scene.pieces {
            self.items(&items[done..piece.items.start], &whole, window, cx);
            done = piece.items.end;
            let light = light(piece.topic);
            let there = (light / PAST).min(1.);
            let node = &shot.layout.nodes[&piece.topic];
            let alpha = match steady {
                Some((id, steady)) if id == piece.topic && !piece.is_line => steady,
                _ => alpha,
            };
            let part = Part {
                camera: match piece.is_line {
                    true => camera,
                    // Comes up while it appears, and a bit more for its turn.
                    false => {
                        let turn = ((light - PAST) / (1. - PAST)).max(0.);
                        let grows = self.grows && node.parent.is_some();
                        let size = if grows { 0.85 + 0.15 * there } else { 1. };
                        let bonus = if node.parent.is_some() { 0.06 } else { 0. };
                        grown(camera, node.rect.center(), size + bonus * turn)
                    }
                },
                alpha: alpha * light,
                length: if self.grows { there } else { 1. },
            };
            self.items(&items[piece.items.clone()], &part, window, cx);
        }
        self.items(&items[done..], &whole, window, cx);
    }

    fn items(&self, items: &[Primitive], part: &Part, window: &mut Window, cx: &mut App) {
        if part.alpha < 0.01 {
            return;
        }
        if part.alpha > 0.995 && part.length >= 1. {
            return paint_items(items, self.editor, part.camera, self.viewport, window, cx);
        }
        let visible = part.camera.visible(self.viewport);
        for item in items.iter().filter(|i| i.bounds().intersects(&visible)) {
            let item = [faded(item, part)];
            paint_items(&item, self.editor, part.camera, self.viewport, window, cx);
            if let [Primitive::Image { rect, .. }] = item {
                // Images cannot be made transparent, so they get a veil.
                let veil = self.background.alpha(1. - part.alpha);
                let bounds = part.camera.rect_to_screen(rect, self.viewport);
                window.paint_quad(fill(bounds, hsla(veil)));
            }
        }
    }
}

/// Draws larger or smaller around a point that stays where it is.
fn grown(camera: Camera, around: Point, size: f32) -> Camera {
    Camera {
        center: around.offset(
            (camera.center.x - around.x) / size,
            (camera.center.y - around.y) / size,
        ),
        zoom: camera.zoom * size,
    }
}

fn faded(item: &Primitive, part: &Part) -> Primitive {
    let fade = |color: Color| color.alpha(color.opacity() * part.alpha);
    let mut item = item.clone();
    match &mut item {
        Primitive::Rect { fill, stroke, .. } => {
            *fill = fill.map(fade);
            if let Some(stroke) = stroke {
                stroke.color = fade(stroke.color);
            }
        }
        Primitive::Path {
            segments,
            fill,
            stroke,
        } => {
            *fill = fill.map(fade);
            if let Some(stroke) = stroke {
                stroke.color = fade(stroke.color);
                if part.length < 1. {
                    *segments = beginning(segments, part.length);
                }
            }
        }
        Primitive::Text(run) => run.color = fade(run.color),
        Primitive::Image { .. } => {}
    }
    item
}

/// The first part of a line. Every piece of it counts the same.
fn beginning(segments: &[Segment], share: f32) -> Vec<Segment> {
    let count = segments.iter().filter(|s| !matches!(s, Segment::Move(_)));
    let mut left = count.count() as f32 * share;
    let mut at = Point::default();
    let mut result = Vec::new();
    for segment in segments {
        let t = left.min(1.);
        match *segment {
            Segment::Move(p) => {
                at = p;
                result.push(*segment);
                continue;
            }
            Segment::Line(p) => {
                result.push(Segment::Line(at.lerp(p, t)));
                at = p;
            }
            Segment::Cubic(a, b, end) => {
                let (first, middle, last) = (at.lerp(a, t), a.lerp(b, t), b.lerp(end, t));
                let (c, d) = (first.lerp(middle, t), middle.lerp(last, t));
                result.push(Segment::Cubic(first, c, c.lerp(d, t)));
                at = end;
            }
            Segment::Close => result.extend((t >= 1.).then_some(Segment::Close)),
        }
        left -= t;
        if left <= 0. {
            break;
        }
    }
    result
}

fn soft_spot(at: gpui::Point<Pixels>, radius: f32, color: Color, window: &mut Window) {
    let size = gpui::size(px(radius), px(radius));
    let bounds = Bounds::centered_at(at, size);
    let shadow = BoxShadow {
        color: hsla(color),
        offset: gpui::Point::default(),
        blur_radius: px(radius),
        spread_radius: px(radius * 0.3),
        inset: false,
    };
    window.paint_drop_shadows(bounds, px(radius / 2.).into(), &[shadow]);
}

fn paint_laser(trail: &[(gpui::Point<Pixels>, Instant)], window: &mut Window) {
    let red = Color::hex(LASER);
    let dot = |at, size: f32, color: Color, window: &mut Window| {
        let bounds = Bounds::centered_at(at, gpui::size(px(size), px(size)));
        window.paint_quad(quad(
            bounds,
            px(size / 2.),
            hsla(color),
            px(0.),
            gpui::transparent_black(),
            gpui::BorderStyle::Solid,
        ));
    };
    for pair in trail.windows(2) {
        let [(from, _), (to, at)] = pair else {
            continue;
        };
        let left = 1. - (at.elapsed().as_secs_f32() / TRAIL).min(1.);
        // Close enough together to look like a line.
        let delta = *to - *from;
        let count = (f32::from(delta.x).hypot(f32::from(delta.y)) / 3.).ceil() as usize;
        for index in 0..count.min(200) {
            let share = index as f32 / count as f32;
            let at = gpui::point(from.x + delta.x * share, from.y + delta.y * share);
            dot(at, 3. + 8. * left, red.alpha(0.5 * left), window);
        }
    }
    if let Some((at, _)) = trail.last() {
        soft_spot(*at, 26., red.alpha(0.9), window);
        dot(*at, 13., red, window);
        dot(*at, 5., Color::hex(0xffffff), window);
    }
}

pub(super) fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

impl Editor {
    pub(super) fn render_stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.load_images(cx);
        let settings = self.stage_settings;
        let palette = Palette::new(self.stage_theme());
        if self.stage.as_mut().is_some_and(|s| s.frame(settings)) {
            window.request_animation_frame();
        }
        if self.stage.as_ref().is_some_and(|s| s.screen.is_some()) {
            return self.render_desk(palette, window, cx);
        }
        let Some(stage) = &self.stage else {
            return div();
        };
        let picture = stage_picture(cx.entity(), false).size_full();
        let view = self
            .stage_surface(stage, window, cx)
            .size_full()
            .child(picture)
            .child(self.stage_progress(stage, palette))
            .children(
                stage
                    .shows_notes
                    .then(|| self.stage_notes(stage, palette, cx)),
            )
            .children(self.stage_panel(stage, palette, cx))
            .children(stage.shows_controls().then(|| {
                let bar = self.stage_bar(stage, palette, cx);
                at_bottom(20.).child(bar)
            }));
        let is_black = stage.is_black;
        self.stage_root(cx)
            .relative()
            .text_color(palette.text)
            .child(view)
            .when(is_black, |view| view.child(black_screen(cx)))
    }

    /// Hears the keyboard.
    pub(super) fn stage_root(&self, cx: &Context<Self>) -> Div {
        div()
            .size_full()
            .key_context(MAP_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::stage_key))
    }

    /// Hears the mouse, on the slide itself or on the picture of it.
    pub(super) fn stage_surface(
        &self,
        stage: &Stage,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let leads = |stage: &Stage, at| {
            let is_free = stage.laser.is_none() && stage.pen.is_none() && stage.panel.is_none();
            is_free && stage.leads_on(stage.on_slide(at))
        };
        let leads_on = leads(stage, window.mouse_position());
        div()
            .id("stage")
            .relative()
            .overflow_hidden()
            .when(leads_on, |view| view.cursor_pointer())
            .when(stage.pen.is_some(), |view| view.cursor_crosshair())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    let settings = this.stage_settings;
                    let Some(stage) = &mut this.stage else { return };
                    let at = stage.on_slide(event.position);
                    if stage.press_pen(at, settings) {
                        cx.notify();
                    } else {
                        this.stage_clicked(at, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, window, cx| this.run(Command::Left, window, cx)),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                let Some(stage) = &mut this.stage else { return };
                if event.pressed_button != Some(MouseButton::Left) {
                    stage.ink.end();
                }
                let changes = stage.pointer(stage.on_slide(event.position));
                if changes || leads(stage, event.position) != leads_on {
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let Some(stage) = &mut this.stage else { return };
                let delta = scrolled(event);
                if event.modifiers.platform || event.modifiers.control {
                    stage.zoom_at(stage.on_slide(event.position), zoom_factor(delta));
                } else {
                    stage.pan(delta);
                }
                cx.notify();
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                if let Some(stage) = &mut this.stage {
                    stage.zoom_at(stage.on_slide(event.position), 1. + event.delta);
                    cx.notify();
                }
            }))
    }

    pub(super) fn stage_panel(
        &self,
        stage: &Stage,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        match stage.panel? {
            Panel::Overview => Some(self.stage_overview(stage, palette, cx)),
            Panel::Settings => Some(self.stage_settings_panel(palette, cx)),
        }
    }

    /// What comes after the next step, as large as it fits.
    pub(super) fn paint_next(
        bounds: Bounds<Pixels>,
        editor: &Entity<Editor>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = editor.read(cx);
        let settings = this.stage_settings;
        let Some(stage) = &this.stage else { return };
        let (Some(at), Some((_, shot))) = (stage.upcoming(settings), &stage.next) else {
            return;
        };
        let shot = shot.clone();
        let ids = shot.layout.order.iter();
        let light: HashMap<_, _> = ids.map(|id| (*id, stage.goal(at, *id, settings))).collect();
        let background = this.stage_theme().background;
        paint_background(settings.look, background, bounds, window);
        let drawing = Drawing {
            editor,
            background,
            viewport: bounds,
            grows: false,
        };
        let view = View {
            camera: super::stage::fitted(shot.layout.bounds(), bounds),
            alpha: 1.,
            steady: None,
        };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            drawing.shot(&shot, view, |id| light[&id], window, cx);
        });
    }

    /// Draws the slide. In the presenter view it is smaller than the audience
    /// sees it, but shows the same.
    pub(super) fn paint_stage(
        bounds: Bounds<Pixels>,
        editor: &Entity<Editor>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = editor.read(cx);
        let Some(stage) = &this.stage else { return };
        let settings = this.stage_settings;
        let theme = this.stage_theme();
        let (background, is_dark) = (theme.background, theme.is_dark());
        let viewport = stage.viewport.get();
        let scale = bounds.size.width / viewport.size.width.max(px(1.));
        let scaled = |camera: Camera| Camera {
            zoom: camera.zoom * scale,
            ..camera
        };
        let shot = stage.shot.clone();
        let light = stage.light.clone();
        let light = move |id| light.get(&id).copied().unwrap_or(1.);
        let (camera, arrival) = (scaled(stage.camera), stage.arrival());
        let leaving = stage.departure().map(|(leaving, camera, alpha)| {
            let steady = leaving.shared.map(|id| (id, 0.));
            let page = stage.page(leaving.topic, &leaving.shot, settings);
            let view = View {
                camera: scaled(camera),
                alpha,
                steady,
            };
            (leaving.shot.clone(), view, stage.ink.items(page))
        });
        let shared = stage.leaving.as_ref().and_then(|leaving| leaving.shared);
        let view = View {
            camera,
            alpha: arrival,
            steady: shared.map(|id| (id, 1.)),
        };
        let spot = stage.current().and_then(|id| shot.layout.nodes.get(&id));
        let spot = spot.map(|node| (stage.glow, node.color));
        let ink = stage.ink.items(stage.current_page(settings));
        let mut laser = stage.laser.clone();
        for (at, _) in laser.iter_mut().flatten() {
            *at = presenter::carry(*at, viewport, bounds);
        }

        paint_background(settings.look, background, bounds, window);
        if let Some((at, color)) = spot.filter(|_| settings.look != Look::Map) {
            let at = camera.to_screen(at, bounds);
            let radius = f32::from(bounds.size.height) * 0.3;
            let strength = if is_dark { 0.3 } else { 0.16 };
            soft_spot(at, radius, color.alpha(strength * arrival), window);
        }
        let drawing = Drawing {
            editor,
            background,
            viewport: bounds,
            grows: settings.reveal == Reveal::Hidden && settings.movement == Movement::Slides,
        };
        let on_top = |view: &View| Part {
            camera: view.camera,
            alpha: view.alpha,
            length: 1.,
        };
        if let Some((shot, view, ink)) = leaving {
            let part = on_top(&view);
            drawing.shot(&shot, view, |_| 1., window, cx);
            drawing.items(&ink, &part, window, cx);
        }
        let part = on_top(&view);
        drawing.shot(&shot, view, light, window, cx);
        drawing.items(&ink, &part, window, cx);
        if let Some(trail) = laser {
            paint_laser(&trail, window);
        }
    }

    // ---- controls ------------------------------------------------------

    /// A thin line at the bottom.
    pub(super) fn stage_progress(&self, stage: &Stage, palette: Palette) -> Div {
        let steps = stage.slide().steps.len().max(1) as f32;
        let part = stage.step as f32 / (steps + 1.);
        let last = stage.is_at_end(self.stage_settings);
        let done = (stage.index as f32 + part) / stage.slides.len().max(1) as f32;
        let done = if last { 1. } else { done };
        div()
            .absolute()
            .left_0()
            .bottom_0()
            .h(px(3.))
            .w(gpui::relative(done))
            .bg(palette.accent)
            .opacity(0.7)
    }

    pub(super) fn stage_bar(
        &self,
        stage: &Stage,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let has_screen = stage.screen.is_some();
        let button =
            |icon: &'static str,
             hint: &'static str,
             on: bool,
             click: fn(&mut Editor, &mut Window, &mut Context<Editor>)| {
                icon_button(
                    hint,
                    icon,
                    hint,
                    on,
                    palette,
                    cx.listener(move |this, _, window, cx| {
                        click(this, window, cx);
                        cx.notify();
                    }),
                )
            };
        let gap = || div().w(px(1.)).h(px(18.)).mx(px(5.)).bg(palette.border);
        let is_playing = stage.playing.is_some();
        let (current, count) = (stage.index + 1, stage.slides.len());
        div()
            .id("stage-bar")
            .on_hover(cx.listener(|this, is_on: &bool, _, _| {
                this.on_stage(|stage| {
                    stage.is_on_bar = *is_on;
                    stage.pointer_moved = Instant::now();
                })
            }))
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(5.))
            .rounded(px(12.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .occlude()
            .child(button(
                "chevrons-left",
                "Previous Slide (Alt+Left)",
                false,
                |this, _, cx| this.turn(false, cx),
            ))
            .child(button(
                "chevron-left",
                "Back (Left)",
                false,
                |this, window, cx| this.run(Command::Left, window, cx),
            ))
            .child(
                div()
                    .min_w(px(58.))
                    .text_center()
                    .child(format!("{current} / {count}")),
            )
            .child(button(
                "chevron-right",
                "Next (Right)",
                false,
                |this, window, cx| this.run(Command::Right, window, cx),
            ))
            .child(button(
                "chevrons-right",
                "Next Slide (Alt+Right)",
                false,
                |this, _, cx| this.turn(true, cx),
            ))
            .child(gap())
            .child(button(
                if is_playing { "pause" } else { "play" },
                if is_playing { "Pause (P)" } else { "Play (P)" },
                is_playing,
                |this, _, _| this.on_stage(Stage::toggle_playing),
            ))
            .child(button(
                "layout-grid",
                "All Slides (O)",
                stage.panel == Some(Panel::Overview),
                |this, _, _| this.on_stage(|stage| stage.toggle_panel(Panel::Overview)),
            ))
            .child(button(
                "pointer",
                "Laser Pointer (L)",
                stage.laser.is_some(),
                |this, window, _| {
                    let at = window.mouse_position();
                    this.on_stage(|stage| stage.toggle_laser(at));
                },
            ))
            .child(button(
                "pencil",
                "Draw (D)",
                stage.pen.is_some(),
                |this, _, _| this.on_stage(Stage::toggle_pen),
            ))
            .children(stage.pen.map(|pen| pen_colors(pen, palette, cx)))
            .children(stage.pen.map(|_| {
                button("eraser", "Erase Drawing (E)", false, |this, _, _| {
                    this.erase_ink()
                })
            }))
            .children((!has_screen).then(|| {
                button(
                    "notebook-pen",
                    "Notes (N)",
                    stage.shows_notes,
                    |this, _, _| this.on_stage(|stage| stage.shows_notes = !stage.shows_notes),
                )
            }))
            .child(button(
                "moon",
                "Black Screen (B)",
                stage.is_black,
                |this, _, _| this.on_stage(|stage| stage.is_black = !stage.is_black),
            ))
            .child(gap())
            .children(presenter::IS_POSSIBLE.then(|| {
                button(
                    "monitor",
                    "Presenter View (V)",
                    has_screen,
                    |this, window, cx| this.toggle_presenter_view(window, cx),
                )
            }))
            .child(button(
                "settings-2",
                "Settings (,)",
                stage.panel == Some(Panel::Settings),
                |this, _, _| this.on_stage(|stage| stage.toggle_panel(Panel::Settings)),
            ))
            .child(button(
                "maximize",
                "Full Screen (F)",
                false,
                |this, window, cx| this.toggle_stage_full_screen(window, cx),
            ))
            // The presenter view has a large one.
            .children((!has_screen).then(|| {
                div()
                    .min_w(px(48.))
                    .text_center()
                    .text_color(palette.muted)
                    .child(clock(stage.began.elapsed().as_secs()))
            }))
            .child(button(
                "x",
                "End Presentation (Esc)",
                false,
                |this, window, cx| this.run(Command::Present, window, cx),
            ))
    }

    pub(super) fn on_stage(&mut self, change: impl FnOnce(&mut Stage)) {
        if let Some(stage) = &mut self.stage {
            change(stage);
        }
    }

    /// The note of the current topic, or of the topic of the slide.
    pub(super) fn note_content(
        &self,
        stage: &Stage,
        width: f32,
        size: f32,
        palette: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let sheet = self.current();
        let current = stage.current().or(Some(sheet.root)).into_iter();
        let topics = current.chain(stage.slide().topic);
        let text = topics
            .filter_map(|id| sheet.get(id))
            .map(|topic| topic.content.note.as_str())
            .find(|note| !note.trim().is_empty());
        let Some(text) = text else {
            let nothing = div().text_color(palette.muted);
            return nothing
                .child("There is no note for this topic")
                .into_any_element();
        };
        let is_dark = self.stage_theme().is_dark();
        let colors = note::Colors {
            text: Color::hex(if is_dark { 0xf0f1f5 } else { 0x1f222b }),
            link: Color::hex(if is_dark { 0x7a9dff } else { 0x3a63e0 }),
        };
        let (items, height) = note::layout(text, width, size, colors);
        note_picture(items, cx.entity())
            .w_full()
            .h(px(height))
            .into_any_element()
    }

    fn stage_notes(&self, stage: &Stage, palette: Palette, cx: &Context<Self>) -> Div {
        let width = 640_f32.min(f32::from(stage.viewport.get().size.width) - 80.);
        let paper = div()
            .id("stage-notes")
            .w(px(width))
            .max_h(px(240.))
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(12.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .occlude()
            .child(self.note_content(stage, width - 32., 17., palette, cx));
        at_bottom(76.).child(paper)
    }

    fn stage_overview(&self, stage: &Stage, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let sheet = self.current();
        let cards = stage.slides.iter().enumerate().map(|(index, slide)| {
            let title = slide
                .topic
                .map_or("The whole map", |id| sheet.content(id).caption());
            let is_current = index == stage.index;
            div()
                .id(("stage-slide", index))
                .w(px(232.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(6.))
                .rounded(px(10.))
                .border_2()
                .border_color(if is_current {
                    palette.accent
                } else {
                    palette.border
                })
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .child(self.stage_thumbnail(slide.clone(), cx).w_full().h(px(128.)))
                .child(div().px(px(4.)).truncate().child(format!(
                    "{}  {}",
                    index + 1,
                    title.replace('\n', " ")
                )))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.on_stage(|stage| stage.panel = None);
                    this.show_step(index, 0, cx);
                }))
        });
        let mut veil = palette.panel;
        veil.a = 0.97;
        div()
            .id("stage-overview")
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .occlude()
            .bg(veil)
            .p(px(40.))
            .pb(px(90.))
            .child(row().justify_center().gap(px(16.)).children(cards))
            .into_any_element()
    }

    /// Drawn only when it is on the screen, because a map can have hundreds.
    fn stage_thumbnail(&self, slide: Slide, cx: &Context<Self>) -> gpui::Canvas<Entity<Editor>> {
        let editor = cx.entity();
        canvas(
            move |_, _, _| editor,
            move |bounds, editor, window, cx| {
                if !bounds.intersects(&window.content_mask().bounds) {
                    return;
                }
                let this = editor.read(cx);
                let shot = Rc::new(this.shoot(&slide, bounds));
                let (look, background) = (this.stage_settings.look, this.stage_theme().background);
                let camera = super::stage::fitted(shot.layout.bounds(), bounds);
                paint_background(look, background, bounds, window);
                let mask = gpui::ContentMask { bounds };
                window.with_content_mask(Some(mask), |window| {
                    paint_items(&shot.scene.items, &editor, camera, bounds, window, cx);
                });
            },
        )
    }

    fn stage_settings_panel(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let settings = self.stage_settings;
        let choice = |name: &'static str, on: bool, change: Box<dyn Fn(&mut Settings)>| {
            chip(name, on, palette)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.change_stage(&change, cx)))
        };
        let movement = [
            ("Slides", Movement::Slides),
            ("Flight over the map", Movement::Flight),
        ]
        .map(|(name, to)| {
            let change = move |s: &mut Settings| s.movement = to;
            choice(name, settings.movement == to, Box::new(change))
        });
        let looks = [Look::Black, Look::Midnight, Look::Light, Look::Map];
        let looks = looks.into_iter().enumerate().map(|(index, to)| {
            let name = LOOKS
                .get(index)
                .map_or("Theme of the map", |look| match &look.name {
                    std::borrow::Cow::Borrowed(name) => *name,
                    std::borrow::Cow::Owned(_) => "",
                });
            let change = move |s: &mut Settings| s.look = to;
            choice(name, settings.look == to, Box::new(change))
        });
        let reveal = [
            ("Dimmed", Reveal::Dimmed),
            ("Hidden", Reveal::Hidden),
            ("All at once", Reveal::All),
        ]
        .map(|(name, to)| {
            let change = move |s: &mut Settings| s.reveal = to;
            choice(name, settings.reveal == to, Box::new(change))
        });
        let fixed = ARRANGEMENTS.map(|s| (s.name(), Arrangement::As(s)));
        let arrangements = [
            ("Best fit", Arrangement::Best),
            ("As in the map", Arrangement::Map),
        ];
        let arrangements = arrangements.into_iter().chain(fixed).map(|(name, to)| {
            let change = move |s: &mut Settings| s.arrangement = to;
            choice(name, settings.arrangement == to, Box::new(change))
        });
        let seconds = SECONDS.map(|seconds| {
            chip(
                ("stage-seconds", seconds as usize),
                settings.seconds == seconds,
                palette,
            )
            .child(format!("{seconds} s"))
            .on_click(
                cx.listener(move |this, _, _, cx| this.change_stage(|s| s.seconds = seconds, cx)),
            )
        });
        let full = [("Full screen", true), ("In the window", false)].map(|(name, to)| {
            let change = move |s: &mut Settings| s.full_screen = to;
            choice(name, settings.full_screen == to, Box::new(change))
        });
        let has_slides = settings.movement == Movement::Slides;
        let panel = div()
            .id("stage-settings")
            .w(px(430.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(16.))
            .rounded(px(12.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .occlude()
            .child(section("Movement", palette).child(row().children(movement)))
            .child(section("Look", palette).child(row().children(looks)))
            .child(section("What comes later is", palette).child(row().children(reveal)))
            .when(has_slides, |panel| {
                let title = "Arrangement of a slide";
                panel.child(section(title, palette).child(row().children(arrangements)))
            })
            .child(section("When playing, go on after", palette).child(row().children(seconds)))
            .child(section("At the start", palette).child(row().children(full)));
        at_bottom(76.).child(panel).into_any_element()
    }
}

/// In the middle, so far from the lower edge.
fn at_bottom(distance: f32) -> Div {
    div()
        .absolute()
        .bottom(px(distance))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
}

/// Draws the slide for the audience. Its window decides about the size, and only
/// one of them may: two would change it in turns and never stop drawing.
pub(super) fn stage_picture(
    editor: Entity<Editor>,
    is_own_window: bool,
) -> gpui::Canvas<Entity<Editor>> {
    canvas(
        move |bounds, _, cx| {
            editor.update(cx, |this, cx| {
                let stage = this.stage.as_ref();
                let stage = stage.filter(|stage| stage.screen.is_some() == is_own_window);
                let viewport = stage.map(|stage| stage.viewport.clone());
                if viewport.is_some_and(|viewport| viewport.replace(bounds) != bounds) {
                    this.stage_resized(cx);
                }
            });
            editor
        },
        |bounds, editor, window, cx| Editor::paint_stage(bounds, &editor, window, cx),
    )
}

fn black_screen(cx: &Context<Editor>) -> Div {
    let black = div().absolute().inset_0().bg(gpui::black()).occlude();
    black.on_mouse_down(
        MouseButton::Left,
        cx.listener(|this, _, _, cx| {
            this.on_stage(|stage| stage.is_black = false);
            cx.notify();
        }),
    )
}

fn pen_colors(pen: usize, palette: Palette, cx: &Context<Editor>) -> Div {
    let dots = COLORS.into_iter().enumerate().map(|(index, color)| {
        let is_on = index == pen;
        div()
            .id(("pen-color", index))
            .size(px(20.))
            .rounded_full()
            .border_2()
            .border_color(if is_on { palette.text } else { palette.raised })
            .bg(hsla(Color::hex(color)))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.on_stage(|stage| stage.pen = Some(index));
                cx.notify();
            }))
    });
    div().flex().gap(px(4.)).px(px(4.)).children(dots)
}

fn paint_background(look: Look, color: Color, bounds: Bounds<Pixels>, window: &mut Window) {
    if look != Look::Midnight {
        return window.paint_quad(fill(bounds, hsla(color)));
    }
    let light = linear_color_stop(hsla(Color::hex(0x1b2560)), 0.);
    let dark = linear_color_stop(hsla(Color::hex(0x060818)), 1.);
    window.paint_quad(fill(bounds, linear_gradient(160., light, dark)));
}

fn note_picture(items: Vec<Primitive>, editor: Entity<Editor>) -> gpui::Canvas<()> {
    canvas(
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_grows_from_its_start() {
        let line = [
            Segment::Move(pt(0., 0.)),
            Segment::Line(pt(10., 0.)),
            Segment::Line(pt(10., 10.)),
        ];
        let half = beginning(&line, 0.75);
        assert_eq!(half.last(), Some(&Segment::Line(pt(10., 5.))));
        assert_eq!(beginning(&line, 1.), line);
        assert_eq!(beginning(&line, 0.25).len(), 2);
    }

    #[test]
    fn growing_keeps_the_middle_in_place() {
        let camera = Camera {
            center: pt(5., 7.),
            zoom: 2.,
        };
        let size = gpui::size(px(800.), px(600.));
        let viewport = Bounds::new(gpui::Point::default(), size);
        let at = pt(40., 30.);
        let before = camera.to_screen(at, viewport);
        let after = grown(camera, at, 1.3).to_screen(at, viewport);
        assert!((before - after).magnitude() < 0.01);
    }

    #[test]
    fn the_clock_shows_hours_only_when_needed() {
        assert_eq!(clock(75), "1:15");
        assert_eq!(clock(3725), "1:02:05");
    }
}
