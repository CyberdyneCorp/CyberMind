//! Diagrams: sheets whose topics are shapes. Topics below the hidden root are
//! the shapes of the diagram, topics below a shape are the members of a group,
//! and relationships are the connectors.

mod convert;
mod kind;
pub(crate) mod layers;
pub(crate) mod layout;
mod paint;
mod route;
pub(crate) mod rows;
pub(crate) mod sequence;

use serde::{Deserialize, Serialize};

use crate::layout::{Dir, Layout};
use crate::model::{Relationship, Shape, Sheet, TopicId, TopicTree};

pub use kind::{Kind, RELATIONS};
pub use route::{Drawn, Route as Path};
pub use rows::{Access, Key, Row, Scope};
pub use sequence::{Fragment, Lifeline, Message, Part, Side, Slot, step};

/// Where a diagram goes from its first shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

impl Direction {
    pub const ALL: [Direction; 4] = [
        Direction::Down,
        Direction::Right,
        Direction::Up,
        Direction::Left,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Direction::Down => "Down",
            Direction::Up => "Up",
            Direction::Right => "Right",
            Direction::Left => "Left",
        }
    }

    pub fn dir(self) -> Dir {
        match self {
            Direction::Down => Dir::Down,
            Direction::Up => Dir::Up,
            Direction::Right => Dir::Right,
            Direction::Left => Dir::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Diagram {
    pub kind: Kind,
    pub direction: Direction,
    /// Whether the messages of a sequence diagram have numbers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub numbered: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LineKind {
    #[default]
    Solid,
    Dashed,
    Thick,
}

impl LineKind {
    pub const ALL: [LineKind; 3] = [LineKind::Solid, LineKind::Dashed, LineKind::Thick];

    pub fn name(self) -> &'static str {
        match self {
            LineKind::Solid => "Solid",
            LineKind::Dashed => "Dashed",
            LineKind::Thick => "Thick",
        }
    }
}

/// What is at the end of a connector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    #[default]
    None,
    Arrow,
    Circle,
    Cross,
    // Of classes.
    Triangle,
    Diamond,
    HollowDiamond,
    // How many entities there are at this end.
    One,
    ZeroOrOne,
    OneOrMore,
    ZeroOrMore,
}

impl Mark {
    pub fn name(self) -> &'static str {
        match self {
            Mark::None => "None",
            Mark::Arrow => "Arrow",
            Mark::Circle => "Circle",
            Mark::Cross => "Cross",
            Mark::Triangle => "Triangle",
            Mark::Diamond => "Diamond",
            Mark::HollowDiamond => "Hollow Diamond",
            Mark::One => "Exactly One",
            Mark::ZeroOrOne => "Zero or One",
            Mark::OneOrMore => "One or More",
            Mark::ZeroOrMore => "Zero or More",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    #[default]
    Curved,
    Straight,
    Elbow,
}

impl Route {
    pub const ALL: [Route; 3] = [Route::Curved, Route::Straight, Route::Elbow];

    pub fn name(self) -> &'static str {
        match self {
            Route::Curved => "Curved",
            Route::Straight => "Straight",
            Route::Elbow => "Right-angled",
        }
    }
}

/// The look of a connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connector {
    pub line: LineKind,
    pub start: Mark,
    pub end: Mark,
    pub route: Route,
}

impl Default for Connector {
    fn default() -> Self {
        Connector {
            line: LineKind::Solid,
            start: Mark::None,
            end: Mark::Arrow,
            route: Route::Curved,
        }
    }
}

impl Connector {
    /// From a note to what it is about.
    pub const REMARK: Connector = Connector {
        line: LineKind::Dashed,
        start: Mark::None,
        end: Mark::None,
        route: Route::Curved,
    };

    pub fn is_plain(&self) -> bool {
        *self == Connector::default()
    }
}

impl Shape {
    /// The steps of a flowchart, most common first. Groups are made in
    /// another way.
    pub const STEPS: [Shape; 17] = [
        Shape::Rectangle,
        Shape::Rounded,
        Shape::Pill,
        Shape::Diamond,
        Shape::Parallelogram,
        Shape::Cylinder,
        Shape::Document,
        Shape::Subprocess,
        Shape::Hexagon,
        Shape::Circle,
        Shape::Note,
        Shape::DoubleCircle,
        Shape::ParallelogramBack,
        Shape::Trapezoid,
        Shape::TrapezoidBack,
        Shape::Flag,
        Shape::Plain,
    ];

    /// What the shape means in a flowchart.
    pub fn step_name(self) -> &'static str {
        match self {
            Shape::Rectangle => "Process",
            Shape::Rounded => "Step",
            Shape::Pill => "Start / End",
            Shape::Diamond => "Decision",
            Shape::Parallelogram => "Input / Output",
            Shape::ParallelogramBack => "Output",
            Shape::Cylinder => "Database",
            Shape::Hexagon => "Preparation",
            Shape::Circle => "Connection",
            Shape::DoubleCircle => "Stop",
            Shape::Trapezoid => "Manual Input",
            Shape::TrapezoidBack => "Manual Work",
            Shape::Plain => "Text",
            other => other.name(),
        }
    }

    /// Shapes that are signs and show no title.
    pub fn is_sign(self) -> bool {
        matches!(self, Shape::Start | Shape::End | Shape::Bar)
    }

    pub fn is_group(self) -> bool {
        matches!(self, Shape::Frame | Shape::Lane)
    }

    /// Topics have two shapes that diagrams do not.
    pub fn in_diagram(self) -> Shape {
        match self {
            Shape::Ellipse => Shape::Pill,
            Shape::Underline => Shape::Plain,
            other => other,
        }
    }
}

/// Whether a place or size in a diagram is far enough for any drawing, and near
/// enough to calculate with.
pub fn is_near((x, y): (f32, f32)) -> bool {
    x.abs() <= 1e6 && y.abs() <= 1e6
}

/// How several shapes are lined up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// Equal gaps from left to right.
    Across,
    /// Equal gaps from top to bottom.
    Down,
}

impl Sheet {
    /// An empty diagram.
    pub fn new_diagram(title: impl Into<String>, kind: Kind) -> Sheet {
        let title = title.into();
        let mut sheet = Sheet::from_tree(title.clone(), TopicTree::new(title));
        sheet.diagram = Some(Diagram {
            kind,
            ..Diagram::default()
        });
        sheet
    }

    pub fn is_diagram(&self) -> bool {
        self.diagram.is_some()
    }

    /// All shapes and groups, groups before their members.
    pub fn shapes(&self) -> Vec<TopicId> {
        self.subtree(self.root).split_off(1)
    }

    /// Whether a shape of a diagram is a group.
    pub fn is_group(&self, id: TopicId) -> bool {
        if self.is_sequence() {
            return self.fragment(id).is_some();
        }
        let topic = self.topic(id);
        !topic.children.is_empty() || topic.content.style.shape.is_some_and(Shape::is_group)
    }

    pub fn is_lane(&self, id: TopicId) -> bool {
        self.content(id).style.shape == Some(Shape::Lane)
    }

    /// The shape something in a diagram is drawn with.
    pub fn shape_of(&self, id: TopicId) -> Shape {
        let shape = self.content(id).style.shape;
        if self.is_group(id) {
            let own = shape.filter(|s| s.is_group() && !self.is_sequence());
            return own.unwrap_or(Shape::Frame);
        }
        if self.is_sequence() {
            return sequence::shape(self.content(id));
        }
        let kind = self.diagram.unwrap_or_default().kind;
        shape.unwrap_or(kind.shape())
    }

    /// Shapes that are not groups, at or below `ids`.
    fn leaves(&self, ids: &[TopicId]) -> Vec<TopicId> {
        let all = self.topmost(ids).into_iter();
        let all = all.flat_map(|id| self.subtree(id));
        all.filter(|id| self.topic(*id).children.is_empty())
            .collect()
    }

    /// Joins two shapes, or one with itself, and returns the connector's index.
    pub fn connect(&mut self, from: TopicId, to: TopicId) -> Option<usize> {
        let kind = self.diagram.unwrap_or_default().kind;
        if kind == Kind::Sequence {
            // Messages are steps.
            return None;
        }
        // Mermaid has no relations with namespaces.
        let joins = |id: TopicId| kind != Kind::Class || !self.is_group(id);
        let known = |id: TopicId| id != self.root && self.get(id).is_some() && joins(id);
        if !known(from) || !known(to) {
            return None;
        }
        let is_note = |id: TopicId| self.shape_of(id) == Shape::Note;
        let style = if kind.notes_are_remarks() && (is_note(from) || is_note(to)) {
            Connector::REMARK
        } else {
            kind.connector()
        };
        self.relationships.push(Relationship {
            from,
            to,
            style,
            ..Relationship::default()
        });
        Some(self.relationships.len() - 1)
    }

    /// Moves shapes and everything in them, and keeps them there.
    pub fn shift(&mut self, ids: &[TopicId], by: (f32, f32), layout: &Layout) {
        for id in self.leaves(ids) {
            let Some(node) = layout.nodes.get(&id) else {
                continue;
            };
            let center = node.rect.center().offset(by.0, by.1);
            if let Some(topic) = self.topic_mut(id) {
                topic.position = Some((center.x, center.y));
            }
        }
    }

    /// Forgets where shapes were put by hand.
    pub fn tidy(&mut self) {
        for id in self.shapes() {
            if self.topic(id).position.is_some()
                && let Some(topic) = self.topic_mut(id)
            {
                topic.position = None;
            }
        }
    }

    /// Puts a group or lane around shapes, inside the group they share.
    pub fn group(&mut self, ids: &[TopicId], shape: Shape) -> Option<TopicId> {
        let ids: Vec<TopicId> = self.topmost(ids);
        let first = *ids.first().filter(|id| **id != self.root)?;
        let mut parents = self.ancestors(first).into_iter();
        let parent = parents.find(|parent| ids.iter().all(|id| self.is_ancestor(*parent, *id)))?;
        // Where the first of them was.
        let index = self
            .topic(parent)
            .children
            .iter()
            .position(|child| *child == first || self.is_ancestor(*child, first))?;
        let mut tree = TopicTree::new("");
        tree.content.style.shape = Some(shape);
        let group = self.insert(parent, index, tree);
        for id in ids {
            self.move_to(id, group, usize::MAX);
        }
        Some(group)
    }

    /// Lines shapes up. Their places are then set by hand.
    pub fn align(&mut self, ids: &[TopicId], how: Align, layout: &Layout) {
        let ids = self.topmost(ids);
        let rects = ids
            .iter()
            .filter_map(|id| Some((*id, layout.nodes.get(id)?.rect)));
        let mut rects: Vec<_> = rects.collect();
        let Some(all) = crate::Rect::union_all(rects.iter().map(|(_, rect)| *rect)) else {
            return;
        };
        let moves: Vec<(TopicId, (f32, f32))> = match how {
            Align::Across | Align::Down => {
                let start = |r: &crate::Rect| if how == Align::Across { r.x } else { r.y };
                let length = |r: &crate::Rect| if how == Align::Across { r.w } else { r.h };
                rects.sort_by(|a, b| start(&a.1).total_cmp(&start(&b.1)));
                let used: f32 = rects.iter().map(|(_, rect)| length(rect)).sum();
                let gap = (length(&all) - used) / (rects.len().max(2) - 1) as f32;
                let mut at = start(&all);
                let step = rects.iter().map(|(id, rect)| {
                    let by = at - start(rect);
                    at += length(rect) + gap;
                    (
                        *id,
                        if how == Align::Across {
                            (by, 0.)
                        } else {
                            (0., by)
                        },
                    )
                });
                step.collect()
            }
            _ => rects
                .iter()
                .map(|(id, rect)| {
                    let by = match how {
                        Align::Left => (all.x - rect.x, 0.),
                        Align::Center => (all.center().x - rect.center().x, 0.),
                        Align::Right => (all.right() - rect.right(), 0.),
                        Align::Top => (0., all.y - rect.y),
                        Align::Middle => (0., all.center().y - rect.center().y),
                        _ => (0., all.bottom() - rect.bottom()),
                    };
                    (*id, by)
                })
                .collect(),
        };
        for (id, by) in moves {
            self.shift(&[id], by, layout);
        }
    }

    pub(crate) fn is_sound_diagram(&self) -> bool {
        let only_shapes = |topic: &crate::Topic| {
            topic.boundaries.is_empty()
                && topic.summaries.is_empty()
                && topic.position.is_none_or(is_near)
                && topic.content.style.size.is_none_or(is_near)
        };
        let hidden = |r: &Relationship| r.from == self.root || r.to == self.root;
        self.floating.is_empty()
            && self.topics.values().all(|topic| only_shapes(topic))
            && !self.relationships.iter().any(hidden)
            && (!self.is_sequence() || self.is_sound_sequence())
    }
}
