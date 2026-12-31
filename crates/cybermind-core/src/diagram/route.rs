//! The way of connectors from shape to shape.

use std::collections::HashMap;

use super::layers::spread;
use super::layout::{Bends, LOOP, label_size};
use super::{Mark, Route as Course};
use crate::geometry::{Point, Rect, pt};
use crate::layout::{Dir, Layout};
use crate::model::{Relationship, Shape, Sheet, TopicId};
use crate::scene::{Segment, bezier, rounded_elbow};
use crate::shapes::port;

/// Between lines that meet the same side of a shape.
const PORT_GAP: f32 = 16.;
/// Between the bend of a line and the lane below it.
const GATE: f32 = 6.;
/// Length of an arrowhead, and radius of a circle at the end of a line.
pub(super) const ARROW: f32 = 10.;
pub(super) const RING: f32 = 4.5;
pub(super) const TRIANGLE: f32 = 13.;
pub(super) const DIAMOND: f32 = 17.;
/// Of the marks in database diagrams, which are drawn on a straight piece.
pub(super) const FOOT: f32 = 22.;

/// How a connector was laid out. Shapes that glide or are dragged take it
/// along.
#[derive(Clone, Debug, Default)]
pub struct Route {
    from: Rect,
    to: Rect,
    /// Sides where it leaves and arrives, and how far from their middles.
    sides: Option<(Dir, Dir)>,
    shifts: (f32, f32),
    points: Vec<Point>,
    label: Option<Point>,
    /// Where the label goes when it has no place of its own.
    at: f32,
    /// For connectors that lead back to their shape.
    round: Option<usize>,
    /// How far above its shapes the line has to be straight, because it goes
    /// through the titles of their lanes there.
    gates: (Option<f32>, Option<f32>),
}

/// A connector ready to be painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub segments: Vec<Segment>,
    /// The tips, with the direction in which the line arrives there.
    pub start: (Point, Point),
    pub end: (Point, Point),
    pub label: Point,
}

impl Dir {
    /// Away from a shape on this side.
    fn vector(self) -> Point {
        match self {
            Dir::Right => pt(1., 0.),
            Dir::Left => pt(-1., 0.),
            Dir::Down => pt(0., 1.),
            Dir::Up => pt(0., -1.),
        }
    }
}

pub(super) fn routes(
    sheet: &Sheet,
    layout: &Layout,
    flow: Dir,
    bends: Vec<Option<Bends>>,
) -> Vec<Route> {
    let rect = |id: TopicId| layout.nodes.get(&id).map(|node| node.rect);
    let mut rounds: HashMap<TopicId, usize> = HashMap::new();
    let mut between: HashMap<(TopicId, TopicId), Vec<usize>> = HashMap::new();
    let mut routes = Vec::new();
    for (index, (line, bends)) in sheet.relationships.iter().zip(bends).enumerate() {
        let (Some(from), Some(to)) = (rect(line.from), rect(line.to)) else {
            routes.push(Route::default());
            continue;
        };
        let mut route = Route {
            from,
            to,
            at: 0.5,
            ..Route::default()
        };
        if line.from == line.to {
            let number = rounds.entry(line.from).or_default();
            route.round = Some(*number);
            *number += 1;
            let side = if flow.is_horizontal() {
                Dir::Down
            } else {
                Dir::Right
            };
            route.sides = Some((side, side));
        } else if let Some((points, label)) = bends {
            let ahead = progress(from.center(), to.center(), flow) >= 0.;
            let side = if ahead { flow } else { flow.opposite() };
            route.sides = Some((side, side.opposite()));
            route.points = points;
            route.label = label;
        } else {
            let side = facing(from, to, flow);
            route.sides = Some((side, side.opposite()));
            let pair = (line.from.min(line.to), line.from.max(line.to));
            between.entry(pair).or_default().push(index);
        }
        routes.push(route);
    }
    // Labels of lines between the same shapes must not cover each other.
    for indices in between.values() {
        let count = indices.len() as f32;
        for (n, index) in indices.iter().enumerate() {
            let along = (n as f32 + 1.) / (count + 1.);
            let turned = sheet.relationships[*index].from > sheet.relationships[*index].to;
            routes[*index].at = if turned { 1. - along } else { along };
        }
    }
    for (route, line) in routes.iter_mut().zip(&sheet.relationships) {
        route.gates = (
            gate(sheet, layout, line.from, line.to),
            gate(sheet, layout, line.to, line.from),
        );
    }
    share_sides(sheet, &mut routes);
    routes
}

/// How far above a shape its lane begins, for lines from outside of the lane.
fn gate(sheet: &Sheet, layout: &Layout, inside: TopicId, outside: TopicId) -> Option<f32> {
    let lane = sheet
        .ancestors(inside)
        .into_iter()
        .find(|id| sheet.is_lane(*id))?;
    if sheet.is_ancestor(lane, outside) {
        return None;
    }
    let top = |id: TopicId| layout.nodes.get(&id).map(|node| node.rect.y);
    Some(top(inside)? - top(lane)? + GATE)
}

fn progress(from: Point, to: Point, flow: Dir) -> f32 {
    let v = flow.vector();
    (to.x - from.x) * v.x + (to.y - from.y) * v.y
}

/// The side of `from` that a direct line to `to` leaves from. The direction of
/// the diagram is preferred if there is room for it.
fn facing(from: Rect, to: Rect, flow: Dir) -> Dir {
    let gap_x = (to.x - from.right()).max(from.x - to.right());
    let gap_y = (to.y - from.bottom()).max(from.y - to.bottom());
    let (along, across) = if flow.is_horizontal() {
        (gap_x, gap_y)
    } else {
        (gap_y, gap_x)
    };
    let with_flow = along >= 24. || along >= across;
    let (from, to) = (from.center(), to.center());
    match with_flow == flow.is_horizontal() {
        true if to.x >= from.x => Dir::Right,
        true => Dir::Left,
        false if to.y >= from.y => Dir::Down,
        false => Dir::Up,
    }
}

/// An end of a line on the side of a shape.
struct Port {
    line: usize,
    starts: bool,
    /// Where it would like to be, from the middle of the side.
    wish: f32,
}

/// Spreads lines that meet the same side of a shape. A line that goes straight
/// on stays in the middle.
fn share_sides(sheet: &Sheet, routes: &mut [Route]) {
    let mut sides: HashMap<(TopicId, usize), Vec<Port>> = HashMap::new();
    for (index, (route, line)) in routes.iter().zip(&sheet.relationships).enumerate() {
        let Some((leave, arrive)) = route.sides.filter(|_| route.round.is_none()) else {
            continue;
        };
        let next = route.points.first().copied().unwrap_or(route.to.center());
        let last = route.points.last().copied().unwrap_or(route.from.center());
        for (id, side, rect, near, starts) in [
            (line.from, leave, route.from, next, true),
            (line.to, arrive, route.to, last, false),
        ] {
            let center = rect.center();
            let wish = if side.is_horizontal() {
                near.y - center.y
            } else {
                near.x - center.x
            };
            let all = sides.entry((id, side as usize)).or_default();
            all.push(Port {
                line: index,
                starts,
                wish,
            });
        }
    }
    for lines in sides.values_mut().filter(|lines| lines.len() > 1) {
        lines.sort_by(|a, b| a.wish.total_cmp(&b.wish).then(a.line.cmp(&b.line)));
        let route = &routes[lines[0].line];
        let Some((leave, arrive)) = route.sides else {
            continue;
        };
        let (rect, side) = if lines[0].starts {
            (route.from, leave)
        } else {
            (route.to, arrive)
        };
        let length = if side.is_horizontal() { rect.h } else { rect.w };
        let most = length * 0.34;
        let gap = PORT_GAP.min(most * 2. / (lines.len() - 1) as f32);
        let wanted = lines.iter().map(|port| (port.wish.clamp(-most, most), 1.));
        let wanted: Vec<(f32, f32)> = wanted.collect();
        let places = spread(&wanted, &vec![gap; lines.len() - 1]);
        for (port, at) in lines.iter().zip(places) {
            let shifts = &mut routes[port.line].shifts;
            let shift = if port.starts {
                &mut shifts.0
            } else {
                &mut shifts.1
            };
            *shift = at.clamp(-length * 0.45, length * 0.45);
        }
    }
}

impl Route {
    /// The line between two shapes where they are now.
    fn draw(&self, line: &Relationship, from: (Rect, Shape), to: (Rect, Shape)) -> Option<Drawn> {
        let (leave, arrive) = self.sides?;
        if let Some(number) = self.round {
            return Some(self.draw_loop(line, from, leave, number));
        }
        let start = port(from.1, from.0, leave, self.shifts.0);
        let end = port(to.1, to.0, arrive, self.shifts.1);
        let moved = |old: Rect, new: Rect| {
            let (old, new) = (old.center(), new.center());
            pt(new.x - old.x, new.y - old.y)
        };
        let (first, last) = (moved(self.from, from.0), moved(self.to, to.0));
        let count = self.points.len() as f32 + 1.;
        let bends = self.points.iter().enumerate().map(|(n, point)| {
            let by = first.lerp(last, (n as f32 + 1.) / count);
            point.offset(by.x, by.y)
        });
        // Marks need their own room at the ends of the line.
        let from_mark = leave.vector().scaled(mark_length(line.style.start));
        let to_mark = arrive.vector().scaled(mark_length(line.style.end));
        let mut points = vec![start.offset(from_mark.x, from_mark.y)];
        points.extend(bends);
        points.push(end.offset(to_mark.x, to_mark.y));
        self.pass_titles(&mut points, (leave, from.0), (arrive, to.0));

        let horizontal = leave.is_horizontal();
        let segments = match line.style.route {
            Course::Curved => curve(&points, horizontal),
            Course::Straight => straight(&points),
            Course::Elbow => elbow(&points, horizontal),
        };
        let label = match self.label {
            Some(label) => {
                let by = first.lerp(last, 0.5);
                label.offset(by.x, by.y)
            }
            None => point_along(&segments, self.at),
        };
        let mut directions = (leave.opposite().vector(), arrive.opposite().vector());
        if line.style.route == Course::Straight {
            let count = points.len();
            directions = (
                direction(points[1], points[0], directions.0),
                direction(points[count - 2], points[count - 1], directions.1),
            );
        }
        Some(Drawn {
            segments,
            start: (start, directions.0),
            end: (end, directions.1),
            label,
        })
    }

    /// Lets a line that comes into a lane from above bend before the title of
    /// the lane, not in it.
    fn pass_titles(&self, points: &mut Vec<Point>, from: (Dir, Rect), to: (Dir, Rect)) {
        let above = |(side, rect): (Dir, Rect), gate: Option<f32>| {
            gate.filter(|_| side == Dir::Up).map(|gate| rect.y - gate)
        };
        if let Some(y) = above(to, self.gates.1)
            && points[points.len() - 2].y < y
        {
            let x = points[points.len() - 1].x;
            points.insert(points.len() - 1, pt(x, y));
        }
        if let Some(y) = above(from, self.gates.0)
            && points[1].y < y
        {
            points.insert(1, pt(points[0].x, y));
        }
    }

    fn draw_loop(
        &self,
        line: &Relationship,
        (rect, shape): (Rect, Shape),
        side: Dir,
        number: usize,
    ) -> Drawn {
        let shift = if side.is_horizontal() { rect.h } else { rect.w } * 0.2;
        let (start, end) = (
            port(shape, rect, side, -shift),
            port(shape, rect, side, shift),
        );
        let away = LOOP * (1. + number as f32 * 0.7) / 0.75;
        let out = side.vector();
        let beside = |p: Point, by: f32| p.offset(out.x * by, out.y * by);
        // Both ends on a line that touches the shape no more.
        let reach = |p: Point| {
            let (far, own) = if side.is_horizontal() {
                (rect.right(), p.x)
            } else {
                (rect.bottom(), p.y)
            };
            (far - own).max(0.) + away
        };
        let first = beside(start, mark_length(line.style.start));
        let last = beside(end, mark_length(line.style.end));
        let curve = [
            first,
            beside(start, reach(start)),
            beside(end, reach(end)),
            last,
        ];
        let half = label_size(&line.title).map_or((0., 0.), |(w, h)| (w / 2., h / 2.));
        let middle = bezier(&curve, 0.5);
        let label = middle.offset(out.x * (half.0 + 4.), out.y * (half.1 + 4.));
        let arrival = side.opposite().vector();
        Drawn {
            segments: vec![
                Segment::Move(curve[0]),
                Segment::Cubic(curve[1], curve[2], curve[3]),
            ],
            start: (start, arrival),
            end: (end, arrival),
            label,
        }
    }
}

impl Point {
    fn scaled(self, by: f32) -> Point {
        pt(self.x * by, self.y * by)
    }
}

fn direction(from: Point, to: Point, otherwise: Point) -> Point {
    let length = from.distance(to);
    if length < 0.5 {
        return otherwise;
    }
    pt((to.x - from.x) / length, (to.y - from.y) / length)
}

fn mark_length(mark: Mark) -> f32 {
    match mark {
        Mark::None => 0.,
        Mark::Arrow => ARROW * 0.8,
        Mark::Circle => RING * 2.,
        Mark::Cross => RING,
        Mark::Triangle => TRIANGLE,
        Mark::Diamond | Mark::HollowDiamond => DIAMOND,
        Mark::One | Mark::ZeroOrOne | Mark::OneOrMore | Mark::ZeroOrMore => FOOT,
    }
}

/// Leaves and arrives in the direction of the flow at every point.
fn curve(points: &[Point], horizontal: bool) -> Vec<Segment> {
    let mut segments = vec![Segment::Move(points[0])];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let middle = a.lerp(b, 0.5);
        let across = if horizontal { b.y - a.y } else { b.x - a.x };
        if across.abs() < 3. {
            segments.push(Segment::Line(b));
        } else if horizontal {
            segments.push(Segment::Cubic(pt(middle.x, a.y), pt(middle.x, b.y), b));
        } else {
            segments.push(Segment::Cubic(pt(a.x, middle.y), pt(b.x, middle.y), b));
        }
    }
    segments
}

fn straight(points: &[Point]) -> Vec<Segment> {
    let mut segments = vec![Segment::Move(points[0])];
    segments.extend(points[1..].iter().map(|p| Segment::Line(*p)));
    segments
}

fn elbow(points: &[Point], horizontal: bool) -> Vec<Segment> {
    let mut corners = vec![points[0]];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let middle = a.lerp(b, 0.5);
        let across = if horizontal { b.y - a.y } else { b.x - a.x };
        if across.abs() >= 1. {
            corners.extend(match horizontal {
                true => [pt(middle.x, a.y), pt(middle.x, b.y)],
                false => [pt(a.x, middle.y), pt(b.x, middle.y)],
            });
        }
        corners.push(b);
    }
    corners.dedup_by(|a, b| a.distance(*b) < 0.5);
    if corners.len() == 1 {
        corners.push(points[points.len() - 1]);
    }
    rounded_elbow(&corners, 8.)
}

/// Points close together on a line, for measuring and for clicks.
fn samples(segments: &[Segment]) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for segment in segments {
        let at = points.last().copied().unwrap_or_default();
        match *segment {
            Segment::Move(p) => points.push(p),
            Segment::Line(p) => {
                points.extend((1..=8).map(|i| at.lerp(p, i as f32 / 8.)));
            }
            Segment::Cubic(a, b, c) => {
                let curve = [at, a, b, c];
                points.extend((1..=16).map(|i| bezier(&curve, i as f32 / 16.)));
            }
            Segment::Close => {}
        }
    }
    points
}

/// The point after a part `t` of the length of a line.
fn point_along(segments: &[Segment], t: f32) -> Point {
    let points = samples(segments);
    let length = |pair: &[Point]| pair[0].distance(pair[1]);
    let mut left = points.windows(2).map(length).sum::<f32>() * t;
    for pair in points.windows(2) {
        let step = length(pair);
        if step >= left && step > 0. {
            return pair[0].lerp(pair[1], left / step);
        }
        left -= step;
    }
    points.last().copied().unwrap_or_default()
}

/// Distance from `p` to the part of a line between `a` and `b`.
fn distance_to(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0. {
        ((p.x - a.x) * dx + (p.y - a.y) * dy) / length
    } else {
        0.
    };
    p.distance(a.lerp(b, t.clamp(0., 1.)))
}

impl Layout {
    /// Connector number `index` between its shapes where they are now.
    pub fn connector(&self, sheet: &Sheet, index: usize) -> Option<Drawn> {
        let line = sheet.relationships.get(index)?;
        let end = |id: TopicId| Some((self.nodes.get(&id)?.rect, self.boxes.get(&id)?.shape));
        let route = self.paths.get(index)?;
        route.draw(line, end(line.from)?, end(line.to)?)
    }

    /// The connector of a diagram at a point, on its line or its label.
    pub fn connector_at(&self, sheet: &Sheet, point: Point, reach: f32) -> Option<usize> {
        let hit = |index: &usize| {
            let Some(drawn) = self.connector(sheet, *index) else {
                return false;
            };
            let label = label_size(&sheet.relationships[*index].title);
            let label = label.map(|(w, h)| Rect::centered(drawn.label, w, h));
            let points = samples(&drawn.segments);
            label.is_some_and(|label| label.contains(point))
                || points
                    .windows(2)
                    .any(|pair| distance_to(point, pair[0], pair[1]) < reach)
        };
        // Those drawn last are on top.
        (0..self.paths.len()).rev().find(hit)
    }
}
