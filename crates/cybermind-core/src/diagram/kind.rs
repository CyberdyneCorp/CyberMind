//! What every kind of diagram offers. The model is the same for all of them.

use serde::{Deserialize, Serialize};

use super::{Connector, LineKind, Mark};
use crate::model::Shape;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Flowchart,
    ConceptMap,
    State,
    Entity,
    Class,
    Sequence,
}

/// Relations between classes. The part is at the end of a composition or
/// aggregation, the general class at the end of an inheritance.
pub const RELATIONS: [(&str, Connector); 6] = [
    (
        "Association",
        ends(LineKind::Solid, Mark::None, Mark::Arrow),
    ),
    (
        "Inheritance",
        ends(LineKind::Solid, Mark::None, Mark::Triangle),
    ),
    (
        "Realization",
        ends(LineKind::Dashed, Mark::None, Mark::Triangle),
    ),
    (
        "Composition",
        ends(LineKind::Solid, Mark::Diamond, Mark::None),
    ),
    (
        "Aggregation",
        ends(LineKind::Solid, Mark::HollowDiamond, Mark::None),
    ),
    (
        "Dependency",
        ends(LineKind::Dashed, Mark::None, Mark::Arrow),
    ),
];

const fn ends(line: LineKind, start: Mark, end: Mark) -> Connector {
    Connector {
        line,
        start,
        end,
        route: super::Route::Curved,
    }
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Flowchart,
        Kind::ConceptMap,
        Kind::State,
        Kind::Entity,
        Kind::Class,
        Kind::Sequence,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Flowchart => "Flowchart",
            Kind::ConceptMap => "Concept Map",
            Kind::State => "State Diagram",
            Kind::Entity => "Database Diagram",
            Kind::Class => "Class Diagram",
            Kind::Sequence => "Sequence Diagram",
        }
    }

    /// Of shapes that name none.
    pub fn shape(self) -> Shape {
        match self {
            Kind::Flowchart | Kind::Sequence => Shape::Rectangle,
            Kind::ConceptMap | Kind::State => Shape::Rounded,
            Kind::Entity | Kind::Class => Shape::Record,
        }
    }

    /// Shapes to choose from, most common first.
    pub fn shapes(self) -> &'static [Shape] {
        match self {
            Kind::Flowchart | Kind::ConceptMap => &Shape::STEPS,
            Kind::State => &[
                Shape::Rounded,
                Shape::Start,
                Shape::End,
                Shape::Diamond,
                Shape::Bar,
                Shape::Note,
            ],
            Kind::Entity => &[Shape::Record],
            Kind::Class => &[Shape::Record, Shape::Note],
            Kind::Sequence => &[Shape::Rectangle, Shape::Actor],
        }
    }

    /// What a shape means here.
    pub fn shape_name(self, shape: Shape) -> &'static str {
        match (self, shape) {
            (Kind::State, Shape::Rounded) => "State",
            (Kind::State, Shape::Diamond) => "Choice",
            (Kind::Entity, Shape::Record) => "Entity",
            (Kind::Class, Shape::Record) => "Class",
            (Kind::Sequence, Shape::Rectangle) => "Participant",
            _ => shape.step_name(),
        }
    }

    /// Shapes for groups to choose from.
    pub fn groups(self) -> &'static [Shape] {
        match self {
            Kind::Flowchart | Kind::ConceptMap => &[Shape::Frame, Shape::Lane],
            Kind::State | Kind::Class | Kind::Sequence => &[Shape::Frame],
            Kind::Entity => &[],
        }
    }

    /// Whether shapes have rows with attributes or members.
    pub fn has_rows(self) -> bool {
        matches!(self, Kind::Entity | Kind::Class)
    }

    /// The look of new connectors.
    pub fn connector(self) -> Connector {
        match self {
            Kind::Entity => ends(LineKind::Solid, Mark::One, Mark::ZeroOrMore),
            _ => Connector::default(),
        }
    }

    /// Line ends to choose from.
    pub fn marks(self) -> &'static [Mark] {
        match self {
            Kind::Flowchart | Kind::ConceptMap => {
                &[Mark::None, Mark::Arrow, Mark::Circle, Mark::Cross]
            }
            Kind::State => &[Mark::Arrow],
            Kind::Entity => &[
                Mark::One,
                Mark::ZeroOrOne,
                Mark::OneOrMore,
                Mark::ZeroOrMore,
            ],
            Kind::Class => &[
                Mark::None,
                Mark::Arrow,
                Mark::Triangle,
                Mark::Diamond,
                Mark::HollowDiamond,
                Mark::Circle,
            ],
            Kind::Sequence => &[],
        }
    }

    /// Whether a note is joined to what it is about, and is no step itself.
    pub fn notes_are_remarks(self) -> bool {
        matches!(self, Kind::State | Kind::Class)
    }

    /// Whether a shape becomes a group when others are put into it.
    pub fn nests(self, shape: Shape) -> bool {
        self == Kind::State && shape == Shape::Rounded
    }
}
