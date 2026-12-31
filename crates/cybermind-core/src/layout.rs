//! Automatic layout. Every subtree becomes a [`Block`], a rigid group of
//! rectangles, and parents only ever place whole blocks. That keeps topics from
//! overlapping no matter how structures are mixed inside one map.

mod by_hand;
mod relationships;
mod table;

use std::collections::HashMap;

use crate::color::Color;
use crate::diagram;
use crate::geometry::{Point, Rect, pt};
use crate::model::{Sheet, Structure, Topic, TopicId};
use crate::theme::Theme;
use crate::topic_box::TopicBox;
pub use relationships::title_area;
pub use table::Cell;

const BOUNDARY_PAD: f32 = 12.;
const BOUNDARY_TITLE: f32 = 20.;
const SUMMARY_GAP: f32 = 44.;
const TREE_INDENT: f32 = 30.;
/// Horizontal shift of a fish bone per unit of height.
pub const BONE_SLANT: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Right,
    Left,
    Down,
    Up,
}

impl Dir {
    pub fn is_horizontal(self) -> bool {
        matches!(self, Dir::Right | Dir::Left)
    }
}

/// How a topic is connected to its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Main and floating topics that are not attached to anything.
    None,
    /// From the parent's side facing `Dir` to this topic's opposite side.
    Side(Dir),
    /// One brace per parent, spanning all its children.
    Brace,
    /// Down (or up) the parent's left edge, then right.
    Indent(Dir),
    /// Along a timeline, from the previous sibling.
    Axis,
    /// A slanted fish bone ending on the parent's spine.
    Bone,
    /// Horizontal, from a fish bone.
    Rib,
    /// In a table, which has a grid instead of lines.
    Cell,
    /// Bracket over a range of siblings.
    Summary(Dir),
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: TopicId,
    pub parent: Option<TopicId>,
    pub rect: Rect,
    pub depth: usize,
    /// Branch colour.
    pub color: Color,
    pub link: Link,
    /// Side of the topic where its expand/collapse handle goes.
    pub grow: Dir,
    /// Topics hidden because this one is collapsed.
    pub hidden: usize,
}

impl Node {
    /// Centre of the expand/collapse handle.
    pub fn handle(&self) -> Point {
        let (rect, center) = (&self.rect, self.rect.center());
        match self.grow {
            Dir::Right => pt(rect.right() + 13., center.y),
            Dir::Left => pt(rect.x - 13., center.y),
            Dir::Down => pt(center.x, rect.bottom() + 13.),
            Dir::Up => pt(center.x, rect.y - 13.),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub nodes: HashMap<TopicId, Node>,
    pub boxes: HashMap<TopicId, TopicBox>,
    /// Visible topics, parents before children.
    pub order: Vec<TopicId>,
    /// Grids of tables.
    pub cells: Vec<Cell>,
    /// Lines of a diagram, one for each relationship.
    pub paths: Vec<diagram::Path>,
    /// Where the middles of the relationships of a map are, seen from the middle
    /// between their topics. The others take the short way.
    pub bends: Vec<Option<Point>>,
}

impl Layout {
    /// Lays out the whole sheet, or only the branch at `focus`.
    pub fn compute(sheet: &Sheet, theme: &Theme, focus: Option<TopicId>) -> Layout {
        if sheet.is_diagram() {
            return diagram::layout::compute(sheet, theme);
        }
        let focus = focus.filter(|id| sheet.get(*id).is_some());
        let mut builder = Builder {
            sheet,
            theme,
            layout: Layout::default(),
        };
        let root = focus.unwrap_or(sheet.root);
        builder.tree(root, Point::default(), sheet.structure, 0);
        if focus.is_none() {
            for (index, id) in sheet.floating.iter().enumerate() {
                let (x, y) = sheet.topic(*id).position.unwrap_or_default();
                let color = builder.palette(index + 2);
                builder.visit(*id, None, 1, color);
                builder.place(*id, pt(x, y), Structure::MindMap);
            }
        }
        let mut layout = builder.layout;
        layout.place_by_hand(sheet);
        layout.bend_relationships(sheet);
        layout
    }

    pub fn iter(&self) -> impl Iterator<Item = &Node> {
        self.order.iter().filter_map(|id| self.nodes.get(id))
    }

    /// Space covered by the visible topics.
    pub fn bounds(&self) -> Rect {
        Rect::union_all(self.iter().map(|node| self.area(node))).unwrap_or_default()
    }

    /// The topic together with its callouts.
    fn area(&self, node: &Node) -> Rect {
        self.boxes[&node.id].area(node.rect)
    }

    /// The cells with their areas on the map.
    pub fn cells(&self) -> impl Iterator<Item = (&Cell, Rect)> {
        self.cells.iter().filter_map(|cell| {
            let owner = self.nodes.get(&cell.owner)?.rect;
            Some((cell, cell.area.translate(owner.x, owner.y)))
        })
    }

    /// The topic whose callout is at a point, and which of its callouts.
    pub fn callout_at(&self, point: Point) -> Option<(TopicId, usize)> {
        self.iter().find_map(|node| {
            let mut callouts = self.boxes[&node.id].callouts(node.rect);
            let index = callouts.position(|(_, area)| area.contains(point))?;
            Some((node.id, index))
        })
    }

    /// Topmost topic at a point.
    pub fn topic_at(&self, point: Point) -> Option<TopicId> {
        let hit = |id: &&TopicId| {
            let rect = self.nodes[*id].rect;
            let measured = &self.boxes[*id];
            // Groups react on their title and border, not on their whole area.
            let is_inside = measured.is_header()
                && !measured.room(rect).contains(point)
                && rect.inflate(-6., -6.).contains(point);
            rect.contains(point) && !is_inside
        };
        self.order.iter().rev().find(hit).copied()
    }

    /// The innermost group of a diagram at a point.
    pub fn group_at(&self, point: Point) -> Option<TopicId> {
        let hit =
            |id: &&TopicId| self.boxes[*id].is_header() && self.nodes[*id].rect.contains(point);
        self.order.iter().rev().find(hit).copied()
    }

    /// Area of a subtree including nested boundaries.
    pub fn extent(&self, sheet: &Sheet, id: TopicId) -> Option<Rect> {
        let node = self.nodes.get(&id)?;
        let area = self.area(node);
        if node.hidden > 0 {
            return Some(area);
        }
        let topic = sheet.get(id)?;
        let below = topic
            .children
            .iter()
            .copied()
            .chain(topic.summaries.iter().map(|s| s.topic))
            .filter_map(|child| self.extent(sheet, child));
        let grid = self.cells().filter(|(cell, _)| cell.owner == id);
        let grid = grid.map(|(_, area)| area);
        let frames = topic
            .boundaries
            .iter()
            .filter_map(|b| self.boundary(sheet, topic, b.first, b.last));
        Rect::union_all(std::iter::once(area).chain(below).chain(frames).chain(grid))
    }

    /// Area of consecutive children and everything below them.
    pub fn range_extent(
        &self,
        sheet: &Sheet,
        parent: &Topic,
        first: TopicId,
        last: TopicId,
    ) -> Option<Rect> {
        let at = |id| parent.children.iter().position(|c| *c == id);
        let children = parent.children.get(at(first)?..=at(last)?)?;
        Rect::union_all(children.iter().filter_map(|c| self.extent(sheet, *c)))
    }

    /// The frame drawn for a boundary.
    pub fn boundary(
        &self,
        sheet: &Sheet,
        parent: &Topic,
        first: TopicId,
        last: TopicId,
    ) -> Option<Rect> {
        let inner = self.range_extent(sheet, parent, first, last)?;
        let frame = inner.inflate(BOUNDARY_PAD, BOUNDARY_PAD);
        Some(Rect::new(
            frame.x,
            frame.y - BOUNDARY_TITLE + 6.,
            frame.w,
            frame.h + BOUNDARY_TITLE - 6.,
        ))
    }
}

/// A subtree laid out in its own coordinates.
struct Block {
    placed: Vec<Placement>,
    /// Their areas are absolute until the block is placed.
    cells: Vec<Cell>,
    /// Outline of the topic at the top of the block.
    node: Rect,
    bounds: Rect,
}

struct Placement {
    id: TopicId,
    rect: Rect,
    link: Link,
    grow: Dir,
}

impl Block {
    fn single(id: TopicId, size: &TopicBox) -> Block {
        let rect = Rect::centered(Point::default(), size.width, size.height);
        let placement = Placement {
            id,
            rect,
            link: Link::None,
            grow: Dir::Right,
        };
        Block {
            placed: vec![placement],
            cells: Vec::new(),
            node: rect,
            bounds: size.area(rect),
        }
    }

    fn set_link(mut self, link: Link) -> Block {
        self.placed[0].link = link;
        self
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        for item in &mut self.placed {
            item.rect = item.rect.translate(dx, dy);
        }
        for cell in &mut self.cells {
            cell.area = cell.area.translate(dx, dy);
        }
        self.node = self.node.translate(dx, dy);
        self.bounds = self.bounds.translate(dx, dy);
    }

    fn absorb(&mut self, other: Block) {
        self.bounds = self.bounds.union(&other.bounds);
        self.placed.extend(other.placed);
        self.cells.extend(other.cells);
    }
}

/// Space along the stacking axis.
fn span(rect: &Rect, grow: Dir) -> f32 {
    if grow.is_horizontal() { rect.h } else { rect.w }
}

struct Builder<'a> {
    sheet: &'a Sheet,
    theme: &'a Theme,
    layout: Layout,
}

impl Builder<'_> {
    fn palette(&self, index: usize) -> Color {
        self.theme.branches[index % self.theme.branches.len()]
    }

    fn tree(&mut self, id: TopicId, center: Point, structure: Structure, depth: usize) {
        let root_color = self.theme.root;
        self.visit(id, None, depth, root_color);
        self.place(id, center, structure);
    }

    fn place(&mut self, id: TopicId, center: Point, inherited: Structure) {
        let mut block = self.block(id, inherited);
        block.translate(center.x, center.y);
        let cells = table::attach(block.cells, &block.placed);
        self.layout.cells.extend(cells);
        for item in block.placed {
            if let Some(node) = self.layout.nodes.get_mut(&item.id) {
                node.rect = item.rect;
                node.link = item.link;
                node.grow = item.grow;
            }
        }
    }

    /// Records a visible subtree with everything except positions.
    fn visit(&mut self, id: TopicId, parent: Option<TopicId>, depth: usize, color: Color) {
        let topic = self.sheet.topic(id);
        let color = topic.content.style.branch.unwrap_or(color);
        let has_children = !topic.children.is_empty();
        let hidden = if topic.content.collapsed && has_children {
            self.sheet.subtree(id).len() - 1
        } else {
            0
        };
        let node = Node {
            id,
            parent,
            rect: Rect::default(),
            depth,
            color,
            link: Link::None,
            grow: Dir::Right,
            hidden,
        };
        self.layout.nodes.insert(id, node);
        self.layout.order.push(id);
        let measured = TopicBox::measure(&topic.content, self.theme, depth);
        self.layout.boxes.insert(id, measured);
        if hidden > 0 {
            return;
        }
        for (index, child) in topic.children.iter().enumerate() {
            let color = if depth == 0 {
                self.palette(index)
            } else {
                color
            };
            self.visit(*child, Some(id), depth + 1, color);
        }
        for summary in &topic.summaries {
            self.visit(summary.topic, Some(id), depth.max(1) + 1, color);
        }
    }

    fn is_open(&self, id: TopicId) -> bool {
        self.layout.nodes[&id].hidden == 0 && !self.sheet.topic(id).children.is_empty()
    }

    fn block(&self, id: TopicId, inherited: Structure) -> Block {
        let size = &self.layout.boxes[&id];
        let mut block = Block::single(id, size);
        let structure = resolve(self.sheet.content(id).structure, inherited);
        block.placed[0].grow = match structure {
            Structure::LogicLeft => Dir::Left,
            Structure::OrgDown => Dir::Down,
            Structure::OrgUp => Dir::Up,
            // Trees and timelines list children right below the topic, where a
            // handle would cover the first one.
            _ => Dir::Right,
        };
        if !self.is_open(id) {
            return block;
        }
        match structure {
            Structure::MindMap => self.mind_map(id, &mut block),
            Structure::LogicRight => self.sides(id, &mut block, Dir::Right, structure),
            Structure::LogicLeft => self.sides(id, &mut block, Dir::Left, structure),
            Structure::Brace => self.sides(id, &mut block, Dir::Right, structure),
            Structure::OrgDown => self.sides(id, &mut block, Dir::Down, structure),
            Structure::OrgUp => self.sides(id, &mut block, Dir::Up, structure),
            Structure::Tree => self.indented(id, &mut block, Dir::Down),
            Structure::Timeline => self.timeline(id, &mut block),
            Structure::Fishbone => self.fishbone(id, &mut block),
            Structure::Table => self.table(id, &mut block),
            Structure::Matrix => self.matrix(id, &mut block),
        }
        block
    }

    fn child_blocks(&self, id: TopicId, inherited: Structure, link: Link) -> Vec<Block> {
        let children = &self.sheet.topic(id).children;
        let block = |child: &TopicId| self.block(*child, inherited).set_link(link);
        children.iter().map(block).collect()
    }

    /// Children on one side of the topic, centred on it.
    fn sides(&self, id: TopicId, block: &mut Block, dir: Dir, structure: Structure) {
        let link = match structure {
            Structure::Brace => Link::Brace,
            _ => Link::Side(dir),
        };
        let blocks = self.child_blocks(id, structure, link);
        self.attach_side(id, block, blocks, 0, dir);
    }

    /// Children split between right and left so both sides have about as many
    /// topics. Heights do not count: a note or an image must not send branches
    /// to the other side.
    fn mind_map(&self, id: TopicId, block: &mut Block) {
        let split = self.split(id);
        let (right, left) = self.sheet.topic(id).children.split_at(split);
        let blocks = |children: &[TopicId], structure, dir| {
            let block = |child: &TopicId| self.block(*child, structure).set_link(Link::Side(dir));
            children.iter().map(block).collect()
        };
        let right = blocks(right, Structure::LogicRight, Dir::Right);
        let left = blocks(left, Structure::LogicLeft, Dir::Left);
        self.attach_side(id, block, right, 0, Dir::Right);
        self.attach_side(id, block, left, split, Dir::Left);
    }

    /// How many children of a mind map are on its right side.
    fn split(&self, id: TopicId) -> usize {
        let topic = self.sheet.topic(id);
        let children = &topic.children;
        let has_ranges = !topic.boundaries.is_empty() || !topic.summaries.is_empty();
        if children.len() <= 2 && !has_ranges {
            return children.len();
        }
        let weights: Vec<usize> = children.iter().map(|child| self.leaves(*child)).collect();
        let total: usize = weights.iter().sum();
        let mut sum = 0;
        let beyond_half = weights.iter().position(|weight| {
            let doubled_middle = sum * 2 + weight;
            sum += weight;
            doubled_middle > total
        });
        let mut split = beyond_half.unwrap_or(children.len()).max(1);
        // A boundary or summary must stay on one side.
        let at = |id| children.iter().position(|c| *c == id).unwrap_or(0);
        let ranges = topic.boundaries.iter().map(|b| (at(b.first), at(b.last)));
        let summaries = topic.summaries.iter().map(|s| (at(s.first), at(s.last)));
        for (first, last) in ranges.chain(summaries) {
            if first < split && split <= last {
                split = last + 1;
            }
        }
        split
    }

    /// Topics at the ends of a branch, also of a closed one.
    fn leaves(&self, id: TopicId) -> usize {
        let children = self.sheet.topic(id).children.iter();
        children
            .map(|child| self.leaves(*child))
            .sum::<usize>()
            .max(1)
    }

    fn attach_side(
        &self,
        id: TopicId,
        block: &mut Block,
        children: Vec<Block>,
        offset: usize,
        dir: Dir,
    ) {
        let depth = self.layout.nodes[&id].depth;
        let distance = match (dir.is_horizontal(), depth) {
            (true, 0) => 72.,
            (true, _) => 46.,
            (false, 0) => 60.,
            (false, _) => 44.,
        };
        let Some(mut group) = self.stack(id, children, offset, dir) else {
            return;
        };
        // Callouts can be wider than the topic, and are above it.
        let (own, bounds) = (block.placed[0].rect, group.bounds);
        let area = self.layout.boxes[&id].area(own);
        let center = own.center();
        let (dx, dy) = match dir {
            Dir::Right => (
                area.right() + distance - bounds.x,
                center.y - bounds.center().y,
            ),
            Dir::Left => (
                area.x - distance - bounds.right(),
                center.y - bounds.center().y,
            ),
            Dir::Down => (
                center.x - bounds.center().x,
                area.bottom() + distance - bounds.y,
            ),
            Dir::Up => (
                center.x - bounds.center().x,
                area.y - distance - bounds.bottom(),
            ),
        };
        group.translate(dx, dy);
        block.absorb(group);
    }

    /// Lines up sibling blocks along the axis across `dir`, with room for their
    /// boundaries and summaries. `offset` is the child index of `blocks[0]`.
    fn stack(&self, parent: TopicId, blocks: Vec<Block>, offset: usize, dir: Dir) -> Option<Block> {
        let depth = self.layout.nodes[&parent].depth;
        let gap = match (dir.is_horizontal(), depth) {
            (true, 0) => 22.,
            (true, _) => 12.,
            (false, 0) => 30.,
            (false, _) => 20.,
        };
        let topic = self.sheet.topic(parent);
        let count = blocks.len();
        let at = |id: TopicId| {
            let index = topic.children.iter().position(|c| *c == id)?;
            index.checked_sub(offset).filter(|index| *index < count)
        };
        let mut before = vec![0f32; count];
        let mut after = vec![0f32; count];
        for boundary in &topic.boundaries {
            if let (Some(first), Some(last)) = (at(boundary.first), at(boundary.last)) {
                before[first] += BOUNDARY_PAD + BOUNDARY_TITLE;
                after[last] += BOUNDARY_PAD;
            }
        }
        let mut summaries = Vec::new();
        for summary in &topic.summaries {
            let (Some(first), Some(last)) = (at(summary.first), at(summary.last)) else {
                continue;
            };
            let inherited = match dir {
                Dir::Left => Structure::LogicLeft,
                Dir::Right => Structure::LogicRight,
                Dir::Down => Structure::OrgDown,
                Dir::Up => Structure::OrgUp,
            };
            let block = self
                .block(summary.topic, inherited)
                .set_link(Link::Summary(dir));
            let covered: f32 = (first..=last)
                .map(|i| span(&blocks[i].bounds, dir) + before[i] + after[i] + gap)
                .sum::<f32>()
                - gap;
            let missing = (span(&block.bounds, dir) - covered).max(0.) / 2.;
            before[first] += missing;
            after[last] += missing;
            summaries.push((first, last, block));
        }

        let mut cursor = 0.;
        let mut extents = Vec::with_capacity(count);
        let mut group: Option<Block> = None;
        for (index, mut block) in blocks.into_iter().enumerate() {
            cursor += before[index];
            let bounds = block.bounds;
            let (dx, dy) = match dir {
                Dir::Right => (-bounds.x, cursor - bounds.y),
                Dir::Left => (-bounds.right(), cursor - bounds.y),
                Dir::Down => (cursor - bounds.x, -bounds.y),
                Dir::Up => (cursor - bounds.x, -bounds.bottom()),
            };
            block.translate(dx, dy);
            cursor += span(&bounds, dir) + after[index] + gap;
            extents.push(block.bounds);
            match &mut group {
                Some(group) => group.absorb(block),
                None => group = Some(block),
            }
        }
        let mut group = group?;
        for boundary in &topic.boundaries {
            if let (Some(first), Some(last)) = (at(boundary.first), at(boundary.last)) {
                let range = Rect::union_all(extents[first..=last].iter().copied())?;
                let framed = range.inflate(BOUNDARY_PAD, BOUNDARY_PAD);
                group.bounds = group.bounds.union(&framed);
            }
        }
        for (first, last, mut summary) in summaries {
            let range = Rect::union_all(extents[first..=last].iter().copied())?;
            let (center, bounds) = (range.center(), summary.bounds);
            let (dx, dy) = match dir {
                Dir::Right => (
                    range.right() + SUMMARY_GAP - bounds.x,
                    center.y - bounds.center().y,
                ),
                Dir::Left => (
                    range.x - SUMMARY_GAP - bounds.right(),
                    center.y - bounds.center().y,
                ),
                Dir::Down => (
                    center.x - bounds.center().x,
                    range.bottom() + SUMMARY_GAP - bounds.y,
                ),
                Dir::Up => (
                    center.x - bounds.center().x,
                    range.y - SUMMARY_GAP - bounds.bottom(),
                ),
            };
            summary.translate(dx, dy);
            group.absorb(summary);
        }
        Some(group)
    }

    /// Children listed below (or above) the topic, shifted right.
    fn indented(&self, id: TopicId, block: &mut Block, dir: Dir) {
        let blocks = self.child_blocks(id, Structure::Tree, Link::Indent(dir));
        let Some(mut group) = self.stack(id, blocks, 0, Dir::Right) else {
            return;
        };
        let dx = block.node.x + TREE_INDENT - group.bounds.x;
        let dy = match dir {
            Dir::Up => block.bounds.y - 18. - group.bounds.bottom(),
            _ => block.node.bottom() + 18. - group.bounds.y,
        };
        group.translate(dx, dy);
        block.absorb(group);
    }

    /// Main topics on a horizontal axis with details alternating up and down.
    fn timeline(&self, id: TopicId, block: &mut Block) {
        let mut row = Vec::new();
        for (index, child) in self.sheet.topic(id).children.iter().enumerate() {
            let own = self.sheet.content(*child).structure;
            let item = if own.is_some() || !self.is_open(*child) {
                self.block(*child, Structure::Tree)
            } else {
                let size = &self.layout.boxes[child];
                let mut item = Block::single(*child, size);
                let dir = if index % 2 == 0 { Dir::Up } else { Dir::Down };
                self.indented(*child, &mut item, dir);
                item
            };
            row.push(item.set_link(Link::Axis));
        }
        let mut x = block.bounds.right() + 50.;
        for mut item in row {
            let dx = x - item.bounds.x;
            let dy = block.node.center().y - item.node.center().y;
            item.translate(dx, dy);
            x = item.bounds.right() + 36.;
            block.absorb(item);
        }
        self.attach_row_summaries(id, block);
    }

    fn fishbone(&self, id: TopicId, block: &mut Block) {
        let spine = block.node.center().y;
        let start = block.bounds.right() + 40.;
        // Where the next bone may begin, above and below the spine.
        let mut free = [start, start];
        for (index, child) in self.sheet.topic(id).children.iter().enumerate() {
            let side = index % 2;
            let mut bone = self.bone(*child, if side == 0 { -1. } else { 1. });
            // Foot of the bone is at x = 0 in the bone's own coordinates.
            let foot = (free[side] - bone.bounds.x).max(free[1 - side] - 60.);
            bone.translate(foot, spine);
            free[side] = bone.bounds.right() + 24.;
            block.absorb(bone);
        }
        self.attach_row_summaries(id, block);
    }

    /// One main topic of a fishbone with its foot at the origin.
    fn bone(&self, id: TopicId, sign: f32) -> Block {
        let size = &self.layout.boxes[&id];
        let mut block = Block::single(id, size).set_link(Link::Bone);
        let ribs = if self.is_open(id) {
            let blocks = self.child_blocks(id, Structure::LogicRight, Link::Rib);
            self.stack(id, blocks, 0, Dir::Right)
        } else {
            None
        };
        let height = ribs.as_ref().map_or(60., |ribs| ribs.bounds.h + 44.);
        // Below the spine the callouts are between the ribs and the topic.
        let callouts = block.bounds.h - block.node.h;
        let height = height + if sign > 0. { callouts } else { 0. };
        block.translate(height * BONE_SLANT, sign * (height + size.height / 2.));
        if let Some(mut ribs) = ribs {
            let middle = sign * height / 2.;
            let dy = middle - ribs.bounds.center().y;
            // Clear the bone at its widest point next to the ribs.
            ribs.translate(height * BONE_SLANT + 26. - ribs.bounds.x, dy);
            block.absorb(ribs);
        }
        block
    }

    /// Summaries of topics on a horizontal axis go underneath everything.
    fn attach_row_summaries(&self, id: TopicId, block: &mut Block) {
        let topic = self.sheet.topic(id);
        let mut bottom = block.bounds.bottom() + SUMMARY_GAP;
        for summary in &topic.summaries {
            let at = |id| topic.children.iter().position(|c| *c == id);
            let (Some(first), Some(last)) = (at(summary.first), at(summary.last)) else {
                continue;
            };
            let covered = &topic.children[first..=last];
            let range = block.placed.iter().filter(|p| covered.contains(&p.id));
            let Some(range) = Rect::union_all(range.map(|p| p.rect)) else {
                continue;
            };
            let mut item = self
                .block(summary.topic, Structure::OrgDown)
                .set_link(Link::Summary(Dir::Down));
            let dx = range.center().x - item.node.center().x;
            item.translate(dx, bottom - item.bounds.y);
            bottom = item.bounds.bottom() + SUMMARY_GAP;
            block.absorb(item);
        }
    }
}

/// The structure a topic really uses. Logic charts keep the direction of the
/// side they are on, otherwise their children would run into the parent.
fn resolve(own: Option<Structure>, inherited: Structure) -> Structure {
    use Structure::{LogicLeft, LogicRight, MindMap};
    match (own, inherited) {
        (Some(MindMap | LogicRight | LogicLeft), LogicLeft) => LogicLeft,
        (Some(MindMap | LogicLeft), LogicRight | Structure::Brace) => LogicRight,
        (Some(own), _) => own,
        (None, inherited) => inherited,
    }
}
