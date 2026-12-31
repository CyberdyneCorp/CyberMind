//! Topics that were moved by hand and keep their parent.

use super::{Dir, Layout, Link, Node};
use crate::geometry::{Point, Rect, pt};
use crate::model::{Sheet, TopicId};

impl Dir {
    pub(crate) fn opposite(self) -> Dir {
        match self {
            Dir::Right => Dir::Left,
            Dir::Left => Dir::Right,
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
        }
    }
}

/// The side of `from` that a line to `to` leaves from.
fn side_towards(from: Rect, to: Rect) -> Dir {
    let across = (to.x - from.right()).max(from.x - to.right());
    let down = (to.y - from.bottom()).max(from.y - to.bottom());
    let (from, to) = (from.center(), to.center());
    // Lines to the side are the usual ones, if there is a little room for them.
    match across >= down.min(16.) {
        true if to.x >= from.x => Dir::Right,
        true => Dir::Left,
        false if to.y >= from.y => Dir::Down,
        false => Dir::Up,
    }
}

fn mirrored(rect: Rect, around: Point, horizontal: bool) -> Rect {
    let center = rect.center();
    let center = match horizontal {
        true => pt(around.x * 2. - center.x, center.y),
        false => pt(center.x, around.y * 2. - center.y),
    };
    Rect::centered(center, rect.w, rect.h)
}

impl Node {
    /// Whether a topic can be moved without leaving its parent. Tables have
    /// fixed places, and summaries belong to what they cover.
    pub fn is_movable(&self) -> bool {
        !matches!(self.link, Link::None | Link::Cell | Link::Summary(_))
    }
}

impl Layout {
    pub(super) fn place_by_hand(&mut self, sheet: &Sheet) {
        // Parents come first, so branches in moved branches go along.
        for id in self.order.clone() {
            let offset = sheet.topic(id).offset;
            let parent = self.nodes[&id].parent;
            let parent = parent.and_then(|id| Some(self.nodes.get(&id)?.rect.center()));
            if let (Some((x, y)), Some(parent)) = (offset, parent) {
                self.move_branch(sheet, id, parent.offset(x, y));
            }
        }
    }

    /// Moves a topic and all below it, and draws its line from where it is now.
    pub fn move_branch(&mut self, sheet: &Sheet, id: TopicId, center: Point) {
        let Some(node) = self.nodes.get(&id).filter(|node| node.is_movable()) else {
            return;
        };
        let Some(parent) = node.parent.and_then(|id| self.nodes.get(&id)) else {
            return;
        };
        let (old, parent) = (node.rect.center(), parent.rect);
        let usual = node.grow;
        let branch: Vec<TopicId> = sheet.subtree(id);
        for id in &branch {
            if let Some(node) = self.nodes.get_mut(id) {
                node.rect = node.rect.translate(center.x - old.x, center.y - old.y);
            }
        }
        let is_beyond = match usual {
            Dir::Right => center.x < parent.center().x,
            Dir::Left => center.x > parent.center().x,
            Dir::Down => center.y < parent.center().y,
            Dir::Up => center.y > parent.center().y,
        };
        if is_beyond {
            self.turn_around(&branch, center, usual.is_horizontal());
        }
        let node = self.nodes.get_mut(&id).expect("the topic is visible");
        node.link = Link::Side(side_towards(parent, node.rect));
        for child in &sheet.topic(id).children {
            // They were on a bone, which is gone.
            if let Some(child) = self.nodes.get_mut(child).filter(|c| c.link == Link::Rib) {
                child.link = Link::Side(Dir::Right);
            }
        }
    }

    /// Lets a branch grow away from its parent again after it was moved to the
    /// other side. Lists and tables look the same on both sides.
    fn turn_around(&mut self, branch: &[TopicId], center: Point, horizontal: bool) {
        let below = branch[1..].iter().filter_map(|id| self.nodes.get(id));
        let can_turn = below.into_iter().all(|node| {
            matches!(node.link, Link::Side(dir) | Link::Summary(dir)
                if dir.is_horizontal() == horizontal)
        });
        if !can_turn {
            return;
        }
        for (index, id) in branch.iter().enumerate() {
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            node.grow = node.grow.opposite();
            if index == 0 {
                continue;
            }
            node.rect = mirrored(node.rect, center, horizontal);
            node.link = match node.link {
                Link::Side(dir) => Link::Side(dir.opposite()),
                Link::Summary(dir) => Link::Summary(dir.opposite()),
                other => other,
            };
        }
    }
}
