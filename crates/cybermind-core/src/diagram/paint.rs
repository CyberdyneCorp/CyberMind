//! Paints diagrams: groups, then connectors, shapes, arrowheads and labels.

use super::layout::label_size;
use super::route::{ARROW, DIAMOND, FOOT, RING, TRIANGLE};
use super::rows;
use super::{LineKind, Mark, Scope};
use crate::color::Color;
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::layout::Node;
use crate::model::{Shape, TopicStyle};
use crate::scene::{Look, Painter, Primitive, Segment, Stroke, TextRun};
use crate::shapes::{ellipse, polygon};

impl Painter<'_> {
    pub fn diagram(&mut self) {
        if self.sheet.is_sequence() {
            return self.sequence();
        }
        let layout = self.layout;
        // A line comes with the shape it leads to.
        let sheet = self.sheet;
        let ends = |index: usize| sheet.relationships[index].to;
        let is_group = |node: &&Node| layout.boxes[&node.id].is_header();
        for node in layout.iter().filter(is_group) {
            self.piece(node.id, false, |painter| painter.group(node));
        }
        for index in 0..self.sheet.relationships.len() {
            self.piece(ends(index), true, |painter| painter.line(index));
        }
        for node in layout.iter().filter(is_group) {
            self.piece(node.id, false, |painter| painter.lane_title(node));
        }
        for node in layout.iter().filter(|node| !is_group(node)) {
            self.piece(node.id, false, |painter| painter.node(node));
        }
        // Not under slanted sides.
        for index in 0..self.sheet.relationships.len() {
            self.piece(ends(index), true, |painter| painter.marks(index));
        }
        for index in 0..self.sheet.relationships.len() {
            self.piece(ends(index), true, |painter| {
                painter.label(index);
                painter.end_labels(index);
            });
        }
    }

    fn node(&mut self, node: &Node) {
        let style = &self.sheet.content(node.id).style;
        let shape = self.layout.boxes[&node.id].shape;
        if shape.is_sign() {
            return self.sign(node, shape, style.fill.unwrap_or(node.color));
        }
        let look = self.shape_look(node, shape, style);
        self.outline(node, shape, &look);
        if shape == Shape::Record {
            self.rows(node, look.text);
        }
        self.inside(node, look.text);
    }

    pub(super) fn shape_look(&self, node: &Node, shape: Shape, style: &TopicStyle) -> Look {
        let theme = self.theme;
        let amount = if theme.is_dark() { 0.22 } else { 0.13 };
        let fill = Some(theme.background.mix(node.color, amount));
        let fill = style.fill.or(fill.filter(|_| shape != Shape::Plain));
        let stroke = Stroke::solid(node.color, 1.6).filter(|_| shape != Shape::Plain);
        let text = match (style.text, style.fill) {
            (Some(text), _) => text,
            (None, Some(fill)) => fill.readable_text(),
            _ => theme.text,
        };
        Look { fill, stroke, text }
    }

    /// Start, end and bar.
    fn sign(&mut self, node: &Node, shape: Shape, color: Color) {
        let rect = node.rect;
        let disc = |inset: f32| ellipse(rect.center(), rect.w / 2. - inset, rect.h / 2. - inset);
        match shape {
            Shape::Start => self.fill_path(disc(0.), color),
            Shape::End => {
                self.items.push(Primitive::Path {
                    segments: disc(0.8),
                    fill: Some(self.theme.background),
                    stroke: Stroke::solid(color, 1.6),
                });
                self.fill_path(disc(5.), color);
            }
            _ => self.items.push(Primitive::Rect {
                rect,
                radius: 2.,
                fill: Some(color),
                stroke: None,
            }),
        }
    }

    /// Everything of a record but its title.
    fn rows(&mut self, node: &Node, ink: Color) {
        let measured = &self.layout.boxes[&node.id];
        let rect = node.rect;
        let head = measured.head(rect);
        if let Some(text) = &measured.stereotype {
            // Close to the title, which can be in the middle of a taller shape.
            let title = measured.room(rect);
            let above = title.center().y - (head.h - 13.) / 2. - 1.;
            let center = pt(rect.center().x, above + 6.);
            self.centered_text(text, center, 11., false, ink.alpha(0.75));
        }
        for at in &measured.table.dividers {
            let y = head.bottom() + at;
            let line = vec![
                Segment::Move(pt(rect.x, y)),
                Segment::Line(pt(rect.right(), y)),
            ];
            self.stroke_path(line, Stroke::solid(node.color, 1.2));
        }
        for row in &measured.table.rows {
            let middle = head.bottom() + row.top + row.height() / 2.;
            let top = middle - rows::SIZE * font::LINE_HEIGHT / 2.;
            for cell in &row.cells {
                let at = pt(rect.x + cell.x, top + font::baseline(rows::SIZE));
                self.items.push(Primitive::Text(TextRun {
                    at,
                    text: cell.text.clone(),
                    size: rows::SIZE,
                    bold: false,
                    italic: row.scope == Some(Scope::Abstract),
                    strike: false,
                    color: if cell.faint { ink.alpha(0.65) } else { ink },
                    width: cell.width,
                }));
                if row.scope == Some(Scope::Static) {
                    let line = vec![
                        Segment::Move(pt(at.x, at.y + 2.5)),
                        Segment::Line(pt(at.x + cell.width, at.y + 2.5)),
                    ];
                    self.stroke_path(line, Stroke::solid(ink, 0.9));
                }
            }
        }
    }

    /// Behind the members of a group.
    pub(super) fn frame(&mut self, node: &Node, radius: f32) {
        let fill = self.sheet.content(node.id).style.fill;
        self.items.push(Primitive::Rect {
            rect: node.rect,
            radius,
            fill: Some(fill.unwrap_or(node.color.alpha(0.07))),
            stroke: Stroke::solid(node.color.alpha(0.7), 1.3),
        });
    }

    fn group(&mut self, node: &Node) {
        let style = &self.sheet.content(node.id).style;
        let title = &self.layout.boxes[&node.id];
        let is_lane = title.shape == Shape::Lane;
        let border = Stroke::solid(node.color.alpha(0.7), 1.3);
        self.frame(node, if is_lane { 0. } else { 10. });
        if is_lane {
            let strip = title.room(node.rect);
            self.items.push(Primitive::Rect {
                rect: strip,
                radius: 0.,
                fill: Some(node.color.alpha(0.16)),
                stroke: border,
            });
        }
        if !is_lane {
            self.inside(node, self.group_text(style));
        }
    }

    fn group_text(&self, style: &TopicStyle) -> Color {
        style.text.unwrap_or(match style.fill {
            Some(fill) => fill.readable_text(),
            None => self.theme.text,
        })
    }

    /// Over the lines that go through the strip with the title.
    fn lane_title(&mut self, node: &Node) {
        let title = &self.layout.boxes[&node.id];
        if title.shape != Shape::Lane {
            return;
        }
        let style = &self.sheet.content(node.id).style;
        let strip = title.room(node.rect);
        let below = style.fill.unwrap_or(self.theme.background);
        self.items.push(Primitive::Rect {
            rect: Rect::centered(strip.center(), title.width - 12., strip.h - 4.),
            radius: 4.,
            fill: Some(below.mix(node.color, 0.2)),
            stroke: None,
        });
        self.inside(node, self.group_text(style));
    }

    fn line(&mut self, index: usize) {
        let Some(drawn) = self.layout.connector(self.sheet, index) else {
            return;
        };
        let style = self.sheet.relationships[index].style;
        let color = self.line_color();
        let stroke = match style.line {
            LineKind::Solid => Stroke::solid(color, 1.6),
            LineKind::Dashed => Stroke::dashed(color, 1.6),
            LineKind::Thick => Stroke::solid(color, 3.4),
        };
        self.stroke_path(drawn.segments, stroke);
    }

    pub(super) fn line_color(&self) -> Color {
        self.theme.text.mix(self.theme.background, 0.3)
    }

    fn marks(&mut self, index: usize) {
        let Some(drawn) = self.layout.connector(self.sheet, index) else {
            return;
        };
        let style = self.sheet.relationships[index].style;
        let color = self.line_color();
        for (mark, (tip, towards)) in [(style.start, drawn.start), (style.end, drawn.end)] {
            self.mark(mark, tip, towards, color);
        }
    }

    /// Texts next to the ends of a line.
    fn end_labels(&mut self, index: usize) {
        let line = &self.sheet.relationships[index];
        if line.start.trim().is_empty() && line.end.trim().is_empty() {
            return;
        }
        let Some(drawn) = self.layout.connector(self.sheet, index) else {
            return;
        };
        for (text, (tip, towards)) in [(&line.start, drawn.start), (&line.end, drawn.end)] {
            let text = text.trim();
            let half = font::width(text, 11.5, false) / 2.;
            // Beside the line and past its mark.
            let along = 15. + half * towards.x.abs();
            let aside = 9. * towards.x.abs() + (half + 8.) * towards.y.abs();
            let center = tip.offset(
                -towards.x * along + towards.y.abs() * aside,
                -towards.y * along - towards.x.abs() * aside,
            );
            self.centered_text(text, center, 11.5, false, self.theme.text);
        }
    }

    pub(super) fn mark(&mut self, mark: Mark, tip: Point, towards: Point, color: Color) {
        let back = |along: f32, aside: f32| {
            tip.offset(
                -towards.x * along - towards.y * aside,
                -towards.y * along + towards.x * aside,
            )
        };
        match mark {
            Mark::None => {}
            Mark::Arrow => {
                let wing = ARROW * 0.48;
                let head = polygon(&[tip, back(ARROW, wing), back(ARROW, -wing)]);
                self.fill_path(head, color);
            }
            Mark::Circle => self.items.push(Primitive::Path {
                segments: ellipse(back(RING, 0.), RING - 0.7, RING - 0.7),
                fill: Some(self.theme.background),
                stroke: Stroke::solid(color, 1.4),
            }),
            Mark::Cross => {
                for side in [-1., 1.] {
                    let line = vec![
                        Segment::Move(back(0., RING * side)),
                        Segment::Line(back(RING * 2., -RING * side)),
                    ];
                    self.stroke_path(line, Stroke::solid(color, 1.8));
                }
            }
            Mark::Triangle => {
                let wing = TRIANGLE * 0.55;
                let points = [tip, back(TRIANGLE, wing), back(TRIANGLE, -wing)];
                self.head(&points, self.theme.background, color);
            }
            Mark::Diamond | Mark::HollowDiamond => {
                let (half, wing) = (DIAMOND / 2., DIAMOND * 0.3);
                let points = [tip, back(half, wing), back(DIAMOND, 0.), back(half, -wing)];
                let is_filled = mark == Mark::Diamond;
                let fill = if is_filled {
                    color
                } else {
                    self.theme.background
                };
                self.head(&points, fill, color);
            }
            Mark::One | Mark::ZeroOrOne | Mark::OneOrMore | Mark::ZeroOrMore => {
                let stroke = Stroke::solid(color, 1.5);
                let stem = vec![Segment::Move(tip), Segment::Line(back(FOOT, 0.))];
                self.stroke_path(stem, stroke);
                let across = |at: f32| {
                    let ends = (back(at, 6.5), back(at, -6.5));
                    vec![Segment::Move(ends.0), Segment::Line(ends.1)]
                };
                let near = if matches!(mark, Mark::One | Mark::ZeroOrOne) {
                    across(7.)
                } else {
                    vec![
                        Segment::Move(back(0., 7.)),
                        Segment::Line(back(12., 0.)),
                        Segment::Line(back(0., -7.)),
                    ]
                };
                self.stroke_path(near, stroke);
                if matches!(mark, Mark::ZeroOrOne | Mark::ZeroOrMore) {
                    self.items.push(Primitive::Path {
                        segments: ellipse(back(16.5, 0.), RING, RING),
                        fill: Some(self.theme.background),
                        stroke,
                    });
                } else {
                    let at = if mark == Mark::One { 12. } else { 15. };
                    self.stroke_path(across(at), stroke);
                }
            }
        }
    }

    fn head(&mut self, points: &[Point], fill: Color, line: Color) {
        self.items.push(Primitive::Path {
            segments: polygon(points),
            fill: Some(fill),
            stroke: Stroke::solid(line, 1.4),
        });
    }

    fn label(&mut self, index: usize) {
        let title = &self.sheet.relationships[index].title;
        let Some((width, height)) = label_size(title) else {
            return;
        };
        let Some(drawn) = self.layout.connector(self.sheet, index) else {
            return;
        };
        let center = pt(drawn.label.x, drawn.label.y);
        self.items.push(Primitive::Rect {
            rect: Rect::centered(center, width, height),
            radius: 6.,
            fill: Some(self.theme.background.alpha(0.92)),
            stroke: None,
        });
        self.centered_text(title.trim(), center, 12., false, self.theme.text);
    }
}
