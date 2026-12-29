//! Panning, zooming and the animation loop.

use cybermind_core::geometry::pt;
use cybermind_core::{Layout, Point, Rect, Scene, TopicId};
use gpui::{Bounds, Context, Pixels, Window, px};
use std::rc::Rc;
use web_time::Instant;

use super::Editor;
use crate::commands::Command;

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 6.;
/// How fast things glide to their place; larger is quicker.
const SPEED: f32 = 14.;

/// The part of the map on screen: the map point in the middle, and the scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: Point,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            center: Point::default(),
            zoom: 1.,
        }
    }
}

impl Camera {
    pub fn to_screen(self, p: Point, viewport: Bounds<Pixels>) -> gpui::Point<Pixels> {
        let middle = viewport.center();
        gpui::point(
            middle.x + px((p.x - self.center.x) * self.zoom),
            middle.y + px((p.y - self.center.y) * self.zoom),
        )
    }

    pub fn to_map(self, p: gpui::Point<Pixels>, viewport: Bounds<Pixels>) -> Point {
        let middle = viewport.center();
        pt(
            f32::from(p.x - middle.x) / self.zoom + self.center.x,
            f32::from(p.y - middle.y) / self.zoom + self.center.y,
        )
    }

    pub fn rect_to_screen(self, rect: Rect, viewport: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds::new(
            self.to_screen(pt(rect.x, rect.y), viewport),
            gpui::size(px(rect.w * self.zoom), px(rect.h * self.zoom)),
        )
    }

    /// The map area visible in the viewport.
    pub fn visible(self, viewport: Bounds<Pixels>) -> Rect {
        Rect::centered(
            self.center,
            f32::from(viewport.size.width) / self.zoom,
            f32::from(viewport.size.height) / self.zoom,
        )
    }

    /// Shows `area` completely, but never larger than `max_zoom`.
    fn fitting(area: Rect, viewport: Bounds<Pixels>, max_zoom: f32) -> Camera {
        let margin = 48.;
        let width = (f32::from(viewport.size.width) - margin * 2.).max(50.);
        let height = (f32::from(viewport.size.height) - margin * 2.).max(50.);
        let zoom = (width / area.w.max(1.)).min(height / area.h.max(1.));
        Camera {
            center: area.center(),
            zoom: zoom.clamp(MIN_ZOOM, max_zoom),
        }
    }

    fn is_close(self, other: Camera) -> bool {
        self.center.distance(other.center) * self.zoom < 0.3
            && (self.zoom / other.zoom - 1.).abs() < 0.001
    }
}

impl Editor {
    pub(super) fn has_viewport(&self) -> bool {
        self.viewport.get().size.width > px(1.)
    }

    pub(super) fn fit(&mut self, cx: &mut Context<Self>) {
        let max_zoom = if self.slide.is_some() { 2. } else { 1.2 };
        let area = self.layout.bounds();
        self.camera_goal = Some(Camera::fitting(area, self.viewport.get(), max_zoom));
        self.fitted = true;
        self.animated_at.get_or_insert_with(Instant::now);
        cx.notify();
    }

    /// Panels, presentations and window resizing change the space for the map.
    pub(super) fn viewport_changed(&mut self, cx: &mut Context<Self>) {
        if self.fitted && !self.fit_pending {
            self.fit(cx);
        }
        cx.notify();
    }

    pub(super) fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        let from = self.camera_goal.unwrap_or(self.camera);
        let zoom = (from.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.camera_goal = Some(Camera { zoom, ..from });
        self.fitted = false;
        self.animated_at.get_or_insert_with(Instant::now);
        cx.notify();
    }

    /// Zooms while the map point under the pointer stays where it is.
    pub(super) fn zoom_at(&mut self, at: gpui::Point<Pixels>, factor: f32, cx: &mut Context<Self>) {
        self.camera_goal = None;
        self.fitted = false;
        let viewport = self.viewport.get();
        let anchor = self.camera.to_map(at, viewport);
        self.camera.zoom = (self.camera.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let moved = self.camera.to_map(at, viewport);
        self.camera.center = self
            .camera
            .center
            .offset(anchor.x - moved.x, anchor.y - moved.y);
        cx.notify();
    }

    pub(super) fn pan(&mut self, delta: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        self.camera_goal = None;
        self.fitted = false;
        let zoom = self.camera.zoom;
        let (dx, dy) = (f32::from(delta.x) / zoom, f32::from(delta.y) / zoom);
        self.camera.center = self.camera.center.offset(-dx, -dy);
        cx.notify();
    }

    pub(super) fn center_on(&mut self, id: TopicId, cx: &mut Context<Self>) {
        if let Some(node) = self.layout.nodes.get(&id) {
            let zoom = self.camera.zoom.max(0.6);
            let center = node.rect.center();
            self.camera_goal = Some(Camera { center, zoom });
            self.fitted = false;
            self.animated_at.get_or_insert_with(Instant::now);
            cx.notify();
        }
    }

    /// Pans just enough to show a topic that is off screen.
    pub(super) fn bring_into_view(&mut self, id: TopicId) {
        let Some(node) = self.layout.nodes.get(&id) else {
            return;
        };
        if !self.has_viewport() || self.fit_pending {
            return;
        }
        let from = self.camera_goal.unwrap_or(self.camera);
        let margin = 40. / from.zoom;
        let area = from.visible(self.viewport.get()).inflate(-margin, -margin);
        let rect = node.rect;
        let shift = |low: f32, high: f32, min: f32, max: f32| {
            if low < min || high - low > max - min {
                low - min
            } else {
                (high - max).max(0.)
            }
        };
        let dx = shift(rect.x, rect.right(), area.x, area.right());
        let dy = shift(rect.y, rect.bottom(), area.y, area.bottom());
        if dx != 0. || dy != 0. {
            let center = from.center.offset(dx, dy);
            self.camera_goal = Some(Camera { center, ..from });
            self.fitted = false;
            self.animated_at.get_or_insert_with(Instant::now);
        }
    }

    /// Advances animations by one frame. Called from `render`.
    pub(super) fn animate(&mut self, window: &Window) {
        if self.fit_pending && self.has_viewport() {
            self.fit_pending = false;
            self.camera = Camera::fitting(self.layout.bounds(), self.viewport.get(), 1.2);
        }
        let Some(last) = self.animated_at else { return };
        let now = Instant::now();
        let elapsed = (now - last).as_secs_f32().clamp(0.004, 0.05);
        let step = 1. - (-SPEED * elapsed).exp();
        let mut moving = false;
        for node in self.layout.iter() {
            let Some(shown) = self.shown.get_mut(&node.id) else {
                continue;
            };
            if *shown == node.rect {
                continue;
            }
            let next = shown.lerp(&node.rect, step);
            let close = (next.x - node.rect.x).abs() < 0.3
                && (next.y - node.rect.y).abs() < 0.3
                && (next.w - node.rect.w).abs() < 0.3
                && (next.h - node.rect.h).abs() < 0.3;
            *shown = if close { node.rect } else { next };
            self.scene = None;
            moving |= !close;
        }
        if let Some(goal) = self.camera_goal {
            let ratio = goal.zoom / self.camera.zoom;
            let next = Camera {
                center: self.camera.center.lerp(goal.center, step),
                zoom: self.camera.zoom * ratio.powf(step),
            };
            if next.is_close(goal) {
                self.camera = goal;
                self.camera_goal = None;
            } else {
                self.camera = next;
                moving = true;
            }
        }
        self.animated_at = moving.then_some(now);
        if moving {
            window.request_animation_frame();
        }
    }

    /// The layout as drawn now, with animated positions.
    pub(super) fn shown_layout(&self) -> Rc<Layout> {
        if self.animated_at.is_none() {
            return self.layout.clone();
        }
        let mut layout = Layout::clone(&self.layout);
        for node in layout.nodes.values_mut() {
            if let Some(rect) = self.shown.get(&node.id) {
                node.rect = *rect;
            }
        }
        Rc::new(layout)
    }

    pub(super) fn scene(&mut self) -> Rc<Scene> {
        if let Some(scene) = &self.scene {
            return scene.clone();
        }
        let layout = self.shown_layout();
        let sheet = self.preview.as_ref().unwrap_or(self.current());
        let scene = Rc::new(Scene::build(sheet, self.theme(), &layout));
        self.scene = Some(scene.clone());
        scene
    }

    // ---- presenting ----------------------------------------------------

    /// The whole map first, then every topic that has something to show.
    fn slides(&self) -> Vec<Option<TopicId>> {
        let sheet = self.current();
        if sheet.is_diagram() {
            return vec![None];
        }
        let has_children = |id: &TopicId| !sheet.topic(*id).children.is_empty();
        let topics = sheet.all().into_iter().filter(|id| *id != sheet.root);
        std::iter::once(None)
            .chain(topics.filter(has_children).map(Some))
            .collect()
    }

    pub(super) fn present(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        self.title_edit = None;
        self.show_slide(0, cx);
    }

    fn show_slide(&mut self, index: usize, cx: &mut Context<Self>) {
        let slides = self.slides();
        let index = index.min(slides.len() - 1);
        self.slide = Some(index);
        self.focus_on(slides[index], cx);
    }

    pub(super) fn slide_position(&self) -> Option<(usize, usize)> {
        Some((self.slide? + 1, self.slides().len()))
    }

    /// Navigation keys turn pages while presenting. Returns whether the
    /// command was used up.
    pub(super) fn run_while_presenting(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let index = self.slide.unwrap_or(0);
        match command {
            Command::Right | Command::Down | Command::EditTitle | Command::AddSibling => {
                self.show_slide(index + 1, cx)
            }
            Command::Left | Command::Up | Command::Delete => {
                self.show_slide(index.saturating_sub(1), cx)
            }
            Command::GoToRoot => self.show_slide(0, cx),
            Command::Cancel | Command::Present => {
                self.slide = None;
                self.focus_on(None, cx);
                window.focus(&self.focus_handle, cx);
            }
            Command::ZoomIn | Command::ZoomOut | Command::ZoomReset | Command::Fit => return false,
            // Everything else would edit the map unseen.
            _ => {}
        }
        true
    }
}
