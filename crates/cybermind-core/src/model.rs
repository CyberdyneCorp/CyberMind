//! The mind map document: sheets, topics and everything attached to them.
//!
//! Topics live in an arena keyed by id. Each one is behind an `Arc`, so cloning
//! a whole sheet (which is how undo works) only bumps reference counts.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::date::Date;
use crate::diagram::{Connector, Diagram, Part, Row};
use crate::ids::Ids;
use crate::original::Original;
use crate::picture::Picture;
use crate::target::Target;
use crate::theme::Theme;

/// 2: links to topics and files, callouts, dates, tables and own themes.
/// 3: diagrams and links to sheets.
/// 4: state, database and class diagrams.
/// 5: sequence diagrams.
pub const FORMAT_VERSION: u32 = 5;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct TopicId(pub u64);

/// How the children of a topic are arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Structure {
    #[default]
    MindMap,
    LogicRight,
    LogicLeft,
    Brace,
    OrgDown,
    OrgUp,
    Tree,
    Timeline,
    Fishbone,
    /// Every level of topics is a column.
    Table,
    /// Topics are rows, and the labels of their subtopics are columns.
    Matrix,
}

impl Structure {
    pub const ALL: [Structure; 11] = [
        Structure::MindMap,
        Structure::LogicRight,
        Structure::LogicLeft,
        Structure::Brace,
        Structure::OrgDown,
        Structure::OrgUp,
        Structure::Tree,
        Structure::Timeline,
        Structure::Fishbone,
        Structure::Table,
        Structure::Matrix,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Structure::MindMap => "Mind Map",
            Structure::LogicRight => "Logic Chart",
            Structure::LogicLeft => "Logic Chart (Left)",
            Structure::Brace => "Brace Map",
            Structure::OrgDown => "Org Chart",
            Structure::OrgUp => "Org Chart (Up)",
            Structure::Tree => "Tree Chart",
            Structure::Timeline => "Timeline",
            Structure::Fishbone => "Fishbone",
            Structure::Table => "Table",
            Structure::Matrix => "Matrix",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Rounded,
    Rectangle,
    Pill,
    Ellipse,
    Diamond,
    Hexagon,
    Underline,
    Plain,
    // Mostly for diagrams.
    Parallelogram,
    ParallelogramBack,
    Trapezoid,
    TrapezoidBack,
    Cylinder,
    Document,
    Subprocess,
    Circle,
    DoubleCircle,
    Flag,
    Note,
    /// A title above rows, see [`crate::diagram::Row`].
    Record,
    /// Where a state diagram begins and ends.
    Start,
    End,
    /// Where states part or come together.
    Bar,
    /// A person who takes part in a sequence.
    Actor,
    /// A group with a border.
    Frame,
    /// A group that shares its length with the lanes next to it.
    Lane,
}

impl Shape {
    /// For the topics of a map.
    pub const ALL: [Shape; 8] = [
        Shape::Rounded,
        Shape::Rectangle,
        Shape::Pill,
        Shape::Ellipse,
        Shape::Diamond,
        Shape::Hexagon,
        Shape::Underline,
        Shape::Plain,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Rounded => "Rounded",
            Shape::Rectangle => "Rectangle",
            Shape::Pill => "Pill",
            Shape::Ellipse => "Ellipse",
            Shape::Diamond => "Diamond",
            Shape::Hexagon => "Hexagon",
            Shape::Underline => "Underline",
            Shape::Plain => "No shape",
            Shape::Parallelogram => "Parallelogram",
            Shape::ParallelogramBack => "Parallelogram (Back)",
            Shape::Trapezoid => "Trapezoid",
            Shape::TrapezoidBack => "Trapezoid (Back)",
            Shape::Cylinder => "Cylinder",
            Shape::Document => "Document",
            Shape::Subprocess => "Subprocess",
            Shape::Circle => "Circle",
            Shape::DoubleCircle => "Double Circle",
            Shape::Flag => "Flag",
            Shape::Note => "Note",
            Shape::Record => "Record",
            Shape::Start => "Start",
            Shape::End => "End",
            Shape::Bar => "Fork / Join",
            Shape::Actor => "Actor",
            Shape::Frame => "Group",
            Shape::Lane => "Lane",
        }
    }
}

/// Per-topic overrides on top of the sheet theme. `None` means "use the theme".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TopicStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Color>,
    /// Colour of the branch: connector lines and the tint of descendants.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
    /// Least size of a shape in a diagram.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<(f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Flag {
    Red,
    Orange,
    Green,
    Blue,
    Purple,
}

impl Flag {
    pub const ALL: [Flag; 5] = [
        Flag::Red,
        Flag::Orange,
        Flag::Green,
        Flag::Blue,
        Flag::Purple,
    ];

    pub fn color(self) -> Color {
        Color::hex(match self {
            Flag::Red => 0xe5484d,
            Flag::Orange => 0xf28b0c,
            Flag::Green => 0x30a46c,
            Flag::Blue => 0x3b82f6,
            Flag::Purple => 0x8e4ec6,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Flag::Red => "red",
            Flag::Orange => "orange",
            Flag::Green => "green",
            Flag::Blue => "blue",
            Flag::Purple => "purple",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Markers {
    /// 1 (highest) to 7.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    /// Eighths of completion, 0 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flag: Option<Flag>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub star: bool,
    /// `Some(done)` turns the topic into a to-do item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<bool>,
    /// Emoji shown in front of the title.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Callout {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

/// What a topic says, independent of where it sits in the tree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Content {
    pub title: String,
    /// Markdown, see [`crate::note`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<Target>,
    /// Speech bubbles on the topic.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub callouts: Vec<Callout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    /// Labels that begin with `@` name people.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<Picture>,
    /// What a class is, such as `interface`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub stereotype: String,
    /// Attributes of an entity or members of a class.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Row>,
    /// What this is in a sequence diagram; without it, a participant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    pub markers: Markers,
    pub style: TopicStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structure: Option<Structure>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

impl Content {
    pub fn titled(title: impl Into<String>) -> Self {
        Content {
            title: title.into(),
            ..Default::default()
        }
    }

    /// The address the topic leads to, or nothing.
    pub fn address(&self) -> &str {
        match &self.link {
            Some(Target::Address(address)) => address,
            _ => "",
        }
    }

    pub fn set_address(&mut self, address: String) {
        self.link = (!address.is_empty()).then_some(Target::Address(address));
    }

    pub fn linked_topic(&self) -> Option<TopicId> {
        match self.link {
            Some(Target::Topic { topic }) => Some(topic),
            _ => None,
        }
    }

    /// Names of the people a task belongs to.
    pub fn people(&self) -> impl Iterator<Item = &str> {
        let names = self.labels.iter().filter_map(|l| person(l));
        names.filter(|name| !name.is_empty())
    }

    /// The column of a [`Structure::Matrix`] the topic belongs to.
    pub fn column(&self) -> &str {
        let mut labels = self.labels.iter();
        labels.find(|l| person(l).is_none()).map_or("", |l| l)
    }

    /// Moves the end along if the task would end before it starts.
    pub fn set_start(&mut self, start: Option<Date>) {
        self.start = start;
        self.due = self
            .due
            .map(|due| start.map_or(due, |start| due.max(start)));
    }

    /// Moves the start along if the task would end before it starts.
    pub fn set_due(&mut self, due: Option<Date>) {
        self.due = due;
        self.start = self
            .start
            .map(|start| due.map_or(start, |due| start.min(due)));
    }

    pub fn has_dates(&self) -> bool {
        self.start.is_some() || self.due.is_some()
    }

    /// Checks what does not depend on other topics.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.image.as_ref().is_none_or(Picture::is_valid),
            "an image has no size"
        );
        ensure!(self.style.size.is_none_or(is_finite), "a size is invalid");
        Ok(())
    }

    /// What to call the topic in text; pictures often have no title.
    pub fn caption(&self) -> &str {
        if self.title.trim().is_empty() && self.image.is_some() {
            "Image"
        } else {
            &self.title
        }
    }
}

/// The name in a label that stands for a person, which can be blank.
pub(crate) fn person(label: &str) -> Option<&str> {
    label.trim_start().strip_prefix('@').map(str::trim)
}

/// A titled frame around consecutive children, `first..=last`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Boundary {
    pub first: TopicId,
    pub last: TopicId,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

/// A bracket over consecutive children that leads to a summary topic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub first: TopicId,
    pub last: TopicId,
    pub topic: TopicId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub id: TopicId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<TopicId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<TopicId>,
    #[serde(flatten)]
    pub content: Content,
    /// Centre of a floating topic, or of a shape that was placed by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<(f32, f32)>,
    /// Centre of a topic that was moved by hand but keeps its parent, seen from
    /// the centre of the parent. Only used by maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boundaries: Vec<Boundary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summaries: Vec<Summary>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub from: TopicId,
    pub to: TopicId,
    #[serde(default)]
    pub title: String,
    /// How it looks in a diagram; all relationships of a map look the same.
    #[serde(default, skip_serializing_if = "Connector::is_plain")]
    pub style: Connector,
    /// Texts at both ends, such as `0..*` between classes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end: String,
    /// Where the middle of a line that was bent by hand is, seen from the
    /// middle between its topics. Only used by maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

impl Topic {
    /// Whether boundaries and summaries cover children, from first to last.
    fn has_sound_ranges(&self) -> bool {
        if self.boundaries.is_empty() && self.summaries.is_empty() {
            return true;
        }
        let children = self.children.iter().enumerate();
        let places: HashMap<TopicId, usize> = children.map(|(at, id)| (*id, at)).collect();
        let covers = |first, last| {
            let ends = (places.get(first), places.get(last));
            matches!(ends, (Some(first), Some(last)) if first <= last)
        };
        self.boundaries.iter().all(|b| covers(&b.first, &b.last))
            && self.summaries.iter().all(|s| covers(&s.first, &s.last))
    }
}

/// Something over the children `first..=last` of a [`TopicTree`].
#[derive(Clone, Debug, PartialEq)]
pub struct Span<T> {
    pub first: usize,
    pub last: usize,
    pub content: T,
    pub original: Option<Arc<Original>>,
}

/// A detached subtree. Importers, templates and the clipboard all speak this.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TopicTree {
    /// The topic this is a copy of, so that links between copies can follow.
    pub copy_of: Option<TopicId>,
    pub content: Content,
    /// Only used by diagrams.
    pub position: Option<(f32, f32)>,
    /// Only used by maps, below the top of the tree.
    pub offset: Option<(f32, f32)>,
    pub children: Vec<TopicTree>,
    /// Titled frames.
    pub boundaries: Vec<Span<String>>,
    pub summaries: Vec<Span<TopicTree>>,
}

impl TopicTree {
    pub fn new(title: impl Into<String>) -> Self {
        TopicTree {
            content: Content::titled(title),
            ..Default::default()
        }
    }

    pub fn with(mut self, children: impl IntoIterator<Item = TopicTree>) -> Self {
        self.children.extend(children);
        self
    }

    /// Forgets links to topics that are not part of the tree. They would lead
    /// to a wrong topic on another sheet.
    pub fn drop_outside_links(&mut self) {
        fn copied(tree: &TopicTree, ids: &mut HashSet<TopicId>) {
            ids.extend(tree.copy_of);
            tree.children.iter().for_each(|child| copied(child, ids));
            let summaries = tree.summaries.iter();
            summaries.for_each(|summary| copied(&summary.content, ids));
        }
        fn clean(tree: &mut TopicTree, ids: &HashSet<TopicId>) {
            let linked = tree.content.linked_topic();
            if linked.is_some_and(|id| !ids.contains(&id)) {
                tree.content.link = None;
            }
            tree.children.iter_mut().for_each(|child| clean(child, ids));
            let summaries = tree.summaries.iter_mut();
            summaries.for_each(|summary| clean(&mut summary.content, ids));
        }
        let mut ids = HashSet::new();
        copied(self, &mut ids);
        clean(self, &ids);
    }

    pub fn count(&self) -> usize {
        1 + self.children.iter().map(TopicTree::count).sum::<usize>()
    }
}

/// Topics that are being added.
#[derive(Default)]
pub(crate) struct Copies {
    pub added: Vec<TopicId>,
    /// The copy of each topic that was copied.
    pub of: HashMap<TopicId, TopicId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub title: String,
    /// Given to sheets that something links to.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u64,
    /// Turns the topics into shapes; without it the sheet is a mind map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<Diagram>,
    pub root: TopicId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub floating: Vec<TopicId>,
    #[serde(with = "topic_list")]
    pub topics: BTreeMap<TopicId, Arc<Topic>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<Relationship>,
    #[serde(default)]
    pub structure: Structure,
    /// Id of a built-in theme.
    #[serde(default)]
    pub theme: String,
    /// The user's own theme, instead of a built-in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_theme: Option<Arc<Theme>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
    #[serde(rename = "next_id")]
    pub ids: Ids,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub version: u32,
    pub sheets: Vec<Sheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<Arc<Original>>,
}

impl Default for Document {
    fn default() -> Self {
        Document::from_sheet(Sheet::from_tree("Map 1", TopicTree::new("Central Topic")))
    }
}

impl Document {
    pub fn from_sheet(sheet: Sheet) -> Self {
        Document {
            version: FORMAT_VERSION,
            sheets: vec![sheet],
            original: None,
        }
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(json: &str) -> Result<Self> {
        let mut document: Document = serde_json::from_str(json)?;
        ensure!(
            document.version <= FORMAT_VERSION,
            "this file was made by a newer version (format {})",
            document.version
        );
        ensure!(!document.sheets.is_empty(), "the file has no sheets");
        for sheet in &mut document.sheets {
            sheet.validate()?;
            if sheet.is_sequence() {
                sheet.pair_activations(std::mem::swap);
            }
        }
        document.version = FORMAT_VERSION;
        Ok(document)
    }
}

fn is_finite((x, y): (f32, f32)) -> bool {
    x.is_finite() && y.is_finite()
}

fn is_zero(id: &u64) -> bool {
    *id == 0
}

/// Topics are stored as a list; the map key would only repeat each topic's id.
mod topic_list {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(
        topics: &BTreeMap<TopicId, Arc<Topic>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(topics.values())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<TopicId, Arc<Topic>>, D::Error> {
        let mut topics = BTreeMap::new();
        for topic in Vec::<Topic>::deserialize(deserializer)? {
            let id = topic.id;
            if topics.insert(id, Arc::new(topic)).is_some() {
                return Err(D::Error::custom(format!("duplicate topic id {}", id.0)));
            }
        }
        Ok(topics)
    }
}

impl Sheet {
    pub fn from_tree(title: impl Into<String>, tree: TopicTree) -> Self {
        let mut sheet = Sheet {
            title: title.into(),
            id: 0,
            diagram: None,
            root: TopicId(0),
            floating: Vec::new(),
            topics: BTreeMap::new(),
            relationships: Vec::new(),
            structure: Structure::default(),
            theme: String::new(),
            own_theme: None,
            original: None,
            ids: Ids::from(1),
        };
        sheet.root = sheet.add_tree(None, tree);
        sheet
    }

    // ---- reading -------------------------------------------------------

    /// The theme the sheet is drawn with.
    pub fn look(&self) -> &Theme {
        match &self.own_theme {
            Some(theme) => theme,
            None => Theme::by_id(&self.theme),
        }
    }

    pub fn get(&self, id: TopicId) -> Option<&Topic> {
        self.topics.get(&id).map(Arc::as_ref)
    }

    /// The topic for an id known to exist in this sheet.
    pub fn topic(&self, id: TopicId) -> &Topic {
        &self.topics[&id]
    }

    pub fn content(&self, id: TopicId) -> &Content {
        &self.topic(id).content
    }

    /// Position among siblings. `None` for the root, floating and summary topics.
    pub fn index_in_parent(&self, id: TopicId) -> Option<usize> {
        let parent = self.get(id)?.parent?;
        self.topic(parent).children.iter().position(|c| *c == id)
    }

    pub fn is_summary(&self, id: TopicId) -> bool {
        self.get(id)
            .and_then(|topic| topic.parent)
            .is_some_and(|parent| self.topic(parent).summaries.iter().any(|s| s.topic == id))
    }

    /// `id` and everything below it, parents first, summaries after children.
    pub fn subtree(&self, id: TopicId) -> Vec<TopicId> {
        let mut found = Vec::new();
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            found.push(id);
            let topic = self.topic(id);
            stack.extend(topic.summaries.iter().rev().map(|s| s.topic));
            stack.extend(topic.children.iter().rev());
        }
        found
    }

    /// All topics in reading order: the main tree, then floating trees.
    pub fn all(&self) -> Vec<TopicId> {
        std::iter::once(self.root)
            .chain(self.floating.iter().copied())
            .flat_map(|id| self.subtree(id))
            .collect()
    }

    /// The branch that is focused on, or all topics.
    pub fn in_focus(&self, focus: Option<TopicId>) -> Vec<TopicId> {
        match focus.filter(|id| self.get(*id).is_some()) {
            Some(id) => self.subtree(id),
            None => self.all(),
        }
    }

    pub fn is_ancestor(&self, ancestor: TopicId, id: TopicId) -> bool {
        self.ancestors(id).contains(&ancestor)
    }

    /// Parents from nearest to furthest.
    pub fn ancestors(&self, id: TopicId) -> Vec<TopicId> {
        let next = |id: &TopicId| self.get(*id).and_then(|topic| topic.parent);
        std::iter::successors(next(&id), next).collect()
    }

    pub fn depth(&self, id: TopicId) -> usize {
        self.ancestors(id).len()
    }

    /// Drops ids whose ancestor is also listed, and ids that no longer exist.
    pub fn topmost(&self, ids: &[TopicId]) -> Vec<TopicId> {
        let set: HashSet<_> = ids.iter().copied().collect();
        self.all()
            .into_iter()
            .filter(|id| set.contains(id))
            .filter(|id| !self.ancestors(*id).iter().any(|a| set.contains(a)))
            .collect()
    }

    /// Done and total to-do items below `id`, not counting `id` itself.
    pub fn task_progress(&self, id: TopicId) -> Option<(usize, usize)> {
        let tasks: Vec<bool> = self
            .subtree(id)
            .into_iter()
            .skip(1)
            .filter_map(|id| self.content(id).markers.task)
            .collect();
        (!tasks.is_empty()).then(|| (tasks.iter().filter(|done| **done).count(), tasks.len()))
    }

    /// Columns of a [`Structure::Matrix`]: those XMind lists, then other
    /// labels as they come up. Topics without a label have a last one.
    pub fn columns(&self, id: TopicId) -> Vec<String> {
        let mut columns = crate::xmind::columns(self.content(id));
        let rows = self.topic(id).children.iter();
        let cells = rows.flat_map(|row| self.topic(*row).children.iter());
        let mut unnamed = false;
        for cell in cells {
            let name = self.content(*cell).column();
            unnamed |= name.is_empty();
            if !name.is_empty() && !columns.iter().any(|column| column == name) {
                columns.push(name.to_owned());
            }
        }
        columns.extend(unnamed.then(String::new));
        columns
    }

    pub fn tree(&self, id: TopicId) -> TopicTree {
        let topic = self.topic(id);
        let index = |id: TopicId| topic.children.iter().position(|c| *c == id);
        TopicTree {
            copy_of: Some(id),
            content: topic.content.clone(),
            position: topic.position,
            offset: topic.offset,
            children: topic.children.iter().map(|c| self.tree(*c)).collect(),
            boundaries: topic
                .boundaries
                .iter()
                .filter_map(|b| {
                    Some(Span {
                        first: index(b.first)?,
                        last: index(b.last)?,
                        content: b.title.clone(),
                        original: b.original.clone(),
                    })
                })
                .collect(),
            summaries: topic
                .summaries
                .iter()
                .filter_map(|s| {
                    Some(Span {
                        first: index(s.first)?,
                        last: index(s.last)?,
                        content: self.tree(s.topic),
                        original: s.original.clone(),
                    })
                })
                .collect(),
        }
    }

    // ---- editing -------------------------------------------------------

    pub fn topic_mut(&mut self, id: TopicId) -> Option<&mut Topic> {
        self.topics.get_mut(&id).map(Arc::make_mut)
    }

    pub fn edit(&mut self, id: TopicId, change: impl FnOnce(&mut Content)) {
        if let Some(topic) = self.topic_mut(id) {
            change(&mut topic.content);
        }
    }

    fn add_tree(&mut self, parent: Option<TopicId>, tree: TopicTree) -> TopicId {
        let mut copies = Copies::default();
        let id = self.add_topics(parent, tree, &mut copies);
        self.redirect_links(&copies);
        id
    }

    /// Adds copies at the end of `parent`, and those of `lines` that join them.
    pub fn paste(
        &mut self,
        parent: TopicId,
        trees: Vec<TopicTree>,
        lines: &[Relationship],
    ) -> Vec<TopicId> {
        self.paste_as(parent, trees, lines, HashMap::new())
    }

    /// `known` has what already stands for topics outside of the trees.
    pub(crate) fn paste_as(
        &mut self,
        parent: TopicId,
        trees: Vec<TopicTree>,
        lines: &[Relationship],
        known: HashMap<TopicId, TopicId>,
    ) -> Vec<TopicId> {
        let mut copies = Copies {
            added: Vec::new(),
            of: known,
        };
        let mut added = Vec::new();
        for tree in trees {
            let id = self.add_topics(Some(parent), tree, &mut copies);
            self.attach(id, parent, usize::MAX);
            added.push(id);
        }
        self.redirect_links(&copies);
        self.redirect_parts(&copies);
        let copy = |line: &Relationship| {
            Some(Relationship {
                from: *copies.of.get(&line.from)?,
                to: *copies.of.get(&line.to)?,
                ..line.clone()
            })
        };
        if !self.is_sequence() {
            self.relationships.extend(lines.iter().filter_map(copy));
        }
        added.retain(|id| self.get(*id).is_some());
        added
    }

    /// Links within the copied topics lead to the copies.
    fn redirect_links(&mut self, copies: &Copies) {
        for new in copies.added.iter().copied() {
            let Some(old) = self.content(new).linked_topic() else {
                continue;
            };
            let topic = copies.of.get(&old).copied().unwrap_or(old);
            let link = self.get(topic).map(|_| Target::Topic { topic });
            self.edit(new, |content| content.link = link);
        }
    }

    fn add_topics(
        &mut self,
        parent: Option<TopicId>,
        tree: TopicTree,
        copies: &mut Copies,
    ) -> TopicId {
        let topics = &self.topics;
        let id = TopicId(self.ids.next(|id| topics.contains_key(&TopicId(id))));
        copies.added.push(id);
        copies.of.extend(tree.copy_of.map(|old| (old, id)));
        let children: Vec<_> = tree
            .children
            .into_iter()
            .map(|child| self.add_topics(Some(id), child, copies))
            .collect();
        let range = |first: usize, last: usize| Some((*children.get(first)?, *children.get(last)?));
        let boundaries = tree
            .boundaries
            .into_iter()
            .filter_map(|span| {
                let (first, last) = range(span.first, span.last)?;
                Some(Boundary {
                    first,
                    last,
                    title: span.content,
                    original: span.original,
                })
            })
            .collect();
        let mut summaries = Vec::new();
        for span in tree.summaries {
            if let Some((first, last)) = range(span.first, span.last) {
                summaries.push(Summary {
                    first,
                    last,
                    topic: self.add_topics(Some(id), span.content, copies),
                    original: span.original,
                });
            }
        }
        let topic = Topic {
            id,
            parent,
            children,
            content: tree.content,
            position: tree.position.filter(|_| self.diagram.is_some()),
            offset: tree.offset.filter(|_| self.diagram.is_none()),
            boundaries,
            summaries,
        };
        self.topics.insert(id, Arc::new(topic));
        id
    }

    /// Inserts a subtree as child number `index` (clamped) of `parent`.
    pub fn insert(&mut self, parent: TopicId, index: usize, tree: TopicTree) -> TopicId {
        let id = self.add_tree(Some(parent), tree);
        self.attach(id, parent, index);
        id
    }

    pub fn append(&mut self, parent: TopicId, tree: TopicTree) -> TopicId {
        self.insert(parent, usize::MAX, tree)
    }

    pub fn insert_floating(&mut self, position: (f32, f32), tree: TopicTree) -> TopicId {
        let id = self.add_tree(None, tree);
        self.float(id, position);
        id
    }

    fn attach(&mut self, id: TopicId, parent: TopicId, index: usize) {
        let in_diagram = self.is_diagram() && !self.is_sequence();
        if let Some(topic) = self.topic_mut(id) {
            topic.parent = Some(parent);
            topic.position = topic.position.filter(|_| in_diagram);
            topic.offset = None;
        }
        if let Some(topic) = self.topic_mut(parent) {
            let index = index.min(topic.children.len());
            topic.children.insert(index, id);
            topic.content.collapsed = false;
        }
    }

    fn float(&mut self, id: TopicId, position: (f32, f32)) {
        if let Some(topic) = self.topic_mut(id) {
            topic.parent = None;
            topic.position = Some(position);
            topic.offset = None;
        }
        self.floating.push(id);
    }

    /// Unlinks a topic from its parent or the floating list, repairing ranges
    /// that ended on it.
    pub(crate) fn detach(&mut self, id: TopicId) {
        self.floating.retain(|f| *f != id);
        let Some(parent) = self.get(id).and_then(|topic| topic.parent) else {
            return;
        };
        let parent = self.topic_mut(parent).expect("parent exists");
        let siblings = parent.children.clone();
        parent.children.retain(|c| *c != id);
        parent.summaries.retain(|s| s.topic != id);
        let shrink = |first: &mut TopicId, last: &mut TopicId| -> bool {
            if *first == id && *last == id {
                return false;
            }
            let at = |id: TopicId| siblings.iter().position(|s| *s == id);
            if *first == id
                && let Some(next) = at(id).and_then(|i| siblings.get(i + 1))
            {
                *first = *next;
            }
            if *last == id
                && let Some(previous) = at(id).and_then(|i| siblings.get(i.checked_sub(1)?))
            {
                *last = *previous;
            }
            true
        };
        parent
            .boundaries
            .retain_mut(|b| shrink(&mut b.first, &mut b.last));
        let mut orphans = Vec::new();
        parent.summaries.retain_mut(|s| {
            let keep = shrink(&mut s.first, &mut s.last);
            if !keep {
                orphans.push(s.topic);
            }
            keep
        });
        for orphan in orphans {
            self.forget(orphan);
        }
    }

    /// Removes a detached subtree from the arena.
    pub(crate) fn forget(&mut self, id: TopicId) {
        self.forget_all(&[id]);
    }

    pub(crate) fn forget_all(&mut self, ids: &[TopicId]) {
        let known = ids.iter().filter(|id| self.get(**id).is_some());
        let gone: HashSet<TopicId> = known.flat_map(|id| self.subtree(*id)).collect();
        self.topics.retain(|id, _| !gone.contains(id));
        let relationships = &mut self.relationships;
        relationships.retain(|r| !gone.contains(&r.from) && !gone.contains(&r.to));
        for topic in self.topics.values_mut() {
            let linked = topic.content.linked_topic();
            if linked.is_some_and(|id| gone.contains(&id)) {
                Arc::make_mut(topic).content.link = None;
            }
        }
    }

    /// Unlinks subtrees and removes them, without a look at what needs them.
    pub(crate) fn discard(&mut self, ids: &[TopicId]) {
        for id in ids {
            self.detach(*id);
        }
        self.forget_all(ids);
    }

    /// Deletes a topic and its subtree. The root cannot be deleted.
    pub fn remove(&mut self, id: TopicId) -> bool {
        self.remove_all(&[id])
    }

    /// Deletes several topics and their subtrees at once.
    pub fn remove_all(&mut self, ids: &[TopicId]) -> bool {
        let can_go = |id: &TopicId| *id != self.root && self.get(*id).is_some();
        let mut ids: Vec<TopicId> = ids.iter().copied().filter(can_go).collect();
        if ids.is_empty() {
            return false;
        }
        let is_sequence = self.is_sequence();
        if is_sequence {
            ids.extend(self.lone_ends(&ids));
        }
        self.discard(&ids);
        if is_sequence {
            self.mend();
        }
        true
    }

    /// Deletes one topic and gives its children to its parent.
    pub fn remove_single(&mut self, id: TopicId) -> bool {
        let (Some(index), Some(parent)) = (
            self.index_in_parent(id),
            self.get(id).and_then(|topic| topic.parent),
        ) else {
            return self.remove(id);
        };
        if self.is_sequence() {
            self.drop_branches(id);
        }
        for (offset, child) in self.topic(id).children.clone().into_iter().enumerate() {
            self.move_to(child, parent, index + 1 + offset);
        }
        self.remove(id)
    }

    /// Moves a subtree. `index` counts the parent's children before the move.
    pub fn move_to(&mut self, id: TopicId, parent: TopicId, index: usize) -> bool {
        let invalid = id == self.root
            || id == parent
            || self.get(id).is_none()
            || self.get(parent).is_none()
            || self.is_ancestor(id, parent)
            || self.is_in_summary_of(parent, id);
        if invalid {
            return false;
        }
        let mut index = index;
        if self.topic(id).parent == Some(parent)
            && self.index_in_parent(id).is_some_and(|old| old < index)
        {
            index -= 1;
        }
        self.detach(id);
        self.attach(id, parent, index);
        true
    }

    /// Whether `topic` belongs to a summary that covers only `covered`, and so
    /// goes away together with it.
    fn is_in_summary_of(&self, topic: TopicId, covered: TopicId) -> bool {
        let parent = self.get(covered).and_then(|topic| topic.parent);
        let summaries = parent.map_or(&[][..], |parent| &self.topic(parent).summaries);
        summaries.iter().any(|summary| {
            let only = (summary.first, summary.last) == (covered, covered);
            only && (summary.topic == topic || self.is_ancestor(summary.topic, topic))
        })
    }

    /// Turns a topic into a floating one at `position`, or moves a floating one.
    pub fn move_floating(&mut self, id: TopicId, position: (f32, f32)) -> bool {
        if id == self.root || self.get(id).is_none() {
            return false;
        }
        self.detach(id);
        self.float(id, position);
        true
    }

    /// Moves a topic with everything below it and keeps its parent. Without an
    /// offset it goes back to its automatic place.
    pub fn move_beside_parent(&mut self, id: TopicId, offset: Option<(f32, f32)>) -> bool {
        let has_parent = self.get(id).is_some_and(|topic| topic.parent.is_some());
        if self.is_diagram() || !has_parent {
            return false;
        }
        self.topic_mut(id).expect("topic exists").offset = offset;
        true
    }

    /// Puts a new topic between `id` and its parent.
    pub fn insert_parent(&mut self, id: TopicId, content: Content) -> Option<TopicId> {
        let parent = self.get(id)?.parent?;
        let index = self.index_in_parent(id)?;
        let tree = TopicTree {
            content,
            ..Default::default()
        };
        let offset = self.topic(id).offset;
        let inserted = self.insert(parent, index, tree);
        self.move_beside_parent(inserted, offset);
        // Boundaries and summaries go on with the new topic, or those that
        // cover only `id` would go away.
        let above = self.topic_mut(parent)?;
        let frames = above.boundaries.iter_mut();
        let frames = frames.map(|frame| (&mut frame.first, &mut frame.last));
        let summaries = above.summaries.iter_mut();
        let summaries = summaries.map(|summary| (&mut summary.first, &mut summary.last));
        for end in frames.chain(summaries).flat_map(<[_; 2]>::from) {
            if *end == id {
                *end = inserted;
            }
        }
        self.move_to(id, inserted, 0);
        Some(inserted)
    }

    /// Makes a topic lead to another one.
    pub fn link_topics(&mut self, from: TopicId, to: TopicId) -> bool {
        let possible = from != to && self.get(from).is_some() && self.get(to).is_some();
        if possible {
            self.edit(from, |c| c.link = Some(Target::Topic { topic: to }));
        }
        possible
    }

    /// Consecutive siblings covered by `ids`, if they all share one parent.
    pub fn sibling_range(&self, ids: &[TopicId]) -> Option<(TopicId, TopicId, TopicId)> {
        let parent = self.get(*ids.first()?)?.parent?;
        let mut indices = Vec::new();
        for id in ids {
            if self.get(*id)?.parent != Some(parent) {
                return None;
            }
            indices.push(self.index_in_parent(*id)?);
        }
        let children = &self.topic(parent).children;
        let (first, last) = (indices.iter().min()?, indices.iter().max()?);
        Some((parent, children[*first], children[*last]))
    }

    pub fn add_boundary(&mut self, ids: &[TopicId]) -> bool {
        let Some((parent, first, last)) = self.sibling_range(ids) else {
            return false;
        };
        let parent = self.topic_mut(parent).expect("parent exists");
        parent.boundaries.push(Boundary {
            first,
            last,
            title: String::new(),
            original: None,
        });
        true
    }

    pub fn add_summary(&mut self, ids: &[TopicId], title: &str) -> Option<TopicId> {
        let (parent, first, last) = self.sibling_range(ids)?;
        let topic = self.add_tree(Some(parent), TopicTree::new(title));
        let summary = Summary {
            first,
            last,
            topic,
            original: None,
        };
        self.topic_mut(parent)?.summaries.push(summary);
        Some(topic)
    }

    pub fn relate(&mut self, from: TopicId, to: TopicId) -> bool {
        let exists = |r: &Relationship| (r.from, r.to) == (from, to);
        if from == to
            || self.get(from).is_none()
            || self.get(to).is_none()
            || self.relationships.iter().any(exists)
        {
            return false;
        }
        self.relationships.push(Relationship {
            from,
            to,
            ..Relationship::default()
        });
        true
    }

    pub fn sort_children(&mut self, id: TopicId) {
        let Some(topic) = self.get(id) else { return };
        let mut children = topic.children.clone();
        children.sort_by_cached_key(|c| self.content(*c).title.to_lowercase());
        let topic = self.topic_mut(id).expect("topic exists");
        topic.children = children;
        // Ranges are defined by sibling order, which no longer holds.
        topic.boundaries.clear();
        let summaries = std::mem::take(&mut topic.summaries);
        for summary in summaries {
            self.forget(summary.topic);
        }
    }

    /// Collapses everything below `level` (0 = root) and expands what is above.
    pub fn collapse_to_level(&mut self, level: Option<usize>) {
        for id in self.all() {
            let collapse = level.is_some_and(|level| self.depth(id) >= level)
                && !self.topic(id).children.is_empty();
            if self.content(id).collapsed != collapse {
                self.edit(id, |content| content.collapsed = collapse);
            }
        }
    }

    /// Expands every ancestor so the topic is on screen.
    pub fn reveal(&mut self, id: TopicId) {
        for ancestor in self.ancestors(id) {
            if self.content(ancestor).collapsed {
                self.edit(ancestor, |content| content.collapsed = false);
            }
        }
    }

    // ---- checking ------------------------------------------------------

    /// Checks everything the rest of the code assumes, so that a damaged or
    /// hostile file is rejected instead of hanging or crashing the editor.
    pub fn validate(&self) -> Result<()> {
        ensure!(self.get(self.root).is_some(), "the root topic is missing");
        ensure!(
            self.ids.are_sound(),
            "the topics have ids that are too large"
        );
        self.look().validate()?;
        let mut seen = HashSet::new();
        let roots = std::iter::once(self.root).chain(self.floating.iter().copied());
        let mut stack: Vec<(TopicId, Option<TopicId>)> = roots.map(|id| (id, None)).collect();
        while let Some((id, parent)) = stack.pop() {
            let Some(topic) = self.get(id) else {
                bail!("topic {} is referenced but missing", id.0);
            };
            ensure!(seen.insert(id), "topic {} appears twice", id.0);
            ensure!(topic.parent == parent, "topic {} has a wrong parent", id.0);
            ensure!(self.ids.covers(id.0), "topic {} has an invalid id", id.0);
            ensure!(
                topic.has_sound_ranges(),
                "topic {} has a boundary or summary over missing topics",
                id.0
            );
            let content = topic.content.validate();
            content.with_context(|| format!("topic {} is damaged", id.0))?;
            let linked = topic.content.linked_topic();
            ensure!(
                linked.is_none_or(|id| self.get(id).is_some()),
                "topic {} links to a missing topic",
                id.0
            );
            ensure!(
                topic.position.is_none_or(is_finite) && topic.offset.is_none_or(is_finite),
                "topic {} has an invalid position",
                id.0
            );
            stack.extend(topic.children.iter().map(|c| (*c, Some(id))));
            stack.extend(topic.summaries.iter().map(|s| (s.topic, Some(id))));
        }
        ensure!(seen.len() == self.topics.len(), "some topics are orphaned");
        for id in &self.floating {
            ensure!(
                self.topic(*id).position.is_some(),
                "floating topic {} has no position",
                id.0
            );
        }
        let linked = |r: &Relationship| seen.contains(&r.from) && seen.contains(&r.to);
        ensure!(
            self.relationships.iter().all(linked),
            "a relationship points to a missing topic"
        );
        let mut bends = self.relationships.iter().filter_map(|line| line.bend);
        ensure!(bends.all(is_finite), "a relationship has an invalid bend");
        ensure!(
            self.diagram.is_none() || self.is_sound_diagram(),
            "the diagram has parts that only maps can have"
        );
        Ok(())
    }
}
