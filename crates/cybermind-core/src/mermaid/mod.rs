//! Diagrams as Mermaid text: reading and writing them, and applying a text to
//! a diagram that exists already. Every kind of diagram has its own dialect.

mod apply;
mod class;
mod entity;
mod kanban;
mod lines;
mod read;
mod scan;
mod sequence;
mod state;
mod text;
mod write;

use crate::color::Color;
use crate::diagram::{Connector, Direction, Kind, Part, Row};
use crate::model::Shape;

pub use kanban::kanban;
pub use read::is_diagram_text;
pub(crate) use text::decode;
pub use write::{text, text_of};

/// Name of the class that marks a group as a lane.
const LANE: &str = "lane";

/// What a text says.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    pub kind: Kind,
    pub title: Option<String>,
    pub direction: Direction,
    /// Whether the messages of a sequence have numbers.
    pub numbered: bool,
    /// Groups come before their members.
    pub steps: Vec<Step>,
    pub lines: Vec<Line>,
    /// Lines that were left out, with their numbers.
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    /// How the text refers to it.
    pub name: String,
    pub title: Option<String>,
    pub shape: Option<Shape>,
    /// Index of the group it is in.
    pub group: Option<usize>,
    pub colors: Colors,
    pub stereotype: String,
    pub rows: Vec<Row>,
    /// What it is in a sequence. Refers to other steps by index.
    pub part: Option<Part<usize>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors {
    pub fill: Option<Color>,
    pub text: Option<Color>,
    pub line: Option<Color>,
}

#[derive(Clone, Debug, Default)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub title: String,
    pub style: Connector,
    /// At the ends of the line.
    pub start: String,
    pub end: String,
}
