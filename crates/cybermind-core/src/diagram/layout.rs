//! Places the shapes of a diagram. Every group is laid out by itself, from the
//! inside out, and is one item in the layout of the group around it. Lanes are
//! the exception: their members are laid out together, so that a flow can go
//! from lane to lane.

use std::collections::HashMap;

use super::layers::{self, Band, Edge, Item, Spot};
use super::{Kind, route, sequence};
use crate::color::Color;
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::layout::{Dir, Layout, Link, Node};
use crate::model::{Shape, Sheet, TopicId};
use crate::theme::{Level, Theme};
use crate::topic_box::TopicBox;

/// Between a group and what is in it.
const PAD: f32 = 18.;
const FONT_SIZE: f32 = 14.;
/// Left free between shapes placed by hand and others.
const CLEARANCE: f32 = 14.;
/// Of a connector that leads back to its shape.
pub(super) const LOOP: f32 = 34.;

pub(crate) fn compute(sheet: &Sheet, theme: &Theme) -> Layout {
    if sheet.is_sequence() {
        return sequence::layout::compute(sheet, theme);
    }
    let mut arranger = Arranger {
        sheet,
        flow: sheet.diagram.unwrap_or_default().direction.dir(),
        layout: measured(sheet, theme),
        lines: Lines::new(sheet),
    };
    let mut block = arranger.level(sheet.root);
    // The oldest shape does not move when others are added or go into groups.
    let shapes = block.shapes.iter().filter(|(id, _)| !sheet.is_group(*id));
    if let Some((_, first)) = shapes.min_by_key(|(id, _)| *id) {
        let center = first.center();
        block.translate(-center.x, -center.y);
    }
    let bends = block.bends;
    let automatic: HashMap<TopicId, Rect> = block.shapes.into_iter().collect();
    let mut rects = automatic.clone();
    let by_hand = sheet
        .topics
        .values()
        .filter_map(|topic| Some((topic.id, topic.position?)));
    let by_hand: HashMap<TopicId, (f32, f32)> =
        by_hand.filter(|(id, _)| rects.contains_key(id)).collect();
    if !by_hand.is_empty() {
        arranger.respect(&by_hand, &mut rects);
    }
    arranger.frames(sheet.root, &mut rects);
    for (id, node) in &mut arranger.layout.nodes {
        node.rect = rects.get(id).copied().unwrap_or_default();
    }
    let ends = |id: TopicId| Some((automatic.get(&id)?.center(), rects.get(&id)?.center()));
    let stayed = |id: TopicId| ends(id).is_none_or(|(a, b)| a.distance(b) < 0.5);
    let bends = sheet.relationships.iter().enumerate().map(|(index, line)| {
        let bend = bends.get(&index).cloned();
        bend.filter(|_| stayed(line.from) && stayed(line.to))
    });
    let bends: Vec<_> = bends.collect();
    arranger.layout.paths = route::routes(sheet, &arranger.layout, arranger.flow, bends);
    arranger.layout
}

/// Every shape with its size and colour, but not yet at its place.
pub(super) fn measured(sheet: &Sheet, theme: &Theme) -> Layout {
    let mut layout = Layout::default();
    let diagram = sheet.diagram.unwrap_or_default();
    let across = diagram.direction.dir().is_horizontal();
    let mut open: Vec<(TopicId, usize)> = vec![(sheet.root, 0)];
    while let Some((id, depth)) = open.pop() {
        let topic = sheet.topic(id);
        open.extend(topic.children.iter().rev().map(|child| (*child, depth + 1)));
        if id == sheet.root {
            continue;
        }
        let group = sheet.is_group(id);
        let shape = sheet.shape_of(id);
        let is_step = topic.content.part.is_some();
        let level = Level {
            shape,
            paint: theme.level(1).paint,
            font_size: if group || is_step { 13. } else { FONT_SIZE },
            bold: group,
        };
        let mut measured = TopicBox::of_shape(&topic.content, &level, group, diagram.kind);
        // Across the flow.
        if shape == Shape::Bar && across && topic.content.style.size.is_none() {
            std::mem::swap(&mut measured.width, &mut measured.height);
        }
        measured.shape = shape;
        layout.boxes.insert(id, measured);
        layout.order.push(id);
        let node = Node {
            id,
            parent: topic.parent.filter(|parent| *parent != sheet.root),
            rect: Rect::default(),
            depth: depth - 1,
            color: topic.content.style.branch.unwrap_or(color(theme, shape)),
            link: Link::None,
            grow: Dir::Right,
            hidden: 0,
        };
        layout.nodes.insert(id, node);
    }
    layout
}

/// Steps with the same meaning have the same colour.
pub(super) fn color(theme: &Theme, shape: Shape) -> Color {
    let index = match shape {
        Shape::Diamond | Shape::Hexagon => 1,
        Shape::Pill | Shape::Circle | Shape::DoubleCircle => 2,
        Shape::Cylinder | Shape::Document => 3,
        Shape::Parallelogram | Shape::ParallelogramBack => 4,
        Shape::Note | Shape::Flag => 5,
        Shape::Start | Shape::End | Shape::Bar => return theme.text.mix(theme.background, 0.15),
        Shape::Frame | Shape::Lane => return theme.text.mix(theme.background, 0.45),
        _ => 0,
    };
    theme.branches[index % theme.branches.len()]
}

/// Size of the label of a connector.
pub(super) fn label_size(title: &str) -> Option<(f32, f32)> {
    let title = title.trim();
    (!title.is_empty()).then(|| (font::width(title, 12., false) + 14., 20.))
}

/// A connector as seen from the group in which its two ends part.
struct Line {
    index: usize,
    from: TopicId,
    to: TopicId,
}

struct Lines {
    by_group: HashMap<TopicId, Vec<Line>>,
    /// Labels of connectors from a shape to itself.
    loops: HashMap<TopicId, f32>,
}

impl Lines {
    fn new(sheet: &Sheet) -> Lines {
        let mut lines = Lines {
            by_group: HashMap::new(),
            loops: HashMap::new(),
        };
        // From the outermost group to the shape. Lanes do not count.
        let path = |id: TopicId| -> Option<Vec<TopicId>> {
            let mut path = sheet.ancestors(id);
            path.insert(0, id);
            path.reverse();
            let is_shape = path.last().is_none_or(|id| !sheet.is_lane(*id));
            path.retain(|id| !sheet.is_lane(*id));
            is_shape.then_some(path)
        };
        for (index, line) in sheet.relationships.iter().enumerate() {
            if line.from == line.to {
                let width = LOOP + label_size(&line.title).map_or(0., |(w, _)| w);
                let widest = lines.loops.entry(line.from).or_default();
                *widest = widest.max(width);
                continue;
            }
            let (Some(from), Some(to)) = (path(line.from), path(line.to)) else {
                continue;
            };
            let part = from.iter().zip(&to).position(|(a, b)| a != b);
            // Without it, one is in the other.
            if let Some(part) = part {
                let line = Line {
                    index,
                    from: from[part],
                    to: to[part],
                };
                lines.by_group.entry(from[part - 1]).or_default().push(line);
            }
        }
        lines
    }
}

/// Bends of a connector and the middle of its label.
pub(super) type Bends = (Vec<Point>, Option<Point>);

/// Shapes with fixed distances.
#[derive(Default)]
struct Block {
    shapes: Vec<(TopicId, Rect)>,
    bends: HashMap<usize, Bends>,
    bounds: Rect,
}

impl Block {
    fn translate(&mut self, dx: f32, dy: f32) {
        for (_, rect) in &mut self.shapes {
            *rect = rect.translate(dx, dy);
        }
        for (points, label) in self.bends.values_mut() {
            for point in points.iter_mut().chain(label) {
                *point = point.offset(dx, dy);
            }
        }
        self.bounds = self.bounds.translate(dx, dy);
    }
}

struct Arranger<'a> {
    sheet: &'a Sheet,
    flow: Dir,
    layout: Layout,
    lines: Lines,
}

impl Arranger<'_> {
    /// The members of a group, without the group itself.
    fn level(&self, group: TopicId) -> Block {
        let mut lanes = Vec::new();
        let mut members: Vec<(TopicId, usize)> = Vec::new();
        for child in &self.sheet.topic(group).children {
            if self.sheet.is_lane(*child) {
                let own = self.sheet.topic(*child).children.iter();
                members.extend(own.map(|id| (*id, lanes.len())));
                lanes.push(*child);
            }
        }
        for child in &self.sheet.topic(group).children {
            if !self.sheet.is_lane(*child) {
                members.push((*child, lanes.len()));
            }
        }
        let blocks: Vec<Block> = members.iter().map(|(id, _)| self.block(*id)).collect();
        let items = members.iter().zip(&blocks).map(|((_, band), block)| Item {
            size: self.spot(block.bounds.w, block.bounds.h),
            band: *band,
        });
        let mut items: Vec<Item> = items.collect();
        let numbers = members.iter().enumerate();
        let numbers: HashMap<TopicId, usize> = numbers.map(|(n, (id, _))| (*id, n)).collect();
        let (lines, edges) = self.edges(group, &numbers);
        let bands: Vec<Band> = lanes
            .iter()
            .map(|lane| self.band(*lane))
            // For what is in no lane.
            .chain([Band {
                before: if lanes.is_empty() { 0. } else { PAD * 2. },
                ..Band::default()
            }])
            .collect();
        let mut arranged = layers::arrange(&items, &edges, &bands);
        if self.make_room_for_titles(&lanes, &mut items, &arranged.items) {
            arranged = layers::arrange(&items, &edges, &bands);
        }

        let mut all = Block::default();
        for (mut block, spot) in blocks.into_iter().zip(&arranged.items) {
            let (center, now) = (self.point(*spot), block.bounds.center());
            block.translate(center.x - now.x, center.y - now.y);
            all.shapes.append(&mut block.shapes);
            all.bends.extend(block.bends);
        }
        for (index, (path, middle)) in lines.into_iter().zip(arranged.paths) {
            let points = path.into_iter().map(|spot| self.point(spot)).collect();
            all.bends
                .insert(index, (points, middle.map(|spot| self.point(spot))));
        }
        // An empty lane has only its place among the others.
        for (lane, (start, end)) in lanes.iter().zip(&arranged.bands) {
            let first = arranged.items.first().map_or(0., |spot| spot.along);
            let center = self.point(Spot {
                along: first,
                across: (start + end) / 2.,
            });
            let (w, h) = self.size(Spot {
                along: 1.,
                across: end - start,
            });
            all.shapes.push((*lane, Rect::centered(center, w, h)));
        }
        let mut rects: HashMap<TopicId, Rect> = all.shapes.iter().copied().collect();
        self.frames(group, &mut rects);
        for (id, rect) in &mut all.shapes {
            *rect = rects[id];
        }
        let areas = all.shapes.iter().map(|(id, rect)| self.area(*id, *rect));
        let bends = all.bends.values().flat_map(|(points, label)| {
            let points = points.iter().chain(label);
            points.map(|p| Rect::centered(*p, 0., 0.))
        });
        all.bounds = Rect::union_all(areas.chain(bends)).unwrap_or_default();
        all
    }

    /// The titles of lanes are above their first shapes. What is in no lane can
    /// be further up, and its lines need room to bend before the titles.
    fn make_room_for_titles(&self, lanes: &[TopicId], items: &mut [Item], spots: &[Spot]) -> bool {
        if self.flow != Dir::Down {
            return false;
        }
        let in_lane = |item: &Item| item.band < lanes.len();
        let all = items.iter().zip(spots);
        let inside = all.clone().filter(|(item, _)| in_lane(item));
        let first = inside
            .map(|(_, spot)| spot.along)
            .fold(f32::INFINITY, f32::min);
        let mut outside = all.filter(|(item, _)| !in_lane(item));
        if !outside.any(|(_, spot)| spot.along < first - 1.) {
            return false;
        }
        let heights = lanes.iter().map(|lane| self.layout.boxes[lane].height);
        let room = heights.fold(0., f32::max) + PAD;
        for (item, spot) in items.iter_mut().zip(spots) {
            if item.band < lanes.len() && spot.along < first + 1. {
                item.size.along += room * 2.;
            }
        }
        true
    }

    /// Connectors between the members of a group.
    fn edges(&self, group: TopicId, numbers: &HashMap<TopicId, usize>) -> (Vec<usize>, Vec<Edge>) {
        let lines = self
            .lines
            .by_group
            .get(&group)
            .map_or(&[][..], Vec::as_slice);
        let known = lines.iter().filter_map(|line| {
            Some((
                line.index,
                *numbers.get(&line.from)?,
                *numbers.get(&line.to)?,
            ))
        });
        let known: Vec<(usize, usize, usize)> = known.collect();
        let pairs: Vec<(usize, usize)> = known.iter().map(|(_, a, b)| (*a, *b)).collect();
        let repeated = layers::repeated(&pairs);
        let is_entity = self.sheet.diagram.unwrap_or_default().kind == Kind::Entity;
        let edges = known.iter().enumerate().map(|(n, (index, from, to))| {
            let label = label_size(&self.sheet.relationships[*index].title);
            // Lines between the same shapes get different ways.
            // The marks of databases need more room.
            let apart = is_entity || repeated.contains(&n);
            let apart = apart.then_some((8., 8.));
            Edge {
                from: *from,
                to: *to,
                middle: label.or(apart).map(|(w, h)| self.spot(w, h)),
            }
        });
        let edges = edges.collect();
        (known.into_iter().map(|(index, ..)| index).collect(), edges)
    }

    /// One shape, or a group with its members.
    fn block(&self, id: TopicId) -> Block {
        if !self.sheet.topic(id).children.is_empty() {
            let mut block = self.level(id);
            let mut rects: HashMap<TopicId, Rect> = block.shapes.iter().copied().collect();
            let rect = self.frame(id, &mut rects);
            // Before its members, as in the order of the layout.
            block.shapes.insert(0, (id, rect));
            block.bounds = block.bounds.union(&self.area(id, rect));
            return block;
        }
        let measured = &self.layout.boxes[&id];
        let (w, h) = if self.sheet.is_group(id) {
            (measured.width.max(120.), measured.height + 50.)
        } else {
            (measured.width, measured.height)
        };
        let rect = Rect::centered(Point::default(), w, h);
        let mut bounds = measured.area(rect);
        if let Some(room) = self.lines.loops.get(&id) {
            bounds = match self.flow.is_horizontal() {
                true => bounds.inflate(0., LOOP),
                false => bounds.inflate(*room, 0.),
            };
        }
        Block {
            shapes: vec![(id, rect)],
            bends: HashMap::new(),
            bounds,
        }
    }

    fn area(&self, id: TopicId, rect: Rect) -> Rect {
        self.layout.boxes[&id].area(rect)
    }

    fn band(&self, lane: TopicId) -> Band {
        let title = &self.layout.boxes[&lane];
        if self.flow.is_horizontal() {
            Band {
                least: 40.,
                before: title.height + PAD / 2.,
                after: PAD,
            }
        } else {
            Band {
                least: (title.width - PAD * 2.).max(100.),
                before: PAD,
                after: PAD,
            }
        }
    }

    // ---- borders of groups ---------------------------------------------

    /// Fits all groups below `group` to their members.
    fn frames(&self, group: TopicId, rects: &mut HashMap<TopicId, Rect>) {
        let children = &self.sheet.topic(group).children;
        for child in children {
            if !self.sheet.topic(*child).children.is_empty() {
                self.frame(*child, rects);
            }
        }
        let lanes: Vec<TopicId> = children
            .iter()
            .copied()
            .filter(|id| self.sheet.is_lane(*id))
            .collect();
        if !lanes.is_empty() {
            self.line_up(&lanes, rects);
        }
    }

    fn frame(&self, id: TopicId, rects: &mut HashMap<TopicId, Rect>) -> Rect {
        self.frames(id, rects);
        let members = self.sheet.topic(id).children.iter();
        let areas = members.filter_map(|child| Some(self.area(*child, *rects.get(child)?)));
        let inside = Rect::union_all(areas).unwrap_or_default();
        let title = &self.layout.boxes[&id];
        let missing = (title.width - inside.w - PAD * 2.).max(0.);
        let frame = inside.inflate(PAD + missing / 2., PAD);
        let top = title.height - PAD / 2.;
        let frame = Rect::new(frame.x, frame.y - top, frame.w, frame.h + top);
        rects.insert(id, frame);
        frame
    }

    /// Gives lanes the same length and puts them side by side. Lanes that
    /// would lie on each other move on with everything in them.
    fn line_up(&self, lanes: &[TopicId], rects: &mut HashMap<TopicId, Rect>) {
        let filled = |id: &&TopicId| !self.sheet.topic(**id).children.is_empty();
        let used = lanes.iter().filter(filled).filter_map(|id| rects.get(id));
        let all = Rect::union_all(used.copied()).or_else(|| {
            let first = rects.get(&lanes[0])?;
            let (w, h) = (first.w.max(140.), first.h.max(140.));
            Some(Rect::centered(first.center(), w, h))
        });
        let Some(all) = all else { return };
        let rows = self.flow.is_horizontal();
        // Where the members of each lane begin and end.
        let mut spans: Vec<(f32, f32)> = Vec::new();
        for lane in lanes {
            let own = rects[lane];
            let (start, length) = if rows { (own.y, own.h) } else { (own.x, own.w) };
            let least = spans.last().map_or(start, |(_, end)| *end);
            let by = (least - start).max(0.);
            for id in self.sheet.subtree(*lane).into_iter().skip(1) {
                if let Some(rect) = rects.get_mut(&id).filter(|_| by > 0.) {
                    let (dx, dy) = if rows { (0., by) } else { (by, 0.) };
                    *rect = rect.translate(dx, dy);
                }
            }
            spans.push((start + by, start + by + length));
        }
        // Borders are in the middle of what is left between them.
        for index in 1..spans.len() {
            let border = (spans[index - 1].1 + spans[index].0) / 2.;
            spans[index - 1].1 = border;
            spans[index].0 = border;
        }
        for (lane, (start, end)) in lanes.iter().zip(spans) {
            let rect = if rows {
                Rect::new(all.x, start, all.w, end - start)
            } else {
                Rect::new(start, all.y, end - start, all.h)
            };
            rects.insert(*lane, rect);
        }
    }

    // ---- shapes placed by hand -----------------------------------------

    /// Puts shapes where the user wants them and moves others out of the way.
    fn respect(&self, by_hand: &HashMap<TopicId, (f32, f32)>, rects: &mut HashMap<TopicId, Rect>) {
        let mut taken: Vec<Rect> = Vec::new();
        for id in &self.layout.order {
            if let (Some((x, y)), Some(rect)) = (by_hand.get(id), rects.get_mut(id)) {
                *rect = Rect::centered(pt(*x, *y), rect.w, rect.h);
                taken.push(*rect);
            }
        }
        let mut others: Vec<TopicId> = self
            .layout
            .order
            .iter()
            .copied()
            .filter(|id| !by_hand.contains_key(id) && !self.sheet.is_group(*id))
            .collect();
        // Those that come first in the flow stay where they are.
        let along = |rect: &Rect| self.spot(rect.center().x, rect.center().y).along * self.sign();
        others.sort_by(|a, b| along(&rects[a]).total_cmp(&along(&rects[b])));
        for id in others {
            let mut rect = rects[&id];
            // Each step goes past one of them, so this ends.
            while let Some(other) = taken
                .iter()
                .find(|other| rect.inflate(CLEARANCE, CLEARANCE).intersects(other))
            {
                rect = self.behind(rect, other);
            }
            rects.insert(id, rect);
            taken.push(rect);
        }
    }

    /// `rect` moved along the flow until it is past `other`.
    fn behind(&self, rect: Rect, other: &Rect) -> Rect {
        let gap = CLEARANCE + 0.5;
        match self.flow {
            Dir::Down => Rect {
                y: other.bottom() + gap,
                ..rect
            },
            Dir::Up => Rect {
                y: other.y - gap - rect.h,
                ..rect
            },
            Dir::Right => Rect {
                x: other.right() + gap,
                ..rect
            },
            Dir::Left => Rect {
                x: other.x - gap - rect.w,
                ..rect
            },
        }
    }

    // ---- directions ----------------------------------------------------

    fn sign(&self) -> f32 {
        if matches!(self.flow, Dir::Up | Dir::Left) {
            -1.
        } else {
            1.
        }
    }

    fn spot(&self, x: f32, y: f32) -> Spot {
        if self.flow.is_horizontal() {
            Spot {
                along: x,
                across: y,
            }
        } else {
            Spot {
                along: y,
                across: x,
            }
        }
    }

    fn size(&self, spot: Spot) -> (f32, f32) {
        if self.flow.is_horizontal() {
            (spot.along, spot.across)
        } else {
            (spot.across, spot.along)
        }
    }

    fn point(&self, spot: Spot) -> Point {
        let along = spot.along * self.sign();
        let (x, y) = self.size(Spot { along, ..spot });
        pt(x, y)
    }
}
