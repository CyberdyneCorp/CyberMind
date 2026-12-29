//! Dragging topics to another place in the map, which shows itself as it will
//! be after the drop.

use std::time::Duration;

use cybermind_core::layout::Link;
use cybermind_core::{Layout, Node, Point, Rect, Sheet, TopicId};
use gpui::{Context, Pixels};

use super::Editor;
use super::drag::Drag;

/// How long the pointer stays on a target before the map makes room there.
/// Without it, topics would jump away from a pointer on its way to them.
pub(super) const REST: Duration = Duration::from_millis(150);

/// Topics that follow the pointer.
#[derive(Clone, Debug)]
pub struct Carried {
    pub ids: Vec<TopicId>,
    /// Where the button was pressed.
    pub start: gpui::Point<Pixels>,
    /// Pointer in map coordinates, once the drag has really begun.
    pub at: Option<Point>,
    pub target: DropTarget,
    /// The target that the map shows, which follows `target` after a moment.
    pub shown: DropTarget,
    /// Area that keeps `target`. Topics move when the map makes room, and
    /// without it the target would change under a pointer that rests.
    zone: Option<Rect>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DropTarget {
    /// The topics stay where they are.
    #[default]
    Nowhere,
    /// Empty space: the topics become floating.
    Free,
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
            DropTarget::Free | DropTarget::Nowhere => None,
        }
    }
}

impl Carried {
    pub fn new(ids: Vec<TopicId>, start: gpui::Point<Pixels>) -> Self {
        Carried {
            ids,
            start,
            at: None,
            target: DropTarget::Nowhere,
            shown: DropTarget::Nowhere,
            zone: None,
        }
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
            DropTarget::Free => {
                for (n, id) in self.ids.iter().enumerate() {
                    sheet.move_floating(*id, (at.x, at.y + n as f32 * 60.));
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
        cx: &mut Context<Self>,
    ) {
        carried.at = Some(at);
        let before = carried.target;
        self.aim(&mut carried, at);
        if carried.target == DropTarget::Free && carried.shown != DropTarget::Free {
            // The map closes the gap that they leave, which can bring another
            // topic under the pointer.
            self.preview_drop(&mut carried, DropTarget::Free);
            self.aim(&mut carried, at);
        }
        if carried.shown == DropTarget::Free {
            self.preview_drop(&mut carried, DropTarget::Free);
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
                    let (mut carried, target) = (carried.clone(), carried.target);
                    editor.preview_drop(&mut carried, target);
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

    fn preview_drop(&mut self, carried: &mut Carried, target: DropTarget) {
        carried.shown = target;
        let mut sheet = self.current().clone();
        carried.drop_on(&mut sheet, target);
        let layout = Layout::compute(&sheet, sheet.look(), self.focus);
        self.show_layout(layout, true);
        if target == DropTarget::Free {
            // Without gliding, so they stay under the pointer.
            for id in carried.ids.iter().flat_map(|id| sheet.subtree(*id)) {
                if let Some(node) = self.layout.nodes.get(&id) {
                    self.shown.insert(id, node.rect);
                }
            }
        }
        self.preview = Some(sheet);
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
            None if !own.is_empty() => (carried.shown, None),
            None => (DropTarget::Free, None),
        }
    }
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
