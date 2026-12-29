//! Paints diagrams: groups, then connectors, shapes, arrowheads and labels.

use super::layout::label_size;
use super::route::{ARROW, RING};
use super::{LineKind, Mark};
use crate::color::Color;
use crate::geometry::{Point, Rect, pt};
use crate::layout::Node;
use crate::model::{Shape, TopicStyle};
use crate::scene::{Look, Painter, Primitive, Segment, Stroke};
use crate::shapes::{ellipse, polygon};

impl Painter<'_> {
    pub fn diagram(&mut self) {
        let layout = self.layout;
        let is_group = |node: &&Node| layout.boxes[&node.id].is_header();
        for node in layout.iter().filter(is_group) {
            self.group(node);
        }
        for index in 0..self.sheet.relationships.len() {
            self.line(index);
        }
        for node in layout.iter().filter(|node| !is_group(node)) {
            let style = &self.sheet.content(node.id).style;
            let shape = layout.boxes[&node.id].shape;
            let look = self.shape_look(node, shape, style);
            self.outline(node, shape, &look);
            self.inside(node, look.text);
        }
        // Not under slanted sides.
        for index in 0..self.sheet.relationships.len() {
            self.marks(index);
        }
        for index in 0..self.sheet.relationships.len() {
            self.label(index);
        }
    }

    fn shape_look(&self, node: &Node, shape: Shape, style: &TopicStyle) -> Look {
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

    fn group(&mut self, node: &Node) {
        let style = &self.sheet.content(node.id).style;
        let title = &self.layout.boxes[&node.id];
        let is_lane = title.shape == Shape::Lane;
        let border = Stroke::solid(node.color.alpha(0.7), 1.3);
        let fill = style.fill.unwrap_or(node.color.alpha(0.07));
        let radius = if is_lane { 0. } else { 10. };
        self.items.push(Primitive::Rect {
            rect: node.rect,
            radius,
            fill: Some(fill),
            stroke: border,
        });
        if is_lane {
            let strip = title.room(node.rect);
            self.items.push(Primitive::Rect {
                rect: strip,
                radius: 0.,
                fill: Some(node.color.alpha(0.16)),
                stroke: border,
            });
        }
        let text = style.text.unwrap_or(match style.fill {
            Some(fill) => fill.readable_text(),
            None => self.theme.text,
        });
        self.inside(node, text);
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

    fn line_color(&self) -> Color {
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

    fn mark(&mut self, mark: Mark, tip: Point, towards: Point, color: Color) {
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
        }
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
