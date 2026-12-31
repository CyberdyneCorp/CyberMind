//! Draws the scene and everything that floats above the map.

use cybermind_core::font;
use cybermind_core::geometry::pt;
use cybermind_core::layout::title_area;
use cybermind_core::math;
use cybermind_core::scene::{Segment, Stroke, TextRun as MapText, bezier};
use cybermind_core::{Color, Point, Primitive, Rect};
use gpui::prelude::*;
use gpui::{
    App, BorderStyle, Bounds, Context, FillOptions, FillRule, FontStyle, FontWeight, MouseButton,
    MouseMoveEvent, MouseUpEvent, PathBuilder, PathStyle, PinchEvent, Pixels, ScrollDelta,
    ScrollEvent, StrikethroughStyle, TextAlign, TextRun, Window, canvas, div, fill, px, quad,
};

use super::camera::Camera;
use super::drag::Drag;
use super::rearrange::{Carried, short_title};
use super::{Editor, Selection, TitleEdit};
use crate::ui::hsla;

/// Text smaller than this on screen is drawn as a bar.
const READABLE: f32 = 3.5;

impl Editor {
    pub(super) fn render_canvas(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.scene.is_none() {
            self.load_images(cx);
        }
        let scene = self.scene();
        let overlay = self.overlay();
        let camera = self.camera;
        let viewport = self.viewport.clone();
        let editor = cx.entity();
        let map = canvas(
            move |bounds, _, cx| {
                if viewport.replace(bounds) != bounds {
                    editor.update(cx, |editor, cx| editor.viewport_changed(cx));
                }
                editor
            },
            move |bounds, editor, window, cx| {
                window.paint_quad(fill(bounds, hsla(scene.background)));
                paint_items(&scene.items, &editor, camera, bounds, window, cx);
                paint_items(&overlay, &editor, camera, bounds, window, cx);
                follow_pointer(editor, window);
            },
        );
        let connecting = self.connecting.is_some();
        div()
            .id("map")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hsla(self.theme().background))
            .when(connecting, |map| map.cursor_crosshair())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::canvas_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::canvas_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::canvas_mouse_down))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.canvas_hover(event, cx)))
            .on_scroll(cx.listener(Self::canvas_scroll))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_at(event.position, 1. + event.delta, cx);
            }))
            .child(map.size_full())
    }

    fn canvas_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = scrolled(event);
        if event.modifiers.platform || event.modifiers.control {
            self.zoom_at(event.position, zoom_factor(delta), cx);
        } else {
            self.pan(delta, cx);
        }
    }

    /// Where the text field for the title of a topic at `rect` is, on the map.
    pub(super) fn title_field(&self, edit: &TitleEdit, rect: Rect) -> Rect {
        let Some(measured) = self.layout.boxes.get(&edit.id) else {
            return rect;
        };
        let width = match measured.is_header() {
            true => measured.width,
            false => measured.room(rect).w,
        };
        let width = (width + 28.).max(measured.font_size * 7.);
        let title = measured.title_area(rect);
        let area = Rect::centered(title.center(), width, title.h);
        // The topic itself is the preview of a formula, so keep it visible.
        if edit.equation || has_formula(&self.current().content(edit.id).title) {
            let top = rect.bottom() + 10. / self.camera.zoom;
            return Rect::new(area.x, top, area.w, measured.font_size * font::LINE_HEIGHT);
        }
        area
    }

    /// The text field over the topic being edited.
    pub(super) fn render_title_edit(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let edit = self.title_edit.as_ref()?;
        let rect = *self.shown.get(&edit.id)?;
        let measured = self.layout.boxes.get(&edit.id)?;
        let viewport = self.viewport.get();
        let zoom = self.camera.zoom;
        let palette = self.palette();
        let bounds = self.title_field(edit, rect);
        let bounds = self.camera.rect_to_screen(bounds, viewport);
        let text = edit.input.read(cx).text();
        let has_math = edit.equation || has_formula(text);
        let hint = has_math.then(|| formula_hint(text)).flatten();
        let position = bounds.origin - viewport.origin;
        let weight = if measured.bold {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        Some(
            div()
                .absolute()
                .left(position.x)
                .top(position.y)
                .w(bounds.size.width)
                .min_h(bounds.size.height)
                .flex()
                .flex_col()
                .justify_center()
                .px(px(10. * zoom))
                .py(px(3. * zoom))
                .rounded(px(8. * zoom))
                .bg(palette.raised)
                .border_2()
                .border_color(palette.accent)
                .shadow_lg()
                .text_color(palette.text)
                .text_size(px(measured.font_size * zoom))
                .line_height(px(measured.font_size * zoom * font::LINE_HEIGHT))
                .font_weight(weight)
                .occlude()
                .child(edit.input.clone())
                .children(hint.map(|hint| {
                    div()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(palette.muted)
                        .child(hint)
                })),
        )
    }

    /// The colour of what is selected.
    pub(super) fn accent(&self) -> Color {
        Color::hex(if self.theme().is_dark() {
            0x7a9dff
        } else {
            0x3a63e0
        })
    }

    /// Selection, handles and drag feedback, in map coordinates.
    fn overlay(&self) -> Vec<Primitive> {
        let mut items = Vec::new();
        let accent = self.accent();
        let unit = 1. / self.camera.zoom;
        let frame = |rect: Rect, by: f32, width: f32| Primitive::Rect {
            rect: rect.inflate(by * unit, by * unit),
            radius: 8. * unit.min(1.6) + 2.,
            fill: None,
            stroke: Stroke::solid(accent, width * unit),
        };
        let shown = |id| self.shown.get(&id).copied();
        if let Some(rect) = self
            .hovered
            .filter(|id| !self.is_selected(*id))
            .and_then(shown)
        {
            items.push(frame(rect, 3., 1.));
        }
        for rect in self.marked().iter().filter_map(|id| shown(*id)) {
            items.push(Primitive::Rect {
                rect: rect.inflate(5. * unit, 5. * unit),
                radius: 8. * unit.min(1.6) + 3.,
                fill: Some(Color::hex(0x30a46c).alpha(0.16)),
                stroke: Stroke::solid(Color::hex(0x30a46c), 1.5 * unit),
            });
        }
        self.overlay_people(unit, &mut items);
        for rect in self.topics().iter().filter_map(|id| shown(*id)) {
            items.push(frame(rect, 4., 2.));
        }
        self.overlay_new_lines(unit, &mut items);
        self.overlay_handles(&mut items);
        self.overlay_dots(accent, unit, &mut items);
        match self.selection {
            Selection::Relationship(index) if self.in_diagram() => {
                let line = self.shown_layout().connector(self.current(), index);
                items.extend(line.map(|line| Primitive::Path {
                    segments: line.segments,
                    fill: None,
                    stroke: Stroke::solid(accent.alpha(0.45), 7. * unit),
                }));
            }
            Selection::Relationship(index) => self.overlay_bend(index, accent, unit, &mut items),
            Selection::Boundary(id, index) => {
                let sheet = self.current();
                let topic = sheet.topic(id);
                let boundary = &topic.boundaries[index];
                let layout = self.shown_layout();
                if let Some(rect) = layout.boundary(sheet, topic, boundary.first, boundary.last) {
                    items.push(frame(rect, 2., 2.5));
                }
            }
            Selection::Callout(id, index) => {
                let layout = self.shown_layout();
                let node = layout.nodes.get(&id);
                let area = node.and_then(|node| {
                    let mut callouts = layout.boxes[&id].callouts(node.rect);
                    callouts.nth(index).map(|(_, area)| area)
                });
                items.extend(area.map(|area| frame(area, 2., 2.)));
            }
            Selection::Row(id, index) => {
                let measured = self.layout.boxes.get(&id);
                let area = shown(id).and_then(|rect| measured?.row_area(rect, index));
                items.extend(area.map(|area| Primitive::Rect {
                    rect: area.inflate(-2., 0.),
                    radius: 3.,
                    fill: Some(accent.alpha(0.16)),
                    stroke: Stroke::solid(accent, 1.5 * unit),
                }));
            }
            _ => {}
        }
        self.overlay_drag(accent, unit, &mut items);
        items
    }

    /// The selected relationship, with a dot where it is bent.
    fn overlay_bend(&self, index: usize, accent: Color, unit: f32, items: &mut Vec<Primitive>) {
        let Some(curve) = self.shown_layout().relationship(self.current(), index) else {
            return;
        };
        let ([a, b, c, d], middle) = (curve, bezier(&curve, 0.5));
        items.push(Primitive::Path {
            segments: vec![Segment::Move(a), Segment::Cubic(b, c, d)],
            fill: None,
            stroke: Stroke::solid(accent.alpha(0.45), 7. * unit),
        });
        // The title is a handle as well.
        let title = title_area(&self.current().relationships[index].title, middle);
        let size = 11. * unit;
        items.push(match title {
            Some(title) => Primitive::Rect {
                rect: title.inflate(2. * unit, 2. * unit),
                radius: 7.,
                fill: None,
                stroke: Stroke::solid(accent, 2. * unit),
            },
            None => Primitive::Rect {
                rect: Rect::centered(middle, size, size),
                radius: size / 2.,
                fill: Some(self.theme().background),
                stroke: Stroke::solid(accent, 2. * unit),
            },
        });
    }

    /// Connectors that an assistant has added.
    fn overlay_new_lines(&self, unit: f32, items: &mut Vec<Primitive>) {
        if self.marked_lines().is_empty() {
            return;
        }
        let layout = self.shown_layout();
        for index in self.marked_lines() {
            let line = layout.connector(self.current(), *index);
            items.extend(line.map(|line| Primitive::Path {
                segments: line.segments,
                fill: None,
                stroke: Stroke::solid(Color::hex(0x30a46c).alpha(0.4), 7. * unit),
            }));
        }
    }

    /// Dots around shapes from which connectors are drawn, and the corners that
    /// change the size of a shape or image.
    fn overlay_dots(&self, accent: Color, unit: f32, items: &mut Vec<Primitive>) {
        let background = self.theme().background;
        let dots = self.dotted().into_iter().flat_map(|id| self.dots(id));
        for dot in dots.chain(self.lifeline_dot()) {
            items.push(Primitive::Rect {
                rect: Rect::centered(dot, 9. * unit, 9. * unit),
                radius: 4.5 * unit,
                fill: Some(background),
                stroke: Stroke::solid(accent, 1.6 * unit),
            });
        }
        let shape = self.corner().map(|(_, corner)| corner);
        let image = self.image_corner().map(|(_, corner)| corner);
        let is_still = self.animated_at.is_none();
        let corners = shape.into_iter().chain(image).filter(|_| is_still);
        items.extend(corners.map(|corner| Primitive::Rect {
            rect: Rect::centered(corner, 9. * unit, 9. * unit),
            radius: 2. * unit,
            fill: Some(accent),
            stroke: Stroke::solid(background, 1.4 * unit),
        }));
    }

    /// A connector while it is drawn, and guides and groups while shapes move.
    fn overlay_shapes(&self, accent: Color, unit: f32, items: &mut Vec<Primitive>) {
        let highlight = |id: &cybermind_core::TopicId| {
            let rect = self.shown.get(id)?;
            Some(Primitive::Rect {
                rect: rect.inflate(5. * unit, 5. * unit),
                radius: 10.,
                fill: Some(accent.alpha(0.12)),
                stroke: Stroke::solid(accent, 2. * unit),
            })
        };
        match &self.drag {
            Drag::Shapes(shapes) => {
                let Some(moved) = &shapes.moved else { return };
                items.extend(highlight(&moved.into));
                for guide in &moved.guides {
                    let (start, end) = (pt(guide.x, guide.y), pt(guide.right(), guide.bottom()));
                    items.push(Primitive::Path {
                        segments: vec![Segment::Move(start), Segment::Line(end)],
                        fill: None,
                        stroke: Stroke::dashed(accent, unit),
                    });
                }
            }
            Drag::Connector { from, at, to } => {
                let target = to.filter(|to| to != from);
                items.extend(target.as_ref().and_then(highlight));
                let Some(start) = self.shown.get(from) else {
                    return;
                };
                // Leaves the shape in the direction of the pointer.
                let (rect, center) = (start.inflate(4. * unit, 4. * unit), start.center());
                let (dx, dy) = (at.x - center.x, at.y - center.y);
                let across =
                    (rect.w / 2. / dx.abs().max(0.01)).min(rect.h / 2. / dy.abs().max(0.01));
                let start = match self.current().is_sequence() {
                    true => pt(center.x, at.y.max(rect.bottom())),
                    false => center.offset(dx * across.min(1.), dy * across.min(1.)),
                };
                items.push(Primitive::Path {
                    segments: vec![Segment::Move(start), Segment::Line(*at)],
                    fill: None,
                    stroke: Stroke::dashed(accent, 2. * unit),
                });
                items.push(Primitive::Rect {
                    rect: Rect::centered(*at, 9. * unit, 9. * unit),
                    radius: 4.5 * unit,
                    fill: Some(accent),
                    stroke: None,
                });
            }
            _ => {}
        }
    }

    /// Minus signs next to open topics; closed ones show a count in the scene.
    fn overlay_handles(&self, items: &mut Vec<Primitive>) {
        for node in self.layout.iter() {
            let open = node.hidden == 0 && !self.current().topic(node.id).children.is_empty();
            if !open || !self.shows_handle(node.id) || self.animated_at.is_some() {
                continue;
            }
            let center = node.handle();
            items.push(Primitive::Rect {
                rect: Rect::centered(center, 15., 15.),
                radius: 7.5,
                fill: Some(self.theme().background),
                stroke: Stroke::solid(node.color, 1.4),
            });
            items.push(Primitive::Path {
                segments: vec![
                    Segment::Move(center.offset(-3.5, 0.)),
                    Segment::Line(center.offset(3.5, 0.)),
                ],
                fill: None,
                stroke: Stroke::solid(node.color, 1.6),
            });
        }
    }

    fn overlay_drag(&self, accent: Color, unit: f32, items: &mut Vec<Primitive>) {
        match &self.drag {
            Drag::Marquee { start, end, .. } => items.push(Primitive::Rect {
                rect: Rect::from_corners(*start, *end),
                radius: 3. * unit,
                fill: Some(accent.alpha(0.1)),
                stroke: Stroke::solid(accent, unit),
            }),
            Drag::Topics(carried) => {
                let Some(at) = carried.at else { return };
                self.overlay_topics(carried, accent, unit, items);
                let hint = self.drop_hint(carried, self.alt_key);
                let below = at.offset(4. * unit, 16. * unit);
                self.pointer_label(hint, below, accent, unit, items);
            }
            _ => self.overlay_shapes(accent, unit, items),
        }
    }

    /// The new place of dragged topics, paler because it is not final, and the
    /// topic that gets them.
    fn overlay_topics(
        &self,
        carried: &Carried,
        accent: Color,
        unit: f32,
        items: &mut Vec<Primitive>,
    ) {
        let parent = carried.target.parent();
        if let Some(rect) = parent.and_then(|id| self.shown.get(&id)) {
            items.push(Primitive::Rect {
                rect: rect.inflate(6. * unit, 6. * unit),
                radius: 10.,
                fill: Some(accent.alpha(0.2)),
                stroke: Stroke::solid(accent, 2.5 * unit),
            });
        }
        let sheet = self.current();
        let topics = carried.ids.iter().flat_map(|id| sheet.subtree(*id));
        let places: Vec<_> = topics.filter_map(|id| self.shown.get(&id)).collect();
        if carried.is_lifted() && !places.is_empty() {
            // The topics themselves are under the pointer. This is their gap.
            items.extend(carried.home().map(|node| Primitive::Rect {
                rect: node.rect,
                radius: 8.,
                fill: None,
                stroke: Stroke::solid(accent.alpha(0.35), 1.5 * unit),
            }));
            return;
        }
        let veil = self.theme().background.alpha(0.4);
        items.extend(places.iter().map(|rect| Primitive::Rect {
            rect: **rect,
            radius: 8.,
            fill: Some(veil),
            stroke: None,
        }));
    }

    /// A label under the pointer naming what is being dragged.
    pub(super) fn drag_ghost(
        &self,
        ids: &[cybermind_core::TopicId],
        at: Point,
        accent: Color,
        unit: f32,
        items: &mut Vec<Primitive>,
    ) {
        let title = match ids {
            [id] => short_title(self.current().content(*id).caption()),
            _ => format!("{} topics", ids.len()),
        };
        self.pointer_label(title, at, accent, unit, items);
    }

    /// A line of text next to the pointer.
    fn pointer_label(
        &self,
        title: String,
        at: Point,
        accent: Color,
        unit: f32,
        items: &mut Vec<Primitive>,
    ) {
        let size = 13. * unit;
        let width = font::width(&title, size, false);
        let rect = Rect::new(
            at.x + 12. * unit,
            at.y + 10. * unit,
            width + 18. * unit,
            26. * unit,
        );
        items.push(Primitive::Rect {
            rect,
            radius: 7. * unit,
            fill: Some(accent.alpha(0.92)),
            stroke: None,
        });
        items.push(Primitive::Text(MapText {
            at: pt(rect.x + 9. * unit, rect.y + 17.5 * unit),
            text: title,
            size,
            bold: false,
            italic: false,
            strike: false,
            color: accent.readable_text(),
            width,
        }));
    }
}

pub(super) fn scrolled(event: &ScrollEvent) -> gpui::Point<Pixels> {
    match event.delta {
        ScrollDelta::Pixels(delta) => delta,
        ScrollDelta::Lines(lines) => gpui::point(px(lines.x * 40.), px(lines.y * 40.)),
    }
}

/// The change of scale for scrolling with Cmd or Ctrl.
pub(super) fn zoom_factor(delta: gpui::Point<Pixels>) -> f32 {
    (f32::from(delta.y) * 0.005).clamp(-0.5, 0.5).exp()
}

fn has_formula(title: &str) -> bool {
    let pieces = math::pieces(title);
    pieces.iter().any(|p| matches!(p, math::Piece::Math(_)))
}

/// What is wrong with the formulas in a title, or how to start one.
fn formula_hint(title: &str) -> Option<String> {
    if has_formula(title) {
        math::problem(title)
    } else {
        Some(r"LaTeX, such as \frac{a}{b} or \sqrt{x}".to_owned())
    }
}

/// Drags continue over panels and outside the map, so listen on the window.
fn follow_pointer(editor: gpui::Entity<Editor>, window: &mut Window) {
    let on_move = editor.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase.bubble() && on_move.read(cx).drag.is_active() {
            on_move.update(cx, |editor, cx| editor.drag_moved(event, window, cx));
        }
    });
    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
        if phase.bubble() && editor.read(cx).drag.is_active() {
            editor.update(cx, |editor, cx| editor.drag_finished(window, cx));
        }
    });
}

pub(super) fn paint_items(
    items: &[Primitive],
    editor: &gpui::Entity<Editor>,
    camera: Camera,
    viewport: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let visible = camera.visible(viewport);
    for item in items {
        if !item.bounds().intersects(&visible) {
            continue;
        }
        match item {
            Primitive::Rect {
                rect,
                radius,
                fill,
                stroke,
            } => {
                let color = stroke.map_or(gpui::transparent_black(), |s| hsla(s.color));
                let width = stroke.map_or(0., |s| s.width * camera.zoom);
                let style = match stroke {
                    Some(stroke) if stroke.dashed => BorderStyle::Dashed,
                    _ => BorderStyle::Solid,
                };
                window.paint_quad(quad(
                    camera.rect_to_screen(*rect, viewport),
                    px(radius * camera.zoom),
                    fill.map_or(gpui::transparent_black(), hsla),
                    px(width),
                    color,
                    style,
                ));
            }
            Primitive::Path {
                segments,
                fill,
                stroke,
            } => {
                if let Some(color) = fill {
                    paint_path(
                        // Like SVG, so overlapping parts do not cancel out.
                        PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
                            fill_rule: FillRule::NonZero,
                        })),
                        segments,
                        *color,
                        camera,
                        viewport,
                        window,
                    );
                }
                if let Some(stroke) = stroke {
                    let zoom = camera.zoom;
                    let mut builder = PathBuilder::stroke(px((stroke.width * zoom).max(0.6)));
                    if stroke.dashed {
                        builder = builder.dash_array(&[px(6. * zoom), px(5. * zoom)]);
                    }
                    paint_path(builder, segments, stroke.color, camera, viewport, window);
                }
            }
            Primitive::Image { rect, picture } => {
                let bounds = camera.rect_to_screen(*rect, viewport);
                let corners = px(4. * camera.zoom).into();
                match editor.read(cx).images.get(&picture.data) {
                    Some(image) => {
                        window
                            .paint_image(bounds, bounds, corners, image, 0, false)
                            .ok();
                    }
                    // Still loading, or damaged.
                    None => window.paint_quad(fill(bounds, gpui::black().opacity(0.08))),
                }
            }
            Primitive::Text(run) => paint_text(run, camera, viewport, window, cx),
        }
    }
}

fn paint_path(
    mut builder: PathBuilder,
    segments: &[Segment],
    color: Color,
    camera: Camera,
    viewport: Bounds<Pixels>,
    window: &mut Window,
) {
    let at = |p: Point| camera.to_screen(p, viewport);
    for segment in segments {
        match *segment {
            Segment::Move(p) => builder.move_to(at(p)),
            Segment::Line(p) => builder.line_to(at(p)),
            Segment::Cubic(a, b, to) => builder.cubic_bezier_to(at(to), at(a), at(b)),
            Segment::Close => builder.close(),
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, hsla(color));
    }
}

fn paint_text(
    run: &MapText,
    camera: Camera,
    viewport: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if run.text.is_empty() {
        return;
    }
    let size = run.size * camera.zoom;
    let color = hsla(run.color);
    if size < READABLE {
        let bar = Rect::new(
            run.at.x,
            run.at.y - run.size * 0.5,
            run.width,
            run.size * 0.3,
        );
        let bar = camera.rect_to_screen(bar, viewport);
        window.paint_quad(fill(bar, color.opacity(0.4)));
        return;
    }
    let mut text_font = gpui::font(font::FAMILY);
    if run.bold {
        text_font.weight = FontWeight::SEMIBOLD;
    }
    if run.italic {
        text_font.style = FontStyle::Italic;
    }
    let style = TextRun {
        len: run.text.len(),
        font: text_font,
        color,
        background_color: None,
        underline: None,
        strikethrough: run.strike.then(|| StrikethroughStyle {
            thickness: px((size * 0.07).max(1.)),
            color: Some(color),
        }),
    };
    let text = window
        .text_system()
        .shape_line(run.text.clone().into(), px(size), &[style], None);
    let top = pt(run.at.x, run.at.y - font::baseline(run.size));
    let origin = camera.to_screen(top, viewport);
    let line_height = px(size * font::LINE_HEIGHT);
    text.paint(origin, line_height, TextAlign::Left, None, window, cx)
        .ok();
}
