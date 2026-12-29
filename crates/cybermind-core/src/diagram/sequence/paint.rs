//! Paints sequences: frames, lifelines and activations, then the steps and
//! participants on top.

use super::layout::{BELOW, LOOP, tag_width};
use super::{Message, Part};
use crate::diagram::Mark;
use crate::diagram::route::ARROW;
use crate::font;
use crate::geometry::{Rect, pt};
use crate::layout::Node;
use crate::model::Shape;
use crate::scene::{Painter, Primitive, Segment, Stroke};
use crate::shapes::polygon;
use crate::topic_box::Placed;

impl Painter<'_> {
    pub fn sequence(&mut self) {
        let (sheet, layout) = (self.sheet, self.layout);
        let part = |node: &Node| sheet.part(node.id);
        for node in layout.iter() {
            if matches!(part(node), Some(Part::Fragment { .. })) {
                self.frame(node, 4.);
            }
        }
        for line in layout.lifelines(sheet) {
            let segments = vec![
                Segment::Move(pt(line.x, line.top)),
                Segment::Line(pt(line.x, line.bottom)),
            ];
            let color = self.line_color().alpha(0.55);
            self.stroke_path(segments, Stroke::dashed(color, 1.2));
        }
        for node in layout
            .iter()
            .filter(|n| layout.boxes[&n.id].shape == Shape::Bar)
        {
            self.bar(node);
        }
        let numbered = sheet.diagram.is_some_and(|diagram| diagram.numbered);
        let mut number = 0;
        for node in layout.iter() {
            match part(node) {
                Some(Part::Message { kind, from, to }) => {
                    number += 1;
                    let leftwards =
                        layout.nodes[&from].rect.center().x > layout.nodes[&to].rect.center().x;
                    self.message(node, kind, from == to, leftwards);
                    if numbered {
                        self.number(node, number, from == to, leftwards);
                    }
                }
                Some(Part::Fragment { kind }) => {
                    self.text_of_step(node);
                    self.tag(node, kind.keyword());
                }
                Some(Part::Branch) => self.branch(node),
                Some(Part::Note { .. }) | None => self.shape(node),
                _ => {}
            }
        }
    }

    /// The word that says what a frame means.
    fn tag(&mut self, node: &Node, keyword: &str) {
        const HEIGHT: f32 = 20.;
        let (rect, cut) = (node.rect, 7.);
        let right = rect.x + tag_width(keyword);
        let bottom = rect.y + HEIGHT;
        let outline = polygon(&[
            pt(rect.x, rect.y),
            pt(right, rect.y),
            pt(right, bottom - cut),
            pt(right - cut, bottom),
            pt(rect.x, bottom),
        ]);
        self.items.push(Primitive::Path {
            segments: outline,
            fill: Some(self.theme.background.mix(node.color, 0.25)),
            stroke: Stroke::solid(node.color.alpha(0.7), 1.3),
        });
        let center = pt(rect.x + tag_width(keyword) / 2. - 2., rect.y + HEIGHT / 2.);
        self.centered_text(keyword, center, 12., true, self.theme.text);
    }

    fn bar(&mut self, node: &Node) {
        let is_end = matches!(self.sheet.part(node.id), Some(Part::Deactivate { .. }));
        let style = &self.sheet.content(node.id).style;
        let color = self.theme.background.mix(node.color, 0.35);
        // The end is only a mark at the bottom of the bar.
        let fill = if is_end { node.color } else { color };
        let rect = if is_end {
            let rect = node.rect;
            Rect::new(rect.x, rect.bottom() - 2., rect.w, 2.)
        } else {
            node.rect
        };
        self.items.push(Primitive::Rect {
            rect,
            radius: 1.,
            fill: Some(style.fill.unwrap_or(fill)),
            stroke: Stroke::solid(node.color, 1.2).filter(|_| !is_end),
        });
    }

    /// The line between two branches.
    fn branch(&mut self, node: &Node) {
        let rect = node.rect;
        let line = vec![
            Segment::Move(pt(rect.x, rect.y)),
            Segment::Line(pt(rect.right(), rect.y)),
        ];
        self.stroke_path(line, Stroke::dashed(node.color, 1.3));
        self.text_of_step(node);
    }

    /// The content of a step on something that hides the lifelines.
    fn text_of_step(&mut self, node: &Node) {
        let content = self.sheet.content(node.id);
        let measured = &self.layout.boxes[&node.id];
        let is_empty = measured
            .place(node.rect)
            .iter()
            .all(|item| matches!(item, Placed::Text(text, ..) if text.trim().is_empty()));
        let text = content.style.text.unwrap_or(match content.style.fill {
            Some(fill) => fill.readable_text(),
            None => self.theme.text,
        });
        if !is_empty {
            let room = measured.room(node.rect);
            let (width, height) = measured.content_size();
            let behind = Rect::centered(room.center(), width + 8., height + 2.);
            let background = self.theme.background.alpha(0.92);
            self.items.push(Primitive::Rect {
                rect: behind,
                radius: 4.,
                fill: Some(content.style.fill.unwrap_or(background)),
                stroke: None,
            });
        }
        self.inside(node, text);
    }

    fn message(&mut self, node: &Node, kind: Message, is_loop: bool, leftwards: bool) {
        let color = node.color;
        let rect = node.rect;
        let y = rect.bottom() - BELOW;
        self.text_of_step(node);
        let (start, end) = if leftwards {
            (pt(rect.right(), y), pt(rect.x, y))
        } else {
            (pt(rect.x, y), pt(rect.right(), y))
        };
        let (mut line, tip, towards) = if is_loop {
            let (top, right) = (y - LOOP.0, rect.x + LOOP.1);
            let tip = pt(rect.x, y);
            let line = vec![
                Segment::Move(pt(rect.x, top)),
                Segment::Line(pt(right, top)),
                Segment::Line(pt(right, y)),
            ];
            (line, tip, pt(-1., 0.))
        } else {
            let towards = pt(if leftwards { -1. } else { 1. }, 0.);
            (vec![Segment::Move(start)], end, towards)
        };
        // Filled arrowheads cover the end of the line.
        let back = match kind {
            Message::Call | Message::Reply => ARROW * 0.8,
            Message::Asynchronous => 0.,
            Message::Lost => ARROW,
        };
        line.push(Segment::Line(tip.offset(-towards.x * back, 0.)));
        let stroke = if kind == Message::Reply {
            Stroke::dashed(color, 1.6)
        } else {
            Stroke::solid(color, 1.6)
        };
        self.stroke_path(line, stroke);
        match kind {
            Message::Call | Message::Reply => self.mark(Mark::Arrow, tip, towards, color),
            // Stops before the lifeline.
            Message::Lost => {
                self.mark(Mark::Cross, tip.offset(-towards.x * 5., 0.), towards, color)
            }
            Message::Asynchronous => {
                let wing = |side: f32| tip.offset(-towards.x * ARROW, ARROW * 0.48 * side);
                let head = vec![
                    Segment::Move(wing(-1.)),
                    Segment::Line(tip),
                    Segment::Line(wing(1.)),
                ];
                self.stroke_path(head, Stroke::solid(color, 1.6));
            }
        }
    }

    /// The number of a message at its start.
    fn number(&mut self, node: &Node, number: usize, is_loop: bool, leftwards: bool) {
        let rect = node.rect;
        let text = number.to_string();
        let width = (font::width(&text, 10., true) + 7.).max(16.);
        let rise = if is_loop { LOOP.0 } else { 0. };
        let x = if leftwards { rect.right() } else { rect.x };
        let center = pt(x, rect.bottom() - BELOW - rise);
        let color = node.color;
        self.items.push(Primitive::Rect {
            rect: Rect::centered(center, width, 16.),
            radius: 8.,
            fill: Some(color),
            stroke: None,
        });
        self.centered_text(&text, center, 10., true, color.readable_text());
    }

    /// A participant or note.
    fn shape(&mut self, node: &Node) {
        let style = &self.sheet.content(node.id).style;
        let shape = self.layout.boxes[&node.id].shape;
        let look = self.shape_look(node, shape, style);
        self.outline(node, shape, &look);
        self.inside(node, look.text);
    }
}
