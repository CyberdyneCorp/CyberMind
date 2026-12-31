//! Dragging topics to another place in the map. It stands still until the
//! pointer rests on a new place, and then shows itself as it will be after the
//! drop.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use cybermind_core::layout::Link;
use cybermind_core::{Layout, Node, Point, Rect, Sheet, TopicId};
use gpui::{Context, Pixels};

use super::Editor;
use super::drag::Drag;

/// How long the pointer stays on a target before the map makes room there.
/// Without it, topics would jump away from a pointer on its way to them, and
/// the map would move at every topic that is passed.
pub(super) const REST: Duration = Duration::from_millis(250);

/// Topics that follow the pointer.
#[derive(Clone, Debug)]
pub struct Carried {
    pub ids: Vec<TopicId>,
    /// Where the button was pressed.
    pub start: gpui::Point<Pixels>,
    /// The same in map coordinates.
    from: Point,
    /// The map before the drag.
    pub base: Rc<Layout>,
    /// Pointer in map coordinates, once the drag has really begun.
    pub at: Option<Point>,
    pub target: DropTarget,
    /// The target that the map shows, which follows `target` after a moment.
    pub shown: DropTarget,
    /// Whether empty space sets the topics free, because Alt is held.
    pub detach: bool,
    /// Area that keeps `target`. Topics move when the map makes room, and
    /// without it the target would change under a pointer that rests.
    zone: Option<Rect>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DropTarget {
    /// The topics stay where they are.
    #[default]
    Nowhere,
    /// Empty space, away from the parent: the topics become floating.
    Free,
    /// Empty space: the topics stay there and keep their parents.
    Place,
    /// Last child of a topic.
    Into(TopicId),
    /// Child of `parent` at `index`.
    Between { parent: TopicId, index: usize },
}

impl DropTarget {
    /// The topic that gets the dragged ones.
    pub fn parent(self) -> Option<TopicId> {
        match self {
            DropTarget::Into(parent) | DropTarget::Between { parent, .. } => Some(parent),
            DropTarget::Free | DropTarget::Place | DropTarget::Nowhere => None,
        }
    }
}

impl Carried {
    pub fn new(
        ids: Vec<TopicId>,
        start: gpui::Point<Pixels>,
        from: Point,
        base: Rc<Layout>,
    ) -> Self {
        Carried {
            ids,
            start,
            from,
            base,
            at: None,
            target: DropTarget::Nowhere,
            shown: DropTarget::Nowhere,
            detach: false,
            zone: None,
        }
    }

    /// Whether the topics hang on the pointer, and the map is as before.
    pub fn is_lifted(&self) -> bool {
        self.shown.parent().is_none()
    }

    /// The dragged topics that were visible, where they were.
    pub fn home(&self) -> impl Iterator<Item = &Node> {
        self.ids.iter().filter_map(|id| self.base.nodes.get(id))
    }

    /// Where a topic at `rect` is after it has followed the pointer.
    fn follow(&self, rect: Rect) -> Rect {
        let at = self.at.unwrap_or(self.from);
        Rect::new(
            rect.x + at.x - self.from.x,
            rect.y + at.y - self.from.y,
            rect.w,
            rect.h,
        )
    }

    /// Whether a topic keeps its parent in empty space.
    fn keeps_parent(&self, id: TopicId) -> bool {
        !self.detach && self.base.nodes.get(&id).is_some_and(Node::is_movable)
    }

    /// What empty space does with the topics.
    fn in_empty_space(&self) -> DropTarget {
        match self.ids.iter().any(|id| self.keeps_parent(*id)) {
            true => DropTarget::Place,
            false => DropTarget::Free,
        }
    }

    /// Puts a topic where it is under the pointer.
    fn put_down(&self, sheet: &mut Sheet, id: TopicId, at: Point) {
        let home = self.base.nodes.get(&id);
        let center = home.map_or(at, |node| self.follow(node.rect).center());
        let parent = home.filter(|_| self.keeps_parent(id));
        let parent = parent.and_then(|node| self.base.nodes.get(&node.parent?));
        match parent.map(|parent| parent.rect.center()) {
            Some(parent) => {
                let offset = (center.x - parent.x, center.y - parent.y);
                sheet.move_beside_parent(id, Some(offset));
            }
            None => {
                sheet.move_floating(id, (center.x, center.y));
            }
        }
    }

    /// The map before the drag, with only the dragged topics elsewhere.
    fn lifted(&self, sheet: &Sheet) -> Layout {
        let mut layout = (*self.base).clone();
        // Summaries go when nothing is left of what they cover.
        layout.order.retain(|id| sheet.get(*id).is_some());
        layout.nodes.retain(|id, _| sheet.get(*id).is_some());
        let moved = self.ids.iter().flat_map(|id| sheet.subtree(*id));
        let moved: HashSet<TopicId> = moved.collect();
        let (attached, free): (Vec<TopicId>, Vec<TopicId>) =
            self.ids.iter().partition(|id| self.keeps_parent(**id));
        for id in attached {
            let center = layout
                .nodes
                .get(&id)
                .map(|node| self.follow(node.rect).center());
            if let Some(center) = center {
                layout.move_branch(sheet, id, center);
            }
        }
        for id in free.iter().flat_map(|id| sheet.subtree(*id)) {
            if let Some(node) = layout.nodes.get_mut(&id) {
                node.rect = self.follow(node.rect);
            }
        }
        // On top of the others.
        layout.order.sort_by_key(|id| moved.contains(id));
        for id in &free {
            if let Some(node) = layout.nodes.get_mut(id) {
                (node.parent, node.link) = (None, Link::None);
            }
        }
        layout.bend_relationships(sheet);
        layout
    }

    /// Does to a sheet what dropping the topics on a target does.
    fn drop_on(&self, sheet: &mut Sheet, target: DropTarget) {
        let Some(at) = self.at else { return };
        match target {
            DropTarget::Nowhere => {}
            DropTarget::Into(parent) => {
                for id in &self.ids {
                    sheet.move_to(*id, parent, usize::MAX);
                }
            }
            DropTarget::Between { parent, mut index } => {
                // Each topic goes right after the one before it.
                for id in &self.ids {
                    if sheet.move_to(*id, parent, index) {
                        index = sheet.index_in_parent(*id).unwrap_or(index) + 1;
                    }
                }
            }
            DropTarget::Free | DropTarget::Place => {
                for id in &self.ids {
                    self.put_down(sheet, *id, at);
                }
            }
        }
    }
}

impl Editor {
    /// Moves the dragged topics along with the pointer and shows the map as it
    /// would be if they were dropped.
    pub(super) fn topics_dragged(
        &mut self,
        mut carried: Carried,
        at: Point,
        detach: bool,
        cx: &mut Context<Self>,
    ) {
        carried.at = Some(at);
        carried.detach = detach;
        let before = carried.target;
        self.aim(&mut carried, at);
        if carried.target.parent().is_none() && !carried.is_lifted() {
            // The map goes back, which can bring another topic under the pointer.
            self.lift(&mut carried);
            self.aim(&mut carried, at);
        }
        if carried.is_lifted() {
            self.lift(&mut carried);
        }
        if carried.target != before {
            self.make_room_soon(cx);
        }
        self.drag = Drag::Topics(carried);
        cx.notify();
    }

    fn aim(&self, carried: &mut Carried, at: Point) {
        if !carried.zone.is_some_and(|zone| zone.contains(at)) {
            (carried.target, carried.zone) = self.drop_target(carried, at);
        }
    }

    /// Shows the map with the target of the drag, unless it changes before.
    fn make_room_soon(&mut self, cx: &mut Context<Self>) {
        self.drop_timer = Some(cx.spawn(async move |editor, cx| {
            cx.background_executor().timer(REST).await;
            let show = |editor: &mut Editor, cx: &mut Context<Editor>| {
                if let Drag::Topics(carried) = &editor.drag {
                    let mut carried = carried.clone();
                    if carried.target.parent().is_some() {
                        editor.make_room(&mut carried);
                    }
                    editor.drag = Drag::Topics(carried);
                    cx.notify();
                }
            };
            editor.update(cx, show).ok();
        }));
    }

    pub(super) fn topics_dropped(&mut self, carried: &Carried, cx: &mut Context<Self>) {
        self.edit(cx, |sheet| carried.drop_on(sheet, carried.target));
        if self.preview.is_some() {
            // Nothing has changed, so the map goes back.
            self.relayout(true);
        }
    }

    /// Shows the map as it will be after a drop on the target.
    fn make_room(&mut self, carried: &mut Carried) {
        carried.shown = carried.target;
        let mut sheet = self.current().clone();
        carried.drop_on(&mut sheet, carried.target);
        let layout = Layout::compute(&sheet, sheet.look(), self.focus);
        self.show_layout(layout, true);
        self.preview = Some(sheet);
    }

    /// Shows the topics under the pointer. The gap that they leave closes only
    /// after the drop: a map that arranged itself anew whenever something is
    /// picked up would be hard to aim at.
    fn lift(&mut self, carried: &mut Carried) {
        carried.shown = carried.in_empty_space();
        let mut sheet = self.current().clone();
        carried.drop_on(&mut sheet, carried.shown);
        self.show_layout(carried.lifted(&sheet), true);
        // Without gliding, so they stay under the pointer.
        for id in carried.ids.iter().flat_map(|id| sheet.subtree(*id)) {
            if let Some(node) = self.layout.nodes.get(&id) {
                self.shown.insert(id, node.rect);
            }
        }
        self.preview = Some(sheet);
    }

    /// What dropping the topics now does, for a label at the pointer.
    pub(super) fn drop_hint(&self, carried: &Carried, alt: &str) -> String {
        let sheet = self.current();
        let name = |id: TopicId| format!("“{}”", short_title(sheet.content(id).caption()));
        let mut parents = carried.ids.iter().map(|id| sheet.topic(*id).parent);
        let first = parents.next().flatten();
        let parent = first.filter(|first| parents.all(|other| other == Some(*first)));
        match (carried.target, parent) {
            (DropTarget::Nowhere, _) => "Leave where it is".into(),
            (DropTarget::Into(new), _) => format!("Move into {}", name(new)),
            (DropTarget::Between { parent: new, .. }, old) if old == Some(new) => {
                format!("Change the order in {}", name(new))
            }
            (DropTarget::Between { parent: new, .. }, _) => {
                format!("Move here, into {}", name(new))
            }
            (DropTarget::Place, Some(old)) => {
                format!("Move, still in {} · {alt} detaches", name(old))
            }
            (DropTarget::Place, None) => format!("Move, still connected · {alt} detaches"),
            (DropTarget::Free, Some(old)) => format!("Detach from {}", name(old)),
            (DropTarget::Free, None) => "Move".into(),
        }
    }

    /// Where topics go when they are dropped at a point of the map as it is
    /// shown, and the area in which that stays so.
    fn drop_target(&self, carried: &Carried, at: Point) -> (DropTarget, Option<Rect>) {
        let sheet = self.current();
        let is_carried = |node: &Node| {
            let mut ids = carried.ids.iter();
            ids.any(|id| *id == node.id || sheet.is_ancestor(*id, node.id))
        };
        let under = |node: &&Node| node.rect.inflate(10., 6.).contains(at);
        let (own, others): (Vec<_>, Vec<_>) = self
            .layout
            .iter()
            .filter(under)
            .partition(|node| is_carried(node));
        let distance = |node: &Node| node.rect.center().distance(at);
        let hit = others
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        match hit {
            Some(node) => {
                let (target, zone) = target_at(sheet, node, at);
                (target, Some(zone))
            }
            // Over the place that was made for them.
            None if !own.is_empty() && !carried.is_lifted() => (carried.shown, None),
            None if carried.home().any(|node| node.rect.contains(at)) => {
                (DropTarget::Nowhere, None)
            }
            None => (carried.in_empty_space(), None),
        }
    }
}

/// The beginning of a title, on one line.
pub(super) fn short_title(title: impl AsRef<str>) -> String {
    let title = title.as_ref().replace('\n', " ");
    let mut short: String = title.chars().take(32).collect();
    if short.len() < title.len() {
        short.push('…');
    }
    short
}

/// Near the edge facing the next or previous sibling means "between", the rest
/// of a topic means "into".
fn target_at(sheet: &Sheet, node: &Node, at: Point) -> (DropTarget, Rect) {
    let area = node.rect.inflate(10., 6.);
    let (Some(parent), Some(index)) = (node.parent, sheet.index_in_parent(node.id)) else {
        return (DropTarget::Into(node.id), area);
    };
    let stacked = match node.link {
        Link::Side(dir) => dir.is_horizontal(),
        Link::Axis | Link::Bone => false,
        _ => true,
    };
    let rect = node.rect;
    let (position, start, low, high, end) = if stacked {
        let edge = |part: f32| rect.y + rect.h * part;
        (at.y, area.y, edge(0.28), edge(0.72), area.bottom())
    } else {
        let edge = |part: f32| rect.x + rect.w * part;
        (at.x, area.x, edge(0.28), edge(0.72), area.right())
    };
    let (target, from, to) = if position < low {
        (DropTarget::Between { parent, index }, start, low)
    } else if position > high {
        let index = index + 1;
        (DropTarget::Between { parent, index }, high, end)
    } else {
        (DropTarget::Into(node.id), low, high)
    };
    let zone = if stacked {
        Rect::new(area.x, from, area.w, to - from)
    } else {
        Rect::new(from, area.y, to - from, area.h)
    };
    (target, zone)
}
