//! Mouse interaction with the map: selecting, panning and rearranging topics.

use cybermind_core::layout::Link;
use cybermind_core::scene::{bezier, relationship_curve};
use cybermind_core::topic_box::Icon;
use cybermind_core::{Point, Rect, TopicId, TopicTree};
use gpui::{Context, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Window};

use super::diagram::Shapes;
use super::inspector::Tab;
use super::{Editor, Menu, Selection};

/// Pointer travel in pixels before a press becomes a drag.
const THRESHOLD: f32 = 5.;

#[derive(Clone, Debug, Default)]
pub enum Drag {
    #[default]
    None,
    Pan {
        last: gpui::Point<Pixels>,
    },
    /// Rubber band selection, in map coordinates.
    Marquee {
        start: Point,
        end: Point,
        keep: Vec<TopicId>,
    },
    Topics {
        ids: Vec<TopicId>,
        start: gpui::Point<Pixels>,
        /// Pointer in map coordinates, once the drag has really begun.
        at: Option<Point>,
        target: DropTarget,
    },
    /// Shapes of a diagram.
    Shapes(Box<Shapes>),
    /// A new connector from a shape to the pointer.
    Connector {
        from: TopicId,
        at: Point,
        /// Where it ends when it is dropped here.
        to: Option<TopicId>,
    },
    /// The size of a shape around its middle.
    Resize {
        id: TopicId,
        center: Point,
        size: Option<(f32, f32)>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DropTarget {
    /// Empty space: the topics become floating.
    #[default]
    Free,
    /// Last child of a topic.
    Into(TopicId),
    /// Child of `parent` at `index`; `line` marks the gap.
    Between {
        parent: TopicId,
        index: usize,
        line: Rect,
    },
    /// Dropping here would change nothing or is not possible.
    Nowhere,
}

/// Whether the pointer has moved enough for a drag.
fn is_far(start: gpui::Point<Pixels>, now: gpui::Point<Pixels>) -> bool {
    let travel = now - start;
    f32::from(travel.x).hypot(f32::from(travel.y)) > THRESHOLD
}

impl Drag {
    pub fn is_active(&self) -> bool {
        !matches!(self, Drag::None)
    }
}

impl Editor {
    pub(super) fn canvas_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        if self.title_edit.is_some() {
            self.finish_editing(window, cx);
        }
        window.focus(&self.focus_handle, cx);
        // GPUI would focus the map again after this, and take the keyboard
        // from a title field opened by a double click.
        window.prevent_default();
        self.camera_goal = None;
        cx.notify();
        let at = self.camera.to_map(event.position, self.viewport.get());
        match event.button {
            MouseButton::Left => self.left_down(event, at, window, cx),
            MouseButton::Middle => {
                self.drag = Drag::Pan {
                    last: event.position,
                }
            }
            MouseButton::Right if self.slide.is_none() => {
                if let Some(id) = self.layout.topic_at(at) {
                    if !self.is_selected(id) && !self.is_opened(id) {
                        self.select(Selection::Topics(vec![id]), cx);
                    }
                } else if let Some(line) = self.relationship_at(at) {
                    self.select(Selection::Relationship(line), cx);
                }
                self.menu = Some((event.position, Menu::Selection));
            }
            _ => {}
        }
    }

    fn left_down(
        &mut self,
        event: &MouseDownEvent,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.slide.is_some() {
            self.run(crate::commands::Command::Right, window, cx);
            return;
        }
        if let Some(id) = self.handle_at(at) {
            return self.toggle_collapsed(id, cx);
        }
        if self.connecting.is_none() && self.press_handle(at, event.click_count, cx) {
            return cx.notify();
        }
        if let Some((id, index)) = self.layout.callout_at(at) {
            self.select(Selection::Callout(id, index), cx);
            if event.click_count == 2 {
                self.edit_caption(window, cx);
            }
            return;
        }
        let extend = event.modifiers.shift || event.modifiers.secondary(cx);
        if let Some(id) = self.layout.topic_at(at) {
            return self.press_topic(id, at, extend, event, window, cx);
        }
        if let (Some((kind, from)), Some(to)) = (self.connecting, self.lifeline_at(at)) {
            return self.connect_to(kind, from, to, window, cx);
        }
        if let Some(index) = self.relationship_at(at) {
            self.select(Selection::Relationship(index), cx);
            if event.click_count == 2 {
                self.edit_caption(window, cx);
            }
            return;
        }
        if let Some((id, index)) = self.boundary_at(at) {
            return self.select(Selection::Boundary(id, index), cx);
        }
        self.connecting = None;
        if event.click_count == 2 && self.in_diagram() {
            return self.add_shape_at(at, None, window, cx);
        }
        if event.click_count == 2 {
            let insert = |sheet: &mut cybermind_core::Sheet| {
                Some(sheet.insert_floating((at.x, at.y), TopicTree::new("")))
            };
            return self.add_and_edit(insert, window, cx);
        }
        if extend {
            self.drag = Drag::Marquee {
                start: at,
                end: at,
                keep: self.topics().to_vec(),
            };
        } else {
            self.select(Selection::None, cx);
            self.drag = Drag::Pan {
                last: event.position,
            };
        }
    }

    fn press_topic(
        &mut self,
        id: TopicId,
        at: Point,
        extend: bool,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((kind, from)) = self.connecting {
            return self.connect_to(kind, from, id, window, cx);
        }
        if extend {
            return self.toggle_selected(id, cx);
        }
        // The first click selects the shape, the next one a row of it.
        let row = self.row_at(id, at).filter(|_| self.is_opened(id));
        if let Some(index) = row {
            self.select(Selection::Row(id, index), cx);
            if event.click_count == 2 {
                return self.edit_caption(window, cx);
            }
        } else if event.click_count == 2 {
            return self.start_editing(id, None, window, cx);
        }
        let icon = self.layout.boxes[&id].icon_at(self.layout.nodes[&id].rect, at);
        match icon.cloned() {
            Some(Icon::Task(done)) => {
                return self.edit(cx, |sheet| {
                    sheet.edit(id, |content| content.markers.task = Some(!done))
                });
            }
            Some(Icon::Link | Icon::Jump | Icon::File) => return self.follow(id, cx),
            Some(Icon::Note) => {
                self.show_inspector = true;
                self.tab = Tab::Notes;
            }
            _ => {}
        }
        if !self.is_selected(id) && row.is_none() {
            self.select(Selection::Topics(vec![id]), cx);
            self.scroll_outline_to(id);
        }
        self.drag = if id == self.current().root || Some(id) == self.focus {
            Drag::Pan {
                last: event.position,
            }
        } else if self.in_diagram() {
            Drag::Shapes(Box::new(Shapes {
                ids: match row {
                    Some(_) => vec![id],
                    None => self.current().topmost(self.topics()),
                },
                start: event.position,
                from: at,
                base: self.layout.clone(),
                moved: None,
            }))
        } else {
            Drag::Topics {
                ids: self.current().topmost(self.topics()),
                start: event.position,
                at: None,
                target: DropTarget::Nowhere,
            }
        };
    }

    pub(super) fn canvas_hover(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.drag.is_active() {
            return;
        }
        let at = self.camera.to_map(event.position, self.viewport.get());
        let hovered = self.layout.topic_at(at).or_else(|| self.handle_at(at));
        let line = self.lifeline_at(at).map(|id| (id, at));
        if line != self.lifeline {
            self.lifeline = line;
            cx.notify();
        }
        // On the way to the dots around it.
        let hovered = hovered.or_else(|| self.hovered.filter(|id| self.is_around(*id, at)));
        if hovered != self.hovered {
            self.hovered = hovered;
            cx.notify();
        }
    }

    /// Follows the pointer anywhere in the window while a drag is active.
    pub(super) fn drag_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_active() && event.pressed_button.is_none() {
            // The button was released outside the window.
            return self.drag_finished(window, cx);
        }
        let position = event.position;
        let at = self.camera.to_map(position, self.viewport.get());
        match &mut self.drag {
            Drag::None => return,
            Drag::Pan { last } => {
                let delta = position - *last;
                *last = position;
                self.pan(delta, cx);
            }
            Drag::Marquee { start, end, keep } => {
                *end = at;
                let area = Rect::from_corners(*start, at);
                let mut ids = keep.clone();
                let sheet = &self.history.document().sheets[self.sheet];
                let inside = self.layout.iter().filter(|n| {
                    // Groups are often larger than what is meant.
                    let is_group = sheet.is_diagram() && sheet.is_group(n.id);
                    n.rect.intersects(&area) && !(is_group && n.rect.union(&area) != area)
                });
                ids.extend(inside.map(|n| n.id).filter(|id| !keep.contains(id)));
                self.select(Selection::Topics(ids), cx);
            }
            Drag::Shapes(shapes) => {
                if shapes.moved.is_some() || is_far(shapes.start, position) {
                    let shapes = (**shapes).clone();
                    self.shapes_dragged(shapes, at, cx);
                }
                return;
            }
            Drag::Connector { from, .. } => {
                let from = *from;
                let to = self.shape_near(at);
                self.drag = Drag::Connector { from, at, to };
            }
            Drag::Resize { id, center, .. } => {
                let (id, center) = (*id, *center);
                return self.resized(id, center, at, cx);
            }
            Drag::Topics {
                ids,
                start,
                at: moved,
                ..
            } => {
                if moved.is_none() && !is_far(*start, position) {
                    return;
                }
                let ids = ids.clone();
                let found = self.drop_target(&ids, at);
                if let Drag::Topics {
                    at: moved, target, ..
                } = &mut self.drag
                {
                    *moved = Some(at);
                    *target = found;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn drag_finished(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let drag = std::mem::take(&mut self.drag);
        cx.notify();
        match &drag {
            Drag::Shapes(shapes) => return self.shapes_dropped(shapes, cx),
            Drag::Connector { from, at, to } => {
                return self.connector_dropped(*from, *to, *at, window, cx);
            }
            Drag::Resize {
                id,
                size: Some(size),
                ..
            } => {
                return self.edit(cx, |sheet| {
                    sheet.edit(*id, |content| content.style.size = Some(*size));
                });
            }
            _ => {}
        }
        let Drag::Topics {
            ids,
            at: Some(at),
            target,
            ..
        } = drag
        else {
            return;
        };
        self.edit(cx, |sheet| match target {
            DropTarget::Nowhere => {}
            DropTarget::Into(parent) => {
                for id in &ids {
                    sheet.move_to(*id, parent, usize::MAX);
                }
            }
            DropTarget::Between { parent, index, .. } => {
                // Each topic goes right after the one before it.
                let mut index = index;
                for id in &ids {
                    if sheet.move_to(*id, parent, index) {
                        index = sheet.index_in_parent(*id).unwrap_or(index) + 1;
                    }
                }
            }
            DropTarget::Free => {
                for (n, id) in ids.iter().enumerate() {
                    sheet.move_floating(*id, (at.x, at.y + n as f32 * 60.));
                }
            }
        });
    }

    fn drop_target(&self, dragged: &[TopicId], at: Point) -> DropTarget {
        let sheet = self.current();
        let hit = self
            .layout
            .iter()
            .filter(|node| node.rect.inflate(10., 6.).contains(at))
            .min_by(|a, b| {
                let distance = |n: &cybermind_core::Node| n.rect.center().distance(at);
                distance(a).total_cmp(&distance(b))
            });
        let Some(node) = hit else {
            return DropTarget::Free;
        };
        let inside = |id: &TopicId| *id == node.id || sheet.is_ancestor(*id, node.id);
        if dragged.iter().any(inside) {
            return DropTarget::Nowhere;
        }
        let (Some(parent), Some(index)) = (node.parent, sheet.index_in_parent(node.id)) else {
            return DropTarget::Into(node.id);
        };
        // Near the edge facing the next or previous sibling means "between".
        let rect = node.rect;
        let stacked = match node.link {
            Link::Side(dir) => dir.is_horizontal(),
            Link::Axis | Link::Bone => false,
            _ => true,
        };
        let across = if stacked {
            (at.y - rect.y) / rect.h
        } else {
            (at.x - rect.x) / rect.w
        };
        let (index, after) = match across {
            a if a < 0.28 => (index, false),
            a if a > 0.72 => (index + 1, true),
            _ => return DropTarget::Into(node.id),
        };
        let line = match (stacked, after) {
            (true, false) => Rect::new(rect.x, rect.y - 6., rect.w, 3.),
            (true, true) => Rect::new(rect.x, rect.bottom() + 3., rect.w, 3.),
            (false, false) => Rect::new(rect.x - 7., rect.y, 3., rect.h),
            (false, true) => Rect::new(rect.right() + 4., rect.y, 3., rect.h),
        };
        DropTarget::Between {
            parent,
            index,
            line,
        }
    }

    // ---- hit testing ---------------------------------------------------

    /// The topic whose expand/collapse handle is at a point.
    fn handle_at(&self, at: Point) -> Option<TopicId> {
        let sheet = self.current();
        let node = self.layout.iter().find(|node| {
            let usable = node.hidden > 0 || self.shows_handle(node.id);
            usable && !sheet.topic(node.id).children.is_empty() && node.handle().distance(at) < 11.
        });
        node.map(|node| node.id)
    }

    /// Whether a point is near the dots of a shape.
    fn is_around(&self, id: TopicId, at: Point) -> bool {
        let node = self.layout.nodes.get(&id).filter(|_| self.in_diagram());
        let reach = 24. / self.camera.zoom;
        node.is_some_and(|node| node.rect.inflate(reach, reach).contains(at))
    }

    /// Open topics show their handle only under the pointer or when selected.
    pub(super) fn shows_handle(&self, id: TopicId) -> bool {
        if self.in_diagram() {
            return false;
        }
        self.hovered == Some(id) || self.primary() == Some(id)
    }

    fn relationship_at(&self, at: Point) -> Option<usize> {
        let reach = 7. / self.camera.zoom.min(1.);
        if self.in_diagram() {
            return self.layout.connector_at(self.current(), at, reach);
        }
        self.current().relationships.iter().position(|r| {
            let rect = |id| self.layout.nodes.get(&id).map(|node| node.rect);
            let (Some(from), Some(to)) = (rect(r.from), rect(r.to)) else {
                return false;
            };
            let curve = relationship_curve(from, to);
            (0..=40).any(|i| bezier(&curve, i as f32 / 40.).distance(at) < reach.max(9.))
        })
    }

    /// Boundaries react on their frame and title, not on their whole area.
    fn boundary_at(&self, at: Point) -> Option<(TopicId, usize)> {
        let sheet = self.current();
        for node in self.layout.iter() {
            let topic = sheet.topic(node.id);
            for (index, boundary) in topic.boundaries.iter().enumerate() {
                let frame = self
                    .layout
                    .boundary(sheet, topic, boundary.first, boundary.last);
                let Some(frame) = frame else { continue };
                let on_title = at.y < frame.y + 20.;
                let on_frame = !frame.inflate(-8., -8.).contains(at);
                if frame.inflate(4., 4.).contains(at) && (on_title || on_frame) {
                    return Some((node.id, index));
                }
            }
        }
        None
    }
}
