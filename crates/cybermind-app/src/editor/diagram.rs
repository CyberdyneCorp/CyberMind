//! Editing diagrams: adding and joining shapes, and what dragging does.

use std::rc::Rc;

use cybermind_core::diagram::{Align, Kind, Slot};
use cybermind_core::layout::Dir;
use cybermind_core::mermaid;
use cybermind_core::{Layout, Point, Rect, Shape, Sheet, TopicId, TopicTree};
use gpui::{ClipboardItem, Context, Window};

use super::drag::Drag;
use super::{Editor, Selection};
use crate::commands::Command;

/// Between a shape and its next one, when it was placed by hand.
const GAP: f32 = 56.;
/// How far outside of a shape the dots for new connectors are, in pixels.
const DOT_DISTANCE: f32 = 13.;
pub(super) const DOT_REACH: f32 = 10.;
/// Shapes snap to the middle of others within this many pixels.
const SNAP: f32 = 6.;
const SMALLEST: f32 = 24.;

const SIDES: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

/// Shapes that follow the pointer. The document changes when they are dropped.
#[derive(Clone, Debug)]
pub struct Shapes {
    pub ids: Vec<TopicId>,
    pub start: gpui::Point<gpui::Pixels>,
    /// Pointer in map coordinates at the start, and the layout then.
    pub from: Point,
    pub base: Rc<Layout>,
    /// Set once the drag has really begun.
    pub moved: Option<Moved>,
}

#[derive(Clone, Debug)]
pub struct Moved {
    pub by: (f32, f32),
    /// The group they are over, or the root.
    pub into: TopicId,
    /// Lines through the middles that the shapes have snapped to.
    pub guides: Vec<Rect>,
    /// Where they go in the order of a sequence.
    pub slot: Option<Slot>,
}

/// A shape at a place set by hand.
pub(super) fn put(sheet: &mut Sheet, parent: TopicId, at: Point, tree: TopicTree) -> TopicId {
    let id = sheet.append(parent, tree);
    // In sequences everything has its place from the order.
    let has_place = !sheet.is_sequence();
    if let Some(topic) = sheet.topic_mut(id).filter(|_| has_place) {
        topic.position = Some((at.x, at.y));
    }
    id
}

impl Shapes {
    /// The sheet as it is when the shapes are dropped now.
    fn dropped(&self, sheet: &Sheet) -> Option<Sheet> {
        let moved = self.moved.as_ref()?;
        let mut sheet = sheet.clone();
        if let Some(slot) = moved.slot {
            sheet.move_into(&self.ids, slot);
            return Some(sheet);
        }
        let mut emptied: Vec<TopicId> = Vec::new();
        if let Some(target) = sheet.topic_mut(moved.into) {
            // A group is where its members are.
            target.position = None;
        }
        for id in &self.ids {
            let parent = sheet.topic(*id).parent;
            if parent != Some(moved.into) && sheet.move_to(*id, moved.into, usize::MAX) {
                emptied.extend(parent.filter(|parent| *parent != sheet.root));
            }
        }
        sheet.shift(&self.ids, moved.by, &self.base);
        // A group that has lost everything stays where it was.
        for group in emptied {
            let center = self.base.nodes.get(&group).map(|node| node.rect.center());
            let is_empty = sheet.topic(group).children.is_empty();
            if let Some(topic) = sheet.topic_mut(group).filter(|_| is_empty) {
                topic.position = center.map(|center| (center.x, center.y));
            }
        }
        Some(sheet)
    }
}

impl Editor {
    pub(super) fn in_diagram(&self) -> bool {
        self.current().is_diagram()
    }

    /// Where navigation starts: the central topic, or the first shape.
    pub(super) fn home(&self) -> Option<TopicId> {
        let sheet = self.current();
        if !sheet.is_diagram() {
            return Some(self.focus.unwrap_or(sheet.root));
        }
        let shapes = sheet.shapes();
        let first = shapes.iter().find(|id| !sheet.is_group(**id));
        first.or(shapes.first()).copied()
    }

    /// The shape whose connector led to this one first.
    pub(super) fn previous_shape(&self, id: TopicId) -> Option<TopicId> {
        if self.current().is_sequence() {
            return self.step_before(id);
        }
        let mut lines = self.current().relationships.iter();
        let line = lines.find(|line| line.to == id && line.from != id)?;
        Some(line.from)
    }

    // ---- adding --------------------------------------------------------

    pub(super) fn add_shape(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sheet = self.current();
        let kind = sheet.diagram.unwrap_or_default().kind;
        let primary = self.primary();
        if command == Command::AddChild
            && let Some(group) = primary.filter(|id| sheet.is_group(*id))
            // One state leads to the next, also when it contains others.
            && !kind.nests(kind.shape())
        {
            let insert = move |s: &mut Sheet| Some(s.append(group, TopicTree::new("")));
            return self.add_and_edit(insert, window, cx);
        }
        let from = match command {
            Command::AddChild => primary,
            Command::AddSibling => primary.and_then(|id| self.previous_shape(id)),
            _ => None,
        };
        match from {
            Some(from) => self.add_next(from, window, cx),
            None => {
                let parent = primary.and_then(|id| sheet.topic(id).parent);
                let parent = parent.unwrap_or(sheet.root);
                let insert = move |s: &mut Sheet| Some(s.append(parent, TopicTree::new("")));
                self.add_and_edit(insert, window, cx);
            }
        }
    }

    /// Adds a shape that a connector leads to.
    fn add_next(&mut self, from: TopicId, window: &mut Window, cx: &mut Context<Self>) {
        let sheet = self.current();
        let parent = sheet.topic(from).parent.unwrap_or(sheet.root);
        // Next to a shape that was placed by hand, not wherever there is room.
        let by_hand = sheet.topic(from).position.is_some();
        let place = by_hand.then(|| self.free_place(from));
        let insert = move |sheet: &mut Sheet| {
            let tree = TopicTree::new("");
            let id = match place {
                Some(at) => put(sheet, parent, at, tree),
                None => sheet.append(parent, tree),
            };
            sheet.connect(from, id);
            Some(id)
        };
        self.add_and_edit(insert, window, cx);
    }

    /// The closest free place after a shape in the direction of the diagram.
    fn free_place(&self, from: TopicId) -> Point {
        let rect = self.layout.nodes[&from].rect;
        let flow = self.current().diagram.unwrap_or_default().direction.dir();
        let size = (150., 46.);
        let (along, across) = if flow.is_horizontal() {
            ((rect.w + size.0) / 2. + GAP, size.1 + GAP / 2.)
        } else {
            ((rect.h + size.1) / 2. + GAP, size.0 + GAP / 2.)
        };
        let center = rect.center();
        let place = |aside: f32| match flow {
            Dir::Down => center.offset(aside, along),
            Dir::Up => center.offset(aside, -along),
            Dir::Right => center.offset(along, aside),
            Dir::Left => center.offset(-along, aside),
        };
        let is_free = |at: &Point| {
            let room = Rect::centered(*at, size.0 + 12., size.1 + 12.);
            let sheet = self.current();
            let mut nodes = self.layout.iter();
            nodes.all(|node| sheet.is_group(node.id) || !node.rect.intersects(&room))
        };
        // Straight on, then further and further to both sides.
        let steps = (0..40).map(|n| {
            let step = (n + 1) / 2;
            if n % 2 == 1 { step } else { -step }
        });
        let mut places = steps.map(|step| place(step as f32 * across));
        places.find(is_free).unwrap_or(place(0.))
    }

    /// Joins two shapes and makes the label ready for typing in concept maps.
    pub(super) fn join(
        &mut self,
        from: TopicId,
        to: TopicId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connecting = None;
        if self.current().is_sequence() {
            return self.send(from, to, self.current().last_slot(), window, cx);
        }
        if let Some(index) = self.edit(cx, |sheet| sheet.connect(from, to)) {
            self.select(Selection::Relationship(index), cx);
            let kind = self.current().diagram.map(|diagram| diagram.kind);
            if kind == Some(Kind::ConceptMap) {
                self.edit_caption(window, cx);
            }
        } else {
            self.show_message("Groups of classes have no relations", cx);
        }
    }

    pub(super) fn add_shape_at(
        &mut self,
        at: Point,
        from: Option<TopicId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current().is_sequence() {
            return self.add_to_sequence_at(at, from, window, cx);
        }
        let parent = self.layout.group_at(at).unwrap_or(self.current().root);
        let insert = move |sheet: &mut Sheet| {
            let id = put(sheet, parent, at, TopicTree::new(""));
            if let Some(from) = from {
                sheet.connect(from, id);
            }
            Some(id)
        };
        self.add_and_edit(insert, window, cx);
    }

    // ---- groups --------------------------------------------------------

    pub(super) fn group_shapes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.topics().to_vec();
        if ids.is_empty() {
            return self.show_message("Select the shapes to group", cx);
        }
        let group = self.edit(cx, |sheet| {
            let group = sheet.group(&ids, Shape::Frame)?;
            sheet.edit(group, |content| content.title = "Group".to_owned());
            Some(group)
        });
        self.name_group(group, window, cx);
    }

    /// A lane with the selected shapes, or an empty one after the last.
    pub(super) fn add_lane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.topics().to_vec();
        let sheet = self.current();
        let has_lane = ids.iter().any(|id| {
            let around = sheet.ancestors(*id);
            sheet.is_lane(*id) || around.iter().any(|id| sheet.is_lane(*id))
        });
        let lane = self.edit(cx, |sheet| {
            let lane = if ids.is_empty() || has_lane {
                let mut tree = TopicTree::new("");
                tree.content.style.shape = Some(Shape::Lane);
                sheet.append(sheet.root, tree)
            } else {
                sheet.group(&ids, Shape::Lane)?
            };
            sheet.edit(lane, |content| content.title = "Lane".to_owned());
            Some(lane)
        });
        self.name_group(lane, window, cx);
    }

    fn name_group(&mut self, group: Option<TopicId>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(group) = group {
            self.select_topic(group, cx);
            self.start_editing(group, None, window, cx);
        }
    }

    pub(super) fn ungroup(&mut self, cx: &mut Context<Self>) {
        let sheet = self.current();
        let groups = self.topics().iter().copied();
        let groups: Vec<TopicId> = groups.filter(|id| sheet.is_group(*id)).collect();
        if groups.is_empty() {
            return self.show_message("Select a group to take apart", cx);
        }
        let members = groups
            .iter()
            .flat_map(|id| sheet.topic(*id).children.clone());
        let mut members: Vec<TopicId> = members.filter(|id| !groups.contains(id)).collect();
        self.edit(cx, |sheet| {
            for id in groups {
                sheet.remove_single(id);
            }
        });
        // The lines between branches are gone.
        members.retain(|id| self.current().get(*id).is_some());
        self.select(Selection::Topics(members), cx);
    }

    // ---- commands ------------------------------------------------------

    pub(super) fn tidy_up(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, Sheet::tidy);
        self.fit(cx);
    }

    pub(super) fn align(&mut self, how: Align, cx: &mut Context<Self>) {
        let ids = self.current().topmost(self.topics());
        let needed = match how {
            Align::Across | Align::Down => 3,
            _ => 2,
        };
        if ids.len() < needed {
            return self.show_message(format!("Select at least {needed} shapes"), cx);
        }
        let layout = self.layout.clone();
        self.edit(cx, |sheet| sheet.align(&ids, how, &layout));
    }

    /// The selected shapes as Mermaid text, or all of them.
    pub(super) fn copy_mermaid(&mut self, cx: &mut Context<Self>) {
        let sheet = self.current();
        let text = match self.topics() {
            [] => mermaid::text(sheet),
            ids => mermaid::text_of(sheet, ids),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_message("Copied as Mermaid, without notes, pictures and places", cx);
    }

    /// Adds a sheet made from this one, after it.
    pub(super) fn turn_into(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.stop_answer(cx);
        let index = self.sheet;
        let branch = self.primary().unwrap_or(self.current().root);
        let (new, changed) = self.edit_document(cx, |document| match kind {
            Kind::Flowchart => document.turn_into_flowchart(index, branch),
            _ => {
                let sheet = document.sheets[index].concept_map();
                document.sheets.insert(index + 1, sheet);
                index + 1
            }
        });
        if changed {
            self.show_sheet(new, cx);
        }
    }

    // ---- pointer -------------------------------------------------------

    /// Middles of the dots around a shape from which connectors are drawn.
    pub(super) fn dots(&self, id: TopicId) -> Vec<Point> {
        let Some(node) = self.layout.nodes.get(&id) else {
            return Vec::new();
        };
        let (rect, center) = (node.rect, node.rect.center());
        let by = DOT_DISTANCE / self.camera.zoom;
        if self.current().is_sequence() {
            // Lifelines are for this.
            return Vec::new();
        }
        let dot = |side: &Dir| match side {
            Dir::Up => center.offset(0., -rect.h / 2. - by),
            Dir::Down => center.offset(0., rect.h / 2. + by),
            Dir::Left => center.offset(-rect.w / 2. - by, 0.),
            Dir::Right => center.offset(rect.w / 2. + by, 0.),
        };
        SIDES.iter().map(dot).collect()
    }

    /// Shapes that show their dots now.
    pub(super) fn dotted(&self) -> Vec<TopicId> {
        if !self.in_diagram() || self.drag.is_active() || self.animated_at.is_some() {
            return Vec::new();
        }
        let selected = match self.topics() {
            [id] => Some(*id),
            _ => None,
        };
        let mut ids: Vec<TopicId> = self.hovered.into_iter().chain(selected).collect();
        ids.dedup();
        ids
    }

    pub(super) fn dot_at(&self, at: Point) -> Option<TopicId> {
        let reach = DOT_REACH / self.camera.zoom;
        let near = |id: &TopicId| self.dots(*id).iter().any(|dot| dot.distance(at) < reach);
        self.dotted().into_iter().find(near)
    }

    /// The corner that changes the size of the selected shape.
    pub(super) fn corner(&self) -> Option<(TopicId, Point)> {
        let [id] = *self.topics() else { return None };
        if !self.in_diagram() || self.current().is_group(id) || self.current().is_sequence() {
            return None;
        }
        let rect = self.layout.nodes.get(&id)?.rect;
        let by = 4. / self.camera.zoom;
        let corner = Point {
            x: rect.right() + by,
            y: rect.bottom() + by,
        };
        Some((id, corner))
    }

    /// Starts a drag from a dot or corner, if there is one at a point.
    pub(super) fn press_handle(
        &mut self,
        at: Point,
        clicks: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let reach = DOT_REACH / self.camera.zoom;
        if let Some((id, corner)) = self.corner()
            && corner.distance(at) < reach
        {
            if clicks == 2 {
                self.edit(cx, |sheet| sheet.edit(id, |c| c.style.size = None));
            } else {
                self.drag = Drag::Resize {
                    id,
                    center: self.layout.nodes[&id].rect.center(),
                    size: None,
                };
            }
            return true;
        }
        let line = self.lifeline_at(at).filter(|_| clicks == 1);
        let Some(from) = self.dot_at(at).or(line) else {
            return false;
        };
        self.drag = Drag::Connector {
            from,
            at,
            to: Some(from),
        };
        true
    }

    /// The shape or group a connector ends at when it is dropped here.
    pub(super) fn shape_near(&self, at: Point) -> Option<TopicId> {
        if self.current().is_sequence() {
            return self.participant_near(at);
        }
        let near = |id: &TopicId| {
            let is_group = self.current().is_group(*id);
            let rect = self.layout.nodes[id].rect;
            !is_group && rect.inflate(8., 8.).contains(at)
        };
        let exact = self.layout.topic_at(at);
        exact.or_else(|| self.layout.order.iter().rev().copied().find(near))
    }

    pub(super) fn shapes_dragged(&mut self, mut shapes: Shapes, at: Point, cx: &mut Context<Self>) {
        let sheet = self.current();
        if sheet.is_sequence() {
            return self.steps_dragged(shapes, at, cx);
        }
        let mut by = (at.x - shapes.from.x, at.y - shapes.from.y);
        let guides = self.snap(&shapes, &mut by);
        // Groups as they were, because they follow their members.
        let outside = |id: &TopicId| {
            let dragged = |own: &TopicId| own == id || sheet.is_ancestor(*own, *id);
            !shapes.ids.iter().any(dragged)
        };
        let mut groups = shapes.base.order.iter().rev().copied().filter(outside);
        let kind = sheet.diagram.unwrap_or_default().kind;
        let takes = |id: &TopicId| sheet.is_group(*id) || kind.nests(sheet.shape_of(*id));
        let into = groups.find(|id| takes(id) && shapes.base.nodes[id].rect.contains(at));
        // Lanes are only useful side by side.
        let has_lane = shapes.ids.iter().any(|id| sheet.is_lane(*id));
        let into = into.filter(|_| !has_lane).unwrap_or(sheet.root);
        shapes.moved = Some(Moved {
            by,
            into,
            guides,
            slot: None,
        });
        self.preview(shapes, cx);
    }

    /// Shows the diagram as it is when the shapes are dropped now.
    pub(super) fn preview(&mut self, shapes: Shapes, cx: &mut Context<Self>) {
        if let Some(sheet) = shapes.dropped(self.current()) {
            let layout = Layout::compute(&sheet, sheet.look(), None);
            self.show_layout(layout, true);
            for id in shapes.ids.iter().flat_map(|id| sheet.subtree(*id)) {
                if let Some(node) = self.layout.nodes.get(&id) {
                    self.shown.insert(id, node.rect);
                }
            }
        }
        self.drag = Drag::Shapes(Box::new(shapes));
        cx.notify();
    }

    /// Corrects a move so that middles line up, and returns the guides.
    fn snap(&self, shapes: &Shapes, by: &mut (f32, f32)) -> Vec<Rect> {
        let sheet = self.current();
        let [id] = *shapes.ids else {
            return Vec::new();
        };
        if sheet.is_group(id) {
            return Vec::new();
        }
        let reach = SNAP / self.camera.zoom;
        let own = shapes.base.nodes[&id].rect.translate(by.0, by.1);
        let others = shapes.base.iter();
        let others = others.filter(|node| node.id != id && !sheet.is_group(node.id));
        let others: Vec<Rect> = others.map(|node| node.rect).collect();
        let closest = |distance: &dyn Fn(&Rect) -> f32| {
            let near = others.iter().filter(|rect| distance(rect).abs() < reach);
            near.min_by(|a, b| distance(a).abs().total_cmp(&distance(b).abs()))
        };
        let center = own.center();
        let across = closest(&|rect| rect.center().x - center.x);
        let down = closest(&|rect| rect.center().y - center.y);
        by.0 += across.map_or(0., |rect| rect.center().x - center.x);
        by.1 += down.map_or(0., |rect| rect.center().y - center.y);
        let vertical = across.map(|rect| {
            let area = own.union(rect);
            Rect::new(rect.center().x, area.y, 0., area.h)
        });
        let horizontal = down.map(|rect| {
            let area = own.union(rect);
            Rect::new(area.x, rect.center().y, area.w, 0.)
        });
        vertical.into_iter().chain(horizontal).collect()
    }

    pub(super) fn shapes_dropped(&mut self, shapes: &Shapes, cx: &mut Context<Self>) {
        self.edit(cx, |sheet| {
            if let Some(dropped) = shapes.dropped(sheet) {
                *sheet = dropped;
            }
        });
    }

    pub(super) fn resized(
        &mut self,
        id: TopicId,
        center: Point,
        at: Point,
        cx: &mut Context<Self>,
    ) {
        let by = 4. / self.camera.zoom;
        let half = |at: f32, center: f32| (at - by - center).max(SMALLEST / 2.);
        let size = (half(at.x, center.x) * 2., half(at.y, center.y) * 2.);
        self.drag = Drag::Resize {
            id,
            center,
            size: Some(size),
        };
        let mut sheet = self.current().clone();
        sheet.edit(id, |content| content.style.size = Some(size));
        let layout = Layout::compute(&sheet, sheet.look(), None);
        self.show_layout(layout, true);
        if let Some(node) = self.layout.nodes.get(&id) {
            self.shown.insert(id, node.rect);
        }
        cx.notify();
    }

    pub(super) fn connector_dropped(
        &mut self,
        from: TopicId,
        to: Option<TopicId>,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current().is_sequence() {
            return self.message_dropped(from, to, at, window, cx);
        }
        match to {
            Some(to) if to == from => {}
            Some(to) => self.join(from, to, window, cx),
            None => self.add_shape_at(at, Some(from), window, cx),
        }
    }
}
