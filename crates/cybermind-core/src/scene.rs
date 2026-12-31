//! The display list. A map is turned into simple shapes and text once, here;
//! the canvas and the SVG/PNG/PDF exporters only translate those primitives.

use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::ops::Range;

use crate::color::Color;
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::layout::{BONE_SLANT, Dir, Layout, Link, Node, title_area};
use crate::math::Formula;
use crate::model::{Shape, Sheet, Topic, TopicId};
use crate::picture::Picture;
use crate::shapes::{self, ellipse, polygon};
use crate::theme::{LineStyle, Paint, Theme};
use crate::topic_box::{Bubble, CALLOUT_SIZE, Icon, Placed};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}

impl Segment {
    /// Scaled from the origin and then moved to `at`.
    pub fn placed(self, at: Point, scale: f32) -> Segment {
        let place = |p: Point| at.offset(p.x * scale, p.y * scale);
        match self {
            Segment::Move(p) => Segment::Move(place(p)),
            Segment::Line(p) => Segment::Line(place(p)),
            Segment::Cubic(a, b, c) => Segment::Cubic(place(a), place(b), place(c)),
            Segment::Close => Segment::Close,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
    pub dashed: bool,
}

impl Stroke {
    pub fn solid(color: Color, width: f32) -> Option<Stroke> {
        Some(Stroke {
            color,
            width,
            dashed: false,
        })
    }

    pub fn dashed(color: Color, width: f32) -> Option<Stroke> {
        Some(Stroke {
            color,
            width,
            dashed: true,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    /// Left end of the baseline.
    pub at: Point,
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub color: Color,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    Rect {
        rect: Rect,
        radius: f32,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Path {
        segments: Vec<Segment>,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    Text(TextRun),
    Image {
        rect: Rect,
        picture: Picture,
    },
}

impl Primitive {
    pub fn bounds(&self) -> Rect {
        match self {
            Primitive::Rect { rect, .. } => rect.inflate(2., 2.),
            Primitive::Image { rect, .. } => *rect,
            Primitive::Path {
                segments, stroke, ..
            } => {
                let points = segments.iter().flat_map(|segment| match *segment {
                    Segment::Move(p) | Segment::Line(p) => vec![p],
                    Segment::Cubic(a, b, c) => vec![a, b, c],
                    Segment::Close => vec![],
                });
                let width = stroke.map_or(0., |s| s.width);
                Rect::union_all(points.map(|p| Rect::new(p.x, p.y, 0., 0.)))
                    .unwrap_or_default()
                    .inflate(width + 1., width + 1.)
            }
            Primitive::Text(run) => Rect::new(
                run.at.x,
                run.at.y - run.size,
                run.width.max(run.size),
                run.size * 1.4,
            ),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub background: Color,
    pub items: Vec<Primitive>,
    /// Which items belong to a topic, in the order of the items.
    pub pieces: Vec<Piece>,
}

/// Items that are drawn for one topic.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub topic: TopicId,
    /// The line to the topic, and not the topic itself.
    pub is_line: bool,
    pub items: Range<usize>,
}

impl Scene {
    pub fn build(sheet: &Sheet, theme: &Theme, layout: &Layout) -> Scene {
        let mut painter = Painter {
            sheet,
            theme,
            layout,
            items: Vec::new(),
            pieces: Vec::new(),
        };
        if sheet.is_diagram() {
            painter.diagram();
            return Scene {
                background: theme.background,
                items: painter.items,
                pieces: painter.pieces,
            };
        }
        painter.grid();
        for node in layout.iter() {
            painter.boundaries(node);
        }
        for node in layout.iter() {
            // A brace is there for all subtopics.
            let owner = match node.link {
                Link::Brace => node.parent.unwrap_or(node.id),
                _ => node.id,
            };
            painter.piece(owner, true, |painter| painter.connector(node));
        }
        painter.relationship_lines();
        for node in layout.iter() {
            painter.piece(node.id, false, |painter| painter.topic(node));
        }
        painter.relationship_titles();
        Scene {
            background: theme.background,
            items: painter.items,
            pieces: painter.pieces,
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::union_all(self.items.iter().map(Primitive::bounds)).unwrap_or_default()
    }
}

/// Control points of a relationship line between two topics. `bend` is where
/// its middle is, seen from the middle between the topics.
pub fn relationship_curve(from: Rect, to: Rect, bend: Option<Point>) -> [Point; 4] {
    let Some(bend) = bend else {
        let start = from.edge_towards(to.center());
        let end = to.edge_towards(from.center());
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let bend = |t: f32| pt(start.x + dx * t - dy * 0.22, start.y + dy * t + dx * 0.22);
        return [start, bend(0.3), bend(0.7), end];
    };
    let middle = from.center().lerp(to.center(), 0.5).offset(bend.x, bend.y);
    let (start, end) = (from.edge_towards(middle), to.edge_towards(middle));
    // A curve gets three quarters of the way to its control points.
    let between = start.lerp(end, 0.5);
    let (dx, dy) = ((middle.x - between.x) / 0.75, (middle.y - between.y) / 0.75);
    [start, start.offset(dx, dy), end.offset(dx, dy), end]
}

pub fn bezier(curve: &[Point; 4], t: f32) -> Point {
    let [a, b, c, d] = *curve;
    let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
    ab.lerp(bc, t).lerp(bc.lerp(cd, t), t)
}

/// A formula whose baseline starts at `at`.
pub(crate) fn formula_shapes(
    formula: &Formula,
    at: Point,
    size: f32,
    color: Color,
) -> impl Iterator<Item = Primitive> {
    formula.shapes.iter().map(move |shape| {
        let color = shape.color.unwrap_or(color);
        Primitive::Path {
            segments: shape.segments.iter().map(|s| s.placed(at, size)).collect(),
            fill: shape.line.is_none().then_some(color),
            stroke: shape.line.and_then(|w| Stroke::solid(color, w * size)),
        }
    })
}

pub(crate) struct Painter<'a> {
    pub sheet: &'a Sheet,
    pub theme: &'a Theme,
    pub layout: &'a Layout,
    pub items: Vec<Primitive>,
    pub pieces: Vec<Piece>,
}

impl Painter<'_> {
    /// Remembers that what `draw` adds belongs to a topic.
    pub fn piece(&mut self, topic: TopicId, is_line: bool, draw: impl FnOnce(&mut Self)) {
        let start = self.items.len();
        draw(self);
        let items = start..self.items.len();
        if !items.is_empty() {
            self.pieces.push(Piece {
                topic,
                is_line,
                items,
            });
        }
    }

    pub fn stroke_path(&mut self, segments: Vec<Segment>, stroke: Option<Stroke>) {
        self.items.push(Primitive::Path {
            segments,
            fill: None,
            stroke,
        });
    }

    pub fn fill_path(&mut self, segments: Vec<Segment>, color: Color) {
        self.items.push(Primitive::Path {
            segments,
            fill: Some(color),
            stroke: None,
        });
    }

    pub fn centered_text(
        &mut self,
        text: &str,
        center: Point,
        size: f32,
        bold: bool,
        color: Color,
    ) {
        let width = font::width(text, size, bold);
        let top = center.y - size * font::LINE_HEIGHT / 2.;
        self.items.push(Primitive::Text(TextRun {
            at: pt(center.x - width / 2., top + font::baseline(size)),
            text: text.to_owned(),
            size,
            bold,
            italic: false,
            strike: false,
            color,
            width,
        }));
    }

    /// The cells of tables, behind everything else.
    fn grid(&mut self) {
        let layout = self.layout;
        for (cell, area) in layout.cells() {
            let color = layout.nodes[&cell.owner].color;
            let heading = cell.heading.as_deref();
            let strength = if heading.is_some() { 0.2 } else { 0.05 };
            self.items.push(Primitive::Rect {
                rect: area,
                radius: 0.,
                fill: Some(self.theme.background.mix(color, strength)),
                stroke: Stroke::solid(self.theme.text.alpha(0.25), 1.),
            });
            if let Some(heading) = heading {
                self.centered_text(heading, area.center(), 13., true, self.theme.text);
            }
        }
    }

    // ---- boundaries and relationships ----------------------------------

    fn boundaries(&mut self, node: &Node) {
        let topic = self.sheet.topic(node.id);
        for boundary in &topic.boundaries {
            let first = self.layout.nodes.get(&boundary.first);
            let frame = self
                .layout
                .boundary(self.sheet, topic, boundary.first, boundary.last);
            let (Some(first), Some(frame)) = (first, frame) else {
                continue;
            };
            let color = first.color;
            self.items.push(Primitive::Rect {
                rect: frame,
                radius: 12.,
                fill: Some(color.alpha(0.08)),
                stroke: Stroke::dashed(color.alpha(0.8), 1.4),
            });
            if !boundary.title.is_empty() {
                let width = font::width(&boundary.title, 12., true);
                self.items.push(Primitive::Text(TextRun {
                    at: pt(frame.x + 12., frame.y + 16.),
                    text: boundary.title.clone(),
                    size: 12.,
                    bold: true,
                    italic: false,
                    strike: false,
                    color: self.theme.text.mix(color, 0.5),
                    width,
                }));
            }
        }
    }

    fn relationship_color(&self) -> Color {
        self.theme.text.mix(Color::hex(0xe5702a), 0.6)
    }

    /// Titles and curves of the relationships between visible topics.
    fn visible_relationships(&self) -> Vec<(&str, [Point; 4])> {
        let relationships = self.sheet.relationships.iter().enumerate();
        relationships
            .filter_map(|(index, line)| {
                let curve = self.layout.relationship(self.sheet, index)?;
                Some((line.title.as_str(), curve))
            })
            .collect()
    }

    /// Lines go behind the topics so they never strike out a title.
    fn relationship_lines(&mut self) {
        let color = self.relationship_color();
        let curves = self.visible_relationships().into_iter();
        for [start, c1, c2, end] in curves.map(|(_, curve)| curve).collect::<Vec<_>>() {
            self.stroke_path(
                vec![Segment::Move(start), Segment::Cubic(c1, c2, end)],
                Stroke::dashed(color, 2.),
            );
            let angle = (end.y - c2.y).atan2(end.x - c2.x);
            let wing = |turn: f32| {
                let angle = angle + PI + turn;
                end.offset(angle.cos() * 11., angle.sin() * 11.)
            };
            self.fill_path(polygon(&[end, wing(0.42), wing(-0.42)]), color);
        }
    }

    fn relationship_titles(&mut self) {
        let color = self.relationship_color();
        let titles: Vec<_> = self
            .visible_relationships()
            .into_iter()
            .filter(|(title, _)| !title.is_empty())
            .map(|(title, curve)| (title.to_owned(), bezier(&curve, 0.5)))
            .collect();
        for (title, middle) in titles {
            let Some(rect) = title_area(&title, middle) else {
                continue;
            };
            self.items.push(Primitive::Rect {
                rect,
                radius: 6.,
                fill: Some(self.theme.background),
                stroke: Stroke::solid(color.alpha(0.5), 1.),
            });
            self.centered_text(&title, middle, 12., false, self.theme.text);
        }
    }

    // ---- connectors ----------------------------------------------------

    fn line_width(&self, depth: usize) -> f32 {
        let width = self.theme.line_width;
        match depth {
            _ if !self.theme.tapered => width,
            0 | 1 => width * 1.4,
            2 => width,
            _ => width * 0.75,
        }
    }

    fn connector(&mut self, node: &Node) {
        let parent = node.parent.and_then(|id| self.layout.nodes.get(&id));
        let Some(parent) = parent else { return };
        let stroke = Stroke::solid(node.color, self.line_width(node.depth));
        match node.link {
            Link::None | Link::Cell => {}
            Link::Side(dir) => self.side_link(parent, node, dir),
            Link::Brace => self.brace_link(parent, node),
            Link::Indent(dir) => {
                let x = parent.rect.x + 14.;
                let y = match dir {
                    Dir::Up => parent.rect.y,
                    _ => parent.rect.bottom(),
                };
                let end = self.anchor(node, Dir::Left);
                let path = rounded_elbow(&[pt(x, y), pt(x, end.y), end], 8.);
                self.stroke_path(path, stroke);
            }
            Link::Axis => {
                let siblings = &self.sheet.topic(parent.id).children;
                // Those that were moved by hand are not on the axis.
                let before = siblings.iter().take_while(|id| **id != node.id);
                let before = before.filter_map(|id| self.layout.nodes.get(id));
                let previous = before.filter(|other| other.link == Link::Axis).last();
                let previous = previous.unwrap_or(parent);
                let (start, end) = (previous.rect, node.rect);
                let path = vec![
                    Segment::Move(pt(start.right(), start.center().y)),
                    Segment::Line(pt(end.x, end.center().y)),
                ];
                self.stroke_path(path, Stroke::solid(self.theme.root, 3.));
            }
            Link::Bone => {
                let spine = parent.rect.center().y;
                let (foot, tip) = bone_line(node, spine);
                let start = pt(parent.rect.right(), spine);
                let spine = vec![Segment::Move(start), Segment::Line(foot)];
                self.stroke_path(spine, Stroke::solid(self.theme.root, 4.));
                let bone = vec![Segment::Move(foot), Segment::Line(tip)];
                self.stroke_path(bone, stroke);
            }
            Link::Rib => {
                let spine = parent.parent.and_then(|id| self.layout.nodes.get(&id));
                let Some(spine) = spine else { return };
                let (foot, _) = bone_line(parent, spine.rect.center().y);
                let end = self.anchor(node, Dir::Left);
                let x = foot.x + (end.y - foot.y).abs() * BONE_SLANT;
                let path = vec![Segment::Move(pt(x, end.y)), Segment::Line(end)];
                self.stroke_path(path, stroke);
            }
            Link::Summary(dir) => self.summary_link(parent, node, dir),
        }
    }

    /// Where lines meet a topic on one side.
    fn anchor(&self, node: &Node, side: Dir) -> Point {
        let (rect, center) = (&node.rect, node.rect.center());
        let underlined = self.layout.boxes[&node.id].shape == Shape::Underline;
        let y = if underlined { rect.bottom() } else { center.y };
        match side {
            Dir::Right => pt(rect.right(), y),
            Dir::Left => pt(rect.x, y),
            Dir::Down => pt(center.x, rect.bottom()),
            Dir::Up => pt(center.x, rect.y),
        }
    }

    fn side_link(&mut self, parent: &Node, node: &Node, dir: Dir) {
        let opposite = match dir {
            Dir::Right => Dir::Left,
            Dir::Left => Dir::Right,
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
        };
        let start = self.anchor(parent, dir);
        let end = self.anchor(node, opposite);
        let width = self.line_width(node.depth);
        let stroke = Stroke::solid(node.color, width);
        let middle = start.lerp(end, 0.5);
        let horizontal = dir.is_horizontal();
        match self.theme.line {
            LineStyle::Straight => {
                let path = vec![Segment::Move(start), Segment::Line(end)];
                self.stroke_path(path, stroke);
            }
            LineStyle::Elbow => {
                let (a, b) = if horizontal {
                    (pt(middle.x, start.y), pt(middle.x, end.y))
                } else {
                    (pt(start.x, middle.y), pt(end.x, middle.y))
                };
                self.stroke_path(rounded_elbow(&[start, a, b, end], 8.), stroke);
            }
            LineStyle::Curve => {
                let (a, b) = if horizontal {
                    (pt(middle.x, start.y), pt(middle.x, end.y))
                } else {
                    (pt(start.x, middle.y), pt(end.x, middle.y))
                };
                let path = vec![Segment::Move(start), Segment::Cubic(a, b, end)];
                self.stroke_path(path, stroke);
            }
        }
    }

    /// Drawn once per parent, when its first child comes up.
    fn brace_link(&mut self, parent: &Node, node: &Node) {
        let topic: &Topic = self.sheet.topic(parent.id);
        let children = topic.children.iter();
        let children = children.filter_map(|c| self.layout.nodes.get(c));
        // Those that were moved by hand have lines of their own.
        let mut braced = children
            .filter(|child| child.link == Link::Brace)
            .peekable();
        if braced.peek().map(|first| first.id) != Some(node.id) {
            return;
        }
        let Some(span) = Rect::union_all(braced.map(|n| n.rect)) else {
            return;
        };
        let tip = self.anchor(parent, Dir::Right);
        let color = if parent.depth == 0 {
            self.theme.root
        } else {
            parent.color
        };
        let stroke = Stroke::solid(color, self.line_width(node.depth));
        let edge = pt(span.x - 6., 0.);
        for y in [span.y, span.bottom()] {
            let path = vec![
                Segment::Move(pt(edge.x, y)),
                Segment::Cubic(
                    pt(edge.x - 18., y),
                    pt(edge.x, tip.y),
                    pt(edge.x - 18., tip.y),
                ),
                Segment::Line(tip),
            ];
            self.stroke_path(path, stroke);
        }
    }

    fn summary_link(&mut self, parent: &Node, node: &Node, dir: Dir) {
        let topic = self.sheet.topic(parent.id);
        let summary = topic.summaries.iter().find(|s| s.topic == node.id);
        let range =
            summary.and_then(|s| self.layout.range_extent(self.sheet, topic, s.first, s.last));
        let Some(range) = range else { return };
        let stroke = Stroke::solid(node.color, self.line_width(2));
        // Work along (u, v): u points towards the summary, v along the range.
        let place = |u: f32, v: f32| match dir {
            Dir::Right => pt(range.right() + u, v),
            Dir::Left => pt(range.x - u, v),
            Dir::Down => pt(v, range.bottom() + u),
            Dir::Up => pt(v, range.y - u),
        };
        let center = node.rect.center();
        let (from, to, tip, end) = match dir {
            Dir::Right => (range.y, range.bottom(), center.y, node.rect.x),
            Dir::Left => (range.y, range.bottom(), center.y, node.rect.right()),
            Dir::Down => (range.x, range.right(), center.x, node.rect.y),
            Dir::Up => (range.x, range.right(), center.x, node.rect.bottom()),
        };
        for v in [from, to] {
            let path = vec![
                Segment::Move(place(8., v)),
                Segment::Cubic(place(24., v), place(8., tip), place(24., tip)),
            ];
            self.stroke_path(path, stroke);
        }
        let end = if dir.is_horizontal() {
            pt(end, tip)
        } else {
            pt(tip, end)
        };
        let path = vec![Segment::Move(place(24., tip)), Segment::Line(end)];
        self.stroke_path(path, stroke);
    }

    // ---- topics --------------------------------------------------------

    fn formula(&mut self, formula: &Formula, at: Point, size: f32, color: Color, strike: bool) {
        self.items.extend(formula_shapes(formula, at, size, color));
        if strike {
            let start = at.offset(0., -size * 0.3);
            let end = start.offset(formula.width * size, 0.);
            let line = vec![Segment::Move(start), Segment::Line(end)];
            self.stroke_path(line, Stroke::solid(color, size * 0.07));
        }
    }

    fn topic(&mut self, node: &Node) {
        let style = &self.sheet.content(node.id).style;
        let look = Look::of(self.theme, node, style);
        self.outline(node, self.layout.boxes[&node.id].shape, &look);
        self.inside(node, look.text);
    }

    /// Everything but the outline.
    pub fn inside(&mut self, node: &Node, ink: Color) {
        let content = self.sheet.content(node.id);
        let strike = content.style.strike || content.markers.task == Some(true);
        let measured = &self.layout.boxes[&node.id];
        for item in measured.place(node.rect) {
            match item {
                Placed::Image(picture, rect) => self.items.push(Primitive::Image {
                    rect,
                    picture: picture.clone(),
                }),
                Placed::Icon(icon, area) => self.icon(icon, area, ink),
                Placed::Text(line, at, width) => self.items.push(Primitive::Text(TextRun {
                    at,
                    text: line.to_owned(),
                    size: measured.font_size,
                    bold: measured.bold,
                    italic: content.style.italic,
                    strike,
                    color: ink,
                    width,
                })),
                Placed::Formula(formula, at) => {
                    self.formula(formula, at, measured.font_size, ink, strike);
                }
                Placed::Label(label, area) => {
                    self.items.push(Primitive::Rect {
                        rect: area,
                        radius: 5.,
                        fill: Some(ink.alpha(0.14)),
                        stroke: None,
                    });
                    self.centered_text(label, area.center(), 11., false, ink);
                }
            }
        }
        for (bubble, area) in measured.callouts(node.rect) {
            self.callout(bubble, area, node);
        }
        if node.hidden > 0 {
            self.badge(node);
        }
    }

    fn callout(&mut self, bubble: &Bubble, area: Rect, node: &Node) {
        let fill = self.theme.background.mix(node.color, 0.2);
        let line = node.color.alpha(0.7);
        let tip = pt(area.center().x, area.bottom() + 7.);
        let base = area.bottom() - 1.;
        self.items.push(Primitive::Rect {
            rect: area,
            radius: 8.,
            fill: Some(fill),
            stroke: Stroke::solid(line, 1.2),
        });
        let (left, right) = (pt(tip.x - 6., base), pt(tip.x + 6., base));
        self.fill_path(polygon(&[left, right, tip]), fill);
        for side in [left, right] {
            let edge = vec![Segment::Move(side), Segment::Line(tip)];
            self.stroke_path(edge, Stroke::solid(line, 1.2));
        }
        let color = self.theme.text;
        for item in bubble.place(area) {
            match item {
                Placed::Text(text, at, width) => self.items.push(Primitive::Text(TextRun {
                    at,
                    text: text.to_owned(),
                    size: CALLOUT_SIZE,
                    bold: false,
                    italic: false,
                    strike: false,
                    color,
                    width,
                })),
                Placed::Formula(formula, at) => {
                    self.formula(formula, at, CALLOUT_SIZE, color, false);
                }
                Placed::Image(..) | Placed::Icon(..) | Placed::Label(..) => {}
            }
        }
    }

    pub fn outline(&mut self, node: &Node, shape: Shape, look: &Look) {
        let rect = node.rect;
        let (fill, stroke) = (look.fill, look.stroke);
        let radius = match shape {
            Shape::Rounded => [12., 9., 7.][node.depth.min(2)],
            Shape::Pill => rect.h / 2.,
            _ => 2.,
        };
        if let Some((outline, inside)) = shapes::outline(shape, rect) {
            self.items.push(Primitive::Path {
                segments: outline,
                fill,
                stroke,
            });
            if !inside.is_empty() {
                let line = Stroke::solid(look.text.alpha(0.5), 1.4);
                self.stroke_path(inside, stroke.or(line));
            }
            return;
        }
        if !matches!(shape, Shape::Plain | Shape::Underline) {
            self.items.push(Primitive::Rect {
                rect,
                radius,
                fill,
                stroke,
            });
            return;
        }
        if fill.is_some() {
            self.items.push(Primitive::Rect {
                rect,
                radius: 4.,
                fill,
                stroke: None,
            });
        }
        if shape == Shape::Underline {
            let path = vec![
                Segment::Move(pt(rect.x, rect.bottom())),
                Segment::Line(pt(rect.right(), rect.bottom())),
            ];
            let width = self.line_width(node.depth.max(1));
            self.stroke_path(path, Stroke::solid(node.color, width));
        }
    }

    /// The number of hidden topics next to a collapsed one.
    fn badge(&mut self, node: &Node) {
        let text = node.hidden.to_string();
        let center = node.handle();
        let width = (font::width(&text, 10., true) + 9.).max(18.);
        self.items.push(Primitive::Rect {
            rect: Rect::centered(center, width, 18.),
            radius: 9.,
            fill: Some(node.color),
            stroke: Stroke::solid(self.theme.background, 1.5),
        });
        self.centered_text(&text, center, 10., true, node.color.readable_text());
    }

    pub fn icon(&mut self, icon: &Icon, area: Rect, ink: Color) {
        let center = area.center();
        let radius = area.w * 0.46;
        let white = Color::hex(0xffffff);
        let line = (area.w * 0.1).max(1.2);
        match icon {
            Icon::Task(done) => {
                let green = Color::hex(0x30a46c);
                self.items.push(Primitive::Rect {
                    rect: Rect::centered(center, area.w * 0.82, area.w * 0.82),
                    radius: area.w * 0.2,
                    fill: Some(if *done { green } else { ink.alpha(0.06) }),
                    stroke: Stroke::solid(if *done { green } else { ink.alpha(0.7) }, 1.4),
                });
                if *done {
                    self.check(center, area.w * 0.24, white, line);
                }
            }
            Icon::Priority(level) => {
                const COLORS: [u32; 7] = [
                    0xe5484d, 0xf0702b, 0xe0a100, 0x30a46c, 0x3b82f6, 0x8e4ec6, 0x7a7f8a,
                ];
                let index = usize::from(level.clamp(&1, &7) - 1);
                let color = Color::hex(COLORS[index]);
                self.fill_path(ellipse(center, radius, radius), color);
                let text = level.to_string();
                self.centered_text(&text, center, area.w * 0.62, true, white);
            }
            Icon::Progress(eighths) => {
                let color = Color::hex(0x30a46c);
                if *eighths >= 8 {
                    self.fill_path(ellipse(center, radius, radius), color);
                    self.check(center, area.w * 0.24, white, line);
                    return;
                }
                self.items.push(Primitive::Path {
                    segments: ellipse(center, radius - 0.7, radius - 0.7),
                    fill: Some(white.alpha(0.9)),
                    stroke: Stroke::solid(color, 1.4),
                });
                if *eighths > 0 {
                    let sweep = TAU * f32::from(*eighths) / 8.;
                    self.fill_path(pie(center, radius * 0.72, sweep), color);
                }
            }
            Icon::Flag(flag) => {
                let x = area.x + area.w * 0.24;
                let top = area.y + area.h * 0.1;
                let pole = vec![
                    Segment::Move(pt(x, top)),
                    Segment::Line(pt(x, area.bottom() - area.h * 0.06)),
                ];
                self.stroke_path(pole, Stroke::solid(flag.color(), line));
                let cloth = polygon(&[
                    pt(x, top),
                    pt(area.right() - area.w * 0.06, top + area.h * 0.24),
                    pt(x, top + area.h * 0.5),
                ]);
                self.fill_path(cloth, flag.color());
            }
            Icon::Star => {
                let points: Vec<Point> = (0..10)
                    .map(|i| {
                        let r = if i % 2 == 0 { radius } else { radius * 0.45 };
                        let angle = i as f32 * PI / 5. - FRAC_PI_2;
                        center.offset(angle.cos() * r, angle.sin() * r)
                    })
                    .collect();
                self.fill_path(polygon(&points), Color::hex(0xf5b301));
            }
            Icon::Sticker(emoji) => {
                let size = area.w * 0.86;
                self.items.push(Primitive::Text(TextRun {
                    at: pt(area.x, area.y + area.h * 0.8),
                    text: emoji.clone(),
                    size,
                    bold: false,
                    italic: false,
                    strike: false,
                    color: ink,
                    width: area.w,
                }));
            }
            Icon::Note => {
                let page = Rect::centered(center, area.w * 0.66, area.h * 0.8);
                self.items.push(Primitive::Rect {
                    rect: page,
                    radius: 2.,
                    fill: None,
                    stroke: Stroke::solid(ink.alpha(0.75), 1.2),
                });
                for step in 1..=3 {
                    let y = page.y + page.h * step as f32 / 4.;
                    let path = vec![
                        Segment::Move(pt(page.x + page.w * 0.22, y)),
                        Segment::Line(pt(page.right() - page.w * 0.22, y)),
                    ];
                    self.stroke_path(path, Stroke::solid(ink.alpha(0.75), 1.1));
                }
            }
            Icon::Jump => {
                // An arrow into a frame.
                let r = area.w * 0.32;
                let frame = Rect::centered(center.offset(r * 0.35, 0.), r * 1.3, r * 2.2);
                self.items.push(Primitive::Rect {
                    rect: frame,
                    radius: 2.5,
                    fill: None,
                    stroke: Stroke::solid(ink.alpha(0.75), 1.3),
                });
                let tip = center.offset(r * 0.45, 0.);
                let shaft = vec![
                    Segment::Move(center.offset(-r * 1.3, 0.)),
                    Segment::Line(tip),
                ];
                let head = vec![
                    Segment::Move(tip.offset(-r * 0.6, -r * 0.6)),
                    Segment::Line(tip),
                    Segment::Line(tip.offset(-r * 0.6, r * 0.6)),
                ];
                self.stroke_path(shaft, Stroke::solid(ink.alpha(0.8), 1.6));
                self.stroke_path(head, Stroke::solid(ink.alpha(0.8), 1.6));
            }
            Icon::File => self.paper_clip(center, area.w * 0.4, ink),
            Icon::Link => {
                let r = area.w * 0.26;
                let tip = center.offset(r, -r);
                let shaft = vec![Segment::Move(center.offset(-r, r)), Segment::Line(tip)];
                let head = vec![
                    Segment::Move(tip.offset(-r * 1.3, 0.)),
                    Segment::Line(tip),
                    Segment::Line(tip.offset(0., r * 1.3)),
                ];
                self.stroke_path(shaft, Stroke::solid(ink.alpha(0.8), 1.6));
                self.stroke_path(head, Stroke::solid(ink.alpha(0.8), 1.6));
            }
        }
    }

    fn paper_clip(&mut self, center: Point, r: f32, ink: Color) {
        let at = |x: f32, y: f32| center.offset(x * r, y * r);
        let path = vec![
            Segment::Move(at(0.55, -0.45)),
            Segment::Line(at(0.55, 0.45)),
            Segment::Cubic(at(0.55, 1.15), at(-0.55, 1.15), at(-0.55, 0.45)),
            Segment::Line(at(-0.55, -0.6)),
            Segment::Cubic(at(-0.55, -1.1), at(0.2, -1.1), at(0.2, -0.6)),
            Segment::Line(at(0.2, 0.35)),
            Segment::Cubic(at(0.2, 0.65), at(-0.2, 0.65), at(-0.2, 0.35)),
            Segment::Line(at(-0.2, -0.4)),
        ];
        self.stroke_path(path, Stroke::solid(ink.alpha(0.8), 1.4));
    }

    fn check(&mut self, center: Point, r: f32, color: Color, width: f32) {
        let path = vec![
            Segment::Move(center.offset(-r, 0.)),
            Segment::Line(center.offset(-r * 0.25, r * 0.75)),
            Segment::Line(center.offset(r, -r * 0.7)),
        ];
        self.stroke_path(path, Stroke::solid(color, width));
    }
}

/// Resolved colours of one topic.
pub(crate) struct Look {
    pub fill: Option<Color>,
    pub stroke: Option<Stroke>,
    pub text: Color,
}

impl Look {
    fn of(theme: &Theme, node: &Node, style: &crate::model::TopicStyle) -> Look {
        let color = node.color;
        let width = if node.depth == 0 { 2.4 } else { 1.6 };
        let (fill, stroke) = match theme.level(node.depth).paint {
            Paint::Filled => (Some(color), None),
            Paint::Tinted => {
                let amount = if theme.is_dark() { 0.22 } else { 0.13 };
                (Some(theme.background.mix(color, amount)), None)
            }
            Paint::Outlined => {
                let fill = theme.background.mix(color, 0.06);
                (Some(fill), Stroke::solid(color, width))
            }
            Paint::Bare => (None, None),
        };
        let fill = style.fill.or(fill);
        let text = match (style.text, fill) {
            (Some(text), _) => text,
            (None, Some(fill)) if style.fill.is_some() || fill == color => fill.readable_text(),
            _ => theme.text,
        };
        Look { fill, stroke, text }
    }
}

/// Foot on the spine and tip at the topic for a fish bone.
fn bone_line(node: &Node, spine: f32) -> (Point, Point) {
    let rect = &node.rect;
    let edge = if rect.center().y < spine {
        rect.bottom()
    } else {
        rect.y
    };
    let x = rect.center().x;
    let foot = pt(x - (edge - spine).abs() * BONE_SLANT, spine);
    (foot, pt(x, edge))
}

/// A pie slice starting at twelve o'clock.
fn pie(center: Point, radius: f32, sweep: f32) -> Vec<Segment> {
    let steps = (sweep / 0.15).ceil().max(1.) as usize;
    let mut points = vec![center];
    points.extend((0..=steps).map(|step| {
        let angle = sweep * step as f32 / steps as f32 - FRAC_PI_2;
        center.offset(angle.cos() * radius, angle.sin() * radius)
    }));
    polygon(&points)
}

/// A polyline with rounded corners.
pub(crate) fn rounded_elbow(points: &[Point], radius: f32) -> Vec<Segment> {
    let mut segments = vec![Segment::Move(points[0])];
    for corner in points.windows(3) {
        let [a, b, c] = [corner[0], corner[1], corner[2]];
        let r = radius.min(a.distance(b) / 2.).min(b.distance(c) / 2.);
        if r < 0.5 {
            segments.push(Segment::Line(b));
            continue;
        }
        let enter = b.lerp(a, r / a.distance(b));
        let leave = b.lerp(c, r / b.distance(c));
        segments.push(Segment::Line(enter));
        segments.push(Segment::Cubic(
            enter.lerp(b, 0.55),
            leave.lerp(b, 0.55),
            leave,
        ));
    }
    segments.push(Segment::Line(points[points.len() - 1]));
    segments
}
