//! The way of relationships between the topics of a map.

use super::Layout;
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::model::{Relationship, Sheet};
use crate::scene::{bezier, relationship_curve};

/// How much further out each next try goes.
const STEP: f32 = 24.;
const TRIES: usize = 14;
/// Between a line and a topic that it passes.
const CLEARANCE: f32 = 5.;

/// Area of the title around the middle of a line.
pub fn title_area(title: &str, middle: Point) -> Option<Rect> {
    let width = font::width(title, 12., false) + 14.;
    (!title.is_empty()).then(|| Rect::centered(middle, width, 20.))
}

fn middle_between(from: Rect, to: Rect) -> Point {
    from.center().lerp(to.center(), 0.5)
}

impl Layout {
    /// Finds ways around the topics that relationships have nothing to do with.
    pub fn bend_relationships(&mut self, sheet: &Sheet) {
        let bends = sheet.relationships.iter().map(|line| match line.bend {
            Some((x, y)) => Some(pt(x, y)),
            None => self.way_around(line),
        });
        self.bends = bends.collect();
    }

    fn ends(&self, line: &Relationship) -> Option<(Rect, Rect)> {
        let rect = |id| self.nodes.get(&id).map(|node| node.rect);
        Some((rect(line.from)?, rect(line.to)?))
    }

    /// The line of a relationship between its topics where they are now.
    pub fn relationship(&self, sheet: &Sheet, index: usize) -> Option<[Point; 4]> {
        let (from, to) = self.ends(sheet.relationships.get(index)?)?;
        let bend = self.bends.get(index).copied().flatten();
        Some(relationship_curve(from, to, bend))
    }

    /// The bend that brings the middle of a line to a point.
    pub fn bend_to(&self, line: &Relationship, point: Point) -> Option<Point> {
        let (from, to) = self.ends(line)?;
        let middle = middle_between(from, to);
        Some(pt(point.x - middle.x, point.y - middle.y))
    }

    /// The smallest bend that keeps a line and its title off the topics, or the
    /// one that is least in the way. Nothing if the short way is free.
    fn way_around(&self, line: &Relationship) -> Option<Point> {
        let (from, to) = self.ends(line)?;
        let reach = STEP * TRIES as f32 + 120.;
        let region = from.union(&to).inflate(reach, reach);
        let others = self
            .iter()
            .filter(|node| ![line.from, line.to].contains(&node.id));
        let others = others.map(|node| node.rect.inflate(CLEARANCE, CLEARANCE));
        let others: Vec<Rect> = others.filter(|rect| rect.intersects(&region)).collect();
        let in_the_way = |bend: Option<Point>| {
            let curve = relationship_curve(from, to, bend);
            let points = (1..24).map(|i| bezier(&curve, i as f32 / 24.));
            let struck = points.filter(|p| others.iter().any(|rect| rect.contains(*p)));
            let title = title_area(&line.title, bezier(&curve, 0.5));
            let covered = title.map_or(0, |title| {
                let all = others.iter().chain([&from, &to]);
                all.filter(|rect| rect.intersects(&title)).count()
            });
            struck.count() * 2 + covered * 16
        };
        let mut least = in_the_way(None);
        let mut best = None;
        for (step, bend) in bends(from.center(), to.center()) {
            // Further out only if that helps.
            if least <= step {
                break;
            }
            let now = in_the_way(Some(bend)) + step;
            if now < least {
                (least, best) = (now, Some(bend));
            }
        }
        best
    }
}

/// Bends to both sides of a line, the small ones first.
fn bends(from: Point, to: Point) -> impl Iterator<Item = (usize, Point)> {
    let length = from.distance(to).max(1.);
    let across = pt((from.y - to.y) / length, (to.x - from.x) / length);
    (1..=TRIES).flat_map(move |step| {
        let by = STEP * step as f32;
        [by, -by].map(|by| (step, pt(across.x * by, across.y * by)))
    })
}
