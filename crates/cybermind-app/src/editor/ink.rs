//! What is drawn on slides while presenting. It is gone afterwards.

use cybermind_core::geometry::pt;
use cybermind_core::scene::{Segment, Stroke};
use cybermind_core::{Color, Point, Primitive, Rect, TopicId};

/// The colours of the pen.
pub(super) const COLORS: [u32; 4] = [0xff4d5e, 0xffc53d, 0x3ddc97, 0x5aa2ff];

/// The slide that is drawn on. The area tells whether it still looks the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Page {
    pub topic: Option<TopicId>,
    pub area: Rect,
}

struct Line {
    page: Page,
    color: Color,
    width: f32,
    points: Vec<Point>,
}

#[derive(Default)]
pub(super) struct Ink {
    lines: Vec<Line>,
    is_drawing: bool,
}

impl Ink {
    pub fn begin(&mut self, page: Page, color: usize, width: f32, at: Point) {
        self.is_drawing = true;
        self.lines.push(Line {
            page,
            color: Color::hex(COLORS[color]),
            width,
            points: vec![at],
        });
    }

    /// Returns whether a line was being drawn.
    pub fn extend(&mut self, at: Point) -> bool {
        let line = self.lines.last_mut().filter(|_| self.is_drawing);
        let Some(line) = line else { return false };
        let last = line.points[line.points.len() - 1];
        if last.distance(at) > line.width * 0.5 {
            line.points.push(at);
        }
        true
    }

    pub fn end(&mut self) {
        self.is_drawing = false;
    }

    /// Takes back the last line on this slide.
    pub fn undo(&mut self, page: Page) {
        self.end();
        if let Some(last) = self.lines.iter().rposition(|line| line.page == page) {
            self.lines.remove(last);
        }
    }

    pub fn erase(&mut self, page: Page) {
        self.end();
        self.lines.retain(|line| line.page != page);
    }

    pub fn items(&self, page: Page) -> Vec<Primitive> {
        let lines = self.lines.iter().filter(|line| line.page == page);
        lines.map(Line::item).collect()
    }
}

impl Line {
    fn item(&self) -> Primitive {
        match self.points[..] {
            [at] => Primitive::Rect {
                rect: Rect::centered(at, self.width * 1.5, self.width * 1.5),
                radius: self.width * 0.75,
                fill: Some(self.color),
                stroke: None,
            },
            _ => Primitive::Path {
                segments: smooth(&self.points),
                fill: None,
                stroke: Stroke::solid(self.color, self.width),
            },
        }
    }
}

/// Curves through the middles between points, so there are no corners.
fn smooth(points: &[Point]) -> Vec<Segment> {
    let mut at = points[0];
    let mut segments = vec![Segment::Move(at)];
    for pair in points[1..].windows(2) {
        let (control, end) = (pair[0], pair[0].lerp(pair[1], 0.5));
        let near = |from: Point| {
            pt(
                from.x + (control.x - from.x) * 2. / 3.,
                from.y + (control.y - from.y) * 2. / 3.,
            )
        };
        segments.push(Segment::Cubic(near(at), near(end), end));
        at = end;
    }
    segments.push(Segment::Line(points[points.len() - 1]));
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(width: f32) -> Page {
        Page {
            topic: None,
            area: Rect::new(0., 0., width, 10.),
        }
    }

    #[test]
    fn lines_belong_to_a_slide_as_it_was() {
        let mut ink = Ink::default();
        ink.begin(page(10.), 0, 2., pt(0., 0.));
        assert!(ink.extend(pt(5., 0.)) && ink.extend(pt(5., 5.)));
        ink.end();
        assert!(!ink.extend(pt(9., 9.)));
        ink.begin(page(20.), 1, 2., pt(1., 1.));
        assert_eq!(ink.items(page(10.)).len(), 1);
        ink.undo(page(10.));
        assert!(ink.items(page(10.)).is_empty());
        ink.erase(page(20.));
        assert!(ink.lines.is_empty());
    }

    #[test]
    fn a_smooth_line_keeps_its_ends() {
        let line = smooth(&[pt(0., 0.), pt(10., 0.), pt(10., 10.)]);
        assert_eq!(line.first(), Some(&Segment::Move(pt(0., 0.))));
        assert_eq!(line.last(), Some(&Segment::Line(pt(10., 10.))));
    }
}
