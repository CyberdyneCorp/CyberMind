//! Outlines of topics and shapes, and where lines meet them.

use std::f32::consts::FRAC_1_SQRT_2;

use crate::geometry::{Point, Rect, pt};
use crate::layout::Dir;
use crate::model::Shape;
use crate::scene::Segment;

/// Height of the caps of a cylinder.
const CAP: f32 = 7.;
/// Height of the wave below a document.
const WAVE: f32 = 7.;
const FOLD: f32 = 12.;
/// Height of the figure above the name of an actor.
const FIGURE: f32 = 42.;

pub fn polygon(points: &[Point]) -> Vec<Segment> {
    let mut segments = vec![Segment::Move(points[0])];
    segments.extend(points[1..].iter().copied().map(Segment::Line));
    segments.push(Segment::Close);
    segments
}

pub fn ellipse(center: Point, rx: f32, ry: f32) -> Vec<Segment> {
    const K: f32 = 0.552_284_8;
    let at = |x: f32, y: f32| center.offset(x * rx, y * ry);
    vec![
        Segment::Move(at(1., 0.)),
        Segment::Cubic(at(1., K), at(K, 1.), at(0., 1.)),
        Segment::Cubic(at(-K, 1.), at(-1., K), at(-1., 0.)),
        Segment::Cubic(at(-1., -K), at(-K, -1.), at(0., -1.)),
        Segment::Cubic(at(K, -1.), at(1., -K), at(1., 0.)),
        Segment::Close,
    ]
}

/// How far slanted sides reach in.
fn slant(shape: Shape, rect: Rect) -> f32 {
    match shape {
        Shape::Hexagon => (rect.h * 0.3).min(16.),
        Shape::Flag => (rect.h * 0.3).min(14.),
        _ => (rect.h * 0.45).min(20.),
    }
    .min(rect.w / 3.)
}

/// The outline of shapes that are not plain rectangles, and lines inside it.
pub fn outline(shape: Shape, rect: Rect) -> Option<(Vec<Segment>, Vec<Segment>)> {
    let c = rect.center();
    let (left, right, top, bottom) = (rect.x, rect.right(), rect.y, rect.bottom());
    let cut = slant(shape, rect);
    let mut inside = Vec::new();
    let outline = match shape {
        Shape::Ellipse | Shape::Circle | Shape::Start | Shape::End => {
            ellipse(c, rect.w / 2., rect.h / 2.)
        }
        Shape::DoubleCircle => {
            inside = ellipse(c, rect.w / 2. - 4., rect.h / 2. - 4.);
            ellipse(c, rect.w / 2., rect.h / 2.)
        }
        Shape::Diamond => polygon(&[pt(c.x, top), pt(right, c.y), pt(c.x, bottom), pt(left, c.y)]),
        Shape::Hexagon => polygon(&[
            pt(left + cut, top),
            pt(right - cut, top),
            pt(right, c.y),
            pt(right - cut, bottom),
            pt(left + cut, bottom),
            pt(left, c.y),
        ]),
        Shape::Parallelogram => polygon(&[
            pt(left + cut, top),
            pt(right, top),
            pt(right - cut, bottom),
            pt(left, bottom),
        ]),
        Shape::ParallelogramBack => polygon(&[
            pt(left, top),
            pt(right - cut, top),
            pt(right, bottom),
            pt(left + cut, bottom),
        ]),
        Shape::Trapezoid => polygon(&[
            pt(left + cut, top),
            pt(right - cut, top),
            pt(right, bottom),
            pt(left, bottom),
        ]),
        Shape::TrapezoidBack => polygon(&[
            pt(left, top),
            pt(right, top),
            pt(right - cut, bottom),
            pt(left + cut, bottom),
        ]),
        Shape::Flag => polygon(&[
            pt(left, top),
            pt(right, top),
            pt(right, bottom),
            pt(left, bottom),
            pt(left + cut, c.y),
        ]),
        Shape::Subprocess => {
            for x in [left + 8., right - 8.] {
                inside.extend([Segment::Move(pt(x, top)), Segment::Line(pt(x, bottom))]);
            }
            polygon(&[
                pt(left, top),
                pt(right, top),
                pt(right, bottom),
                pt(left, bottom),
            ])
        }
        Shape::Cylinder => {
            // Close enough to half an ellipse.
            let arc = |y: f32, by: f32| [pt(left, y + by * 1.33), pt(right, y + by * 1.33)];
            let (lid, base) = (top + CAP, bottom - CAP);
            let ([up_left, up_right], [front_left, front_right]) = (arc(lid, -CAP), arc(lid, CAP));
            let [low_left, low_right] = arc(base, CAP);
            inside = vec![
                Segment::Move(pt(left, lid)),
                Segment::Cubic(front_left, front_right, pt(right, lid)),
            ];
            vec![
                Segment::Move(pt(left, lid)),
                Segment::Cubic(up_left, up_right, pt(right, lid)),
                Segment::Line(pt(right, base)),
                Segment::Cubic(low_right, low_left, pt(left, base)),
                Segment::Close,
            ]
        }
        Shape::Document => {
            let y = bottom - WAVE;
            vec![
                Segment::Move(pt(left, top)),
                Segment::Line(pt(right, top)),
                Segment::Line(pt(right, y)),
                Segment::Cubic(
                    pt(right - rect.w * 0.25, y - WAVE * 1.6),
                    pt(left + rect.w * 0.3, bottom + WAVE * 1.6),
                    pt(left, y),
                ),
                Segment::Close,
            ]
        }
        Shape::Note => {
            inside = vec![
                Segment::Move(pt(right - FOLD, top)),
                Segment::Line(pt(right - FOLD, top + FOLD)),
                Segment::Line(pt(right, top + FOLD)),
            ];
            polygon(&[
                pt(left, top),
                pt(right - FOLD, top),
                pt(right, top + FOLD),
                pt(right, bottom),
                pt(left, bottom),
            ])
        }
        Shape::Actor => {
            let at = |x: f32, y: f32| pt(c.x + x, top + 4. + y);
            inside = vec![
                Segment::Move(at(0., 14.)),
                Segment::Line(at(0., 27.)),
                Segment::Move(at(-11., 18.)),
                Segment::Line(at(11., 18.)),
                Segment::Move(at(-9., 38.)),
                Segment::Line(at(0., 27.)),
                Segment::Line(at(9., 38.)),
            ];
            ellipse(at(0., 7.), 7., 7.)
        }
        Shape::Rounded
        | Shape::Rectangle
        | Shape::Pill
        | Shape::Underline
        | Shape::Plain
        | Shape::Record
        | Shape::Bar
        | Shape::Frame
        | Shape::Lane => return None,
    };
    Some((outline, inside))
}

/// Where a line meets one side of a shape, `shift` away from its middle.
pub fn port(shape: Shape, rect: Rect, side: Dir, shift: f32) -> Point {
    let c = rect.center();
    let half = if side.is_horizontal() { rect.h } else { rect.w } / 2.;
    // From -1 to 1 along the side.
    let t = (shift / half.max(1.)).clamp(-1., 1.);
    let inset = inset(shape, rect, side, t);
    match side {
        Dir::Right => pt(rect.right() - inset, c.y + t * half),
        Dir::Left => pt(rect.x + inset, c.y + t * half),
        Dir::Down => pt(c.x + t * half, rect.bottom() - inset),
        Dir::Up => pt(c.x + t * half, rect.y + inset),
    }
}

/// Distance from the side of the rectangle to the outline.
fn inset(shape: Shape, rect: Rect, side: Dir, t: f32) -> f32 {
    let across = side.is_horizontal();
    let depth = if across { rect.w } else { rect.h } / 2.;
    let round = |radius: f32| radius * (1. - (1. - t * t).max(0.).sqrt());
    let cut = slant(shape, rect);
    match shape {
        Shape::Diamond => depth * t.abs(),
        Shape::Ellipse | Shape::Circle | Shape::DoubleCircle | Shape::Start | Shape::End => {
            round(depth)
        }
        Shape::Pill if across => round((rect.h / 2.).min(depth)),
        Shape::Hexagon if across => cut * t.abs(),
        Shape::Flag if side == Dir::Left => cut * (1. - t.abs()),
        Shape::Cylinder if !across => round(CAP),
        Shape::Document if side == Dir::Down => WAVE * (1. + 0.9 * t * FRAC_1_SQRT_2),
        Shape::Trapezoid if across => cut * (1. - t) / 2.,
        Shape::TrapezoidBack if across => cut * (1. + t) / 2.,
        Shape::Parallelogram if side == Dir::Left => cut * (1. - t) / 2.,
        Shape::Parallelogram if side == Dir::Right => cut * (1. + t) / 2.,
        Shape::ParallelogramBack if side == Dir::Left => cut * (1. + t) / 2.,
        Shape::ParallelogramBack if side == Dir::Right => cut * (1. - t) / 2.,
        _ => 0.,
    }
}

/// Room around the content of a shape, and how much the content is moved from
/// the middle of the outline.
pub fn room(shape: Shape, w: f32, h: f32) -> ((f32, f32), (f32, f32)) {
    const X: f32 = 16.;
    const Y: f32 = 10.;
    let plain = (w + X * 2., h + Y * 2.);
    match shape {
        Shape::Diamond => ((w * 1.5 + 30., h * 1.7 + 24.), (0., 0.)),
        Shape::Ellipse => ((w * 1.25 + X, h * 1.35 + Y), (0., 0.)),
        Shape::Circle | Shape::DoubleCircle => {
            let side = w.hypot(h) + 14.;
            ((side, side), (0., 0.))
        }
        Shape::Pill | Shape::Hexagon => ((plain.0 + 12., plain.1), (0., 0.)),
        Shape::Parallelogram
        | Shape::ParallelogramBack
        | Shape::Trapezoid
        | Shape::TrapezoidBack => {
            let cut = (plain.1 * 0.45).min(20.);
            ((plain.0 + cut * 1.4, plain.1), (0., 0.))
        }
        Shape::Subprocess => ((plain.0 + 12., plain.1), (0., 0.)),
        Shape::Cylinder => ((plain.0, plain.1 + CAP * 2.), (0., CAP / 2.)),
        Shape::Document => ((plain.0, plain.1 + WAVE), (0., -WAVE / 2.)),
        Shape::Flag => ((plain.0 + 12., plain.1), (6., 0.)),
        Shape::Note => ((plain.0 + 6., plain.1), (0., 0.)),
        Shape::Plain | Shape::Underline => ((w + 12., h + 8.), (0., 0.)),
        Shape::Actor => ((plain.0, h + 8. + FIGURE), (0., FIGURE / 2.)),
        Shape::Start => ((18., 18.), (0., 0.)),
        Shape::End => ((22., 22.), (0., 0.)),
        Shape::Bar => ((90., 8.), (0., 0.)),
        Shape::Record => ((plain.0.max(90.), plain.1), (0., 0.)),
        Shape::Rounded | Shape::Rectangle | Shape::Frame | Shape::Lane => (plain, (0., 0.)),
    }
}
