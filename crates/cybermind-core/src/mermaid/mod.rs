//! Mermaid flowcharts as text: reading and writing them, and applying a text
//! to a diagram that exists already.

mod apply;
mod read;
mod scan;
mod text;
mod write;

use crate::color::Color;
use crate::diagram::{Connector, Direction};
use crate::model::Shape;

pub use read::is_flowchart;
pub(crate) use text::decode;
pub use write::{flowchart, flowchart_of};

/// Name of the class that marks a group as a lane.
const LANE: &str = "lane";

/// What a flowchart text says.
#[derive(Clone, Debug, Default)]
pub struct Flowchart {
    pub title: Option<String>,
    pub direction: Direction,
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colors {
    pub fill: Option<Color>,
    pub text: Option<Color>,
    pub line: Option<Color>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub from: usize,
    pub to: usize,
    pub title: String,
    pub style: Connector,
}
