//! Maps and outlines as diagrams, and links between sheets.

use std::collections::HashMap;

use super::{Direction, Kind};
use crate::model::{Content, Document, Shape, Sheet, TopicId, TopicTree};
use crate::target::Target;

/// The content without what only makes sense in a map.
fn shape_content(content: &Content) -> Content {
    let mut content = content.clone();
    content.structure = None;
    content.collapsed = false;
    content.original = None;
    content.style.shape = content.style.shape.map(Shape::in_diagram);
    content
}

impl Sheet {
    /// A flowchart with a shape for every topic of a branch, joined from
    /// parent to child.
    pub fn flowchart_of(&self, branch: TopicId) -> Sheet {
        let title = self.content(branch).caption().replace('\n', " ");
        let mut sheet = self.empty_diagram(title, Kind::Flowchart);
        sheet.copy_topics(self, &[branch]);
        sheet
    }

    /// A concept map with the topics and relationships of this map.
    pub fn concept_map(&self) -> Sheet {
        let title = self.content(self.root).caption().replace('\n', " ");
        let mut sheet = self.empty_diagram(title, Kind::ConceptMap);
        let roots: Vec<TopicId> = std::iter::once(self.root)
            .chain(self.floating.iter().copied())
            .collect();
        let copies = sheet.copy_topics(self, &roots);
        for line in &self.relationships {
            if let Some(index) = sheet.connect(copies[&line.from], copies[&line.to]) {
                sheet.relationships[index].title = line.title.clone();
            }
        }
        sheet
    }

    fn empty_diagram(&self, title: String, kind: Kind) -> Sheet {
        let mut sheet = Sheet::new_diagram(title, kind);
        sheet.theme = self.theme.clone();
        sheet.own_theme = self.own_theme.clone();
        if let Some(diagram) = &mut sheet.diagram {
            diagram.direction = match kind {
                Kind::ConceptMap => Direction::Right,
                _ => Direction::Down,
            };
        }
        sheet
    }

    fn copy_topics(&mut self, map: &Sheet, roots: &[TopicId]) -> HashMap<TopicId, TopicId> {
        let mut copies = HashMap::new();
        for id in roots.iter().flat_map(|root| map.subtree(*root)) {
            let topic = map.topic(id);
            let tree = TopicTree {
                content: shape_content(&topic.content),
                ..Default::default()
            };
            // Links lead to other copies, which may not be there yet.
            let copy = self.append(self.root, tree);
            copies.insert(id, copy);
            if let Some(parent) = topic.parent.and_then(|parent| copies.get(&parent)) {
                self.connect(*parent, copy);
            }
        }
        for (id, copy) in &copies {
            if let Some(linked) = map.content(*id).linked_topic() {
                let topic = copies.get(&linked).copied();
                let link = topic.map(|topic| Target::Topic { topic });
                self.edit(*copy, |content| content.link = link);
            }
        }
        copies
    }

    /// Adds the topics of outlines as joined shapes, or as participants.
    pub fn add_outlines(&mut self, parent: TopicId, trees: &[TopicTree]) -> Vec<TopicId> {
        let parent = if self.is_sequence() {
            self.root
        } else {
            parent
        };
        let mut added = Vec::new();
        let mut open: Vec<(Option<TopicId>, &TopicTree)> =
            trees.iter().rev().map(|tree| (None, tree)).collect();
        while let Some((from, tree)) = open.pop() {
            let shape = TopicTree {
                content: shape_content(&tree.content),
                ..Default::default()
            };
            let id = self.append(parent, shape);
            added.push(id);
            if let Some(from) = from {
                self.connect(from, id);
            }
            open.extend(tree.children.iter().rev().map(|child| (Some(id), child)));
        }
        added
    }
}

impl Document {
    /// The id for links to a sheet. Ids of deleted sheets that something still
    /// links to are not used again.
    pub fn sheet_id(&mut self, index: usize) -> u64 {
        if self.sheets[index].id == 0 {
            self.sheets[index].id = self.new_sheet_id();
        }
        self.sheets[index].id
    }

    fn new_sheet_id(&mut self) -> u64 {
        // Someone else may add a sheet at the same moment.
        let mut sheets = self.sheets.iter_mut();
        if let Some(id) = sheets.find_map(|sheet| sheet.ids.next_random()) {
            return id;
        }
        let topics = self.sheets.iter().flat_map(|sheet| sheet.topics.values());
        let linked = topics.filter_map(|topic| match topic.content.link {
            Some(Target::Sheet { sheet }) => Some(sheet),
            _ => None,
        });
        let used = self.sheets.iter().map(|sheet| sheet.id).chain(linked);
        // The largest number that JSON tools read exactly is no concern:
        // ids count up from one.
        used.max().unwrap_or(0).saturating_add(1)
    }

    pub fn sheet_with_id(&self, id: u64) -> Option<usize> {
        self.sheets
            .iter()
            .position(|sheet| sheet.id == id && id != 0)
    }

    /// Adds a flowchart of a branch after its sheet and returns its index. The
    /// topic links to it, unless it has a link already.
    pub fn turn_into_flowchart(&mut self, sheet: usize, branch: TopicId) -> usize {
        let index = sheet + 1;
        let chart = self.sheets[sheet].flowchart_of(branch);
        self.sheets.insert(index, chart);
        if self.sheets[sheet].content(branch).link.is_none() {
            let id = self.sheet_id(index);
            self.sheets[sheet].edit(branch, |content| {
                content.link = Some(Target::Sheet { sheet: id });
            });
        }
        index
    }
}
