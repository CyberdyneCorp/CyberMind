//! What a map contains that CyberMind cannot show.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{
    EQUATION, FILE_LINK, Object, TASK, TOPIC_LINK, items, read, structure_from_class, text,
};
use crate::model::{Content, Document, Markers};

/// Found while opening a file, by kind and how often.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Not shown, but kept and written back to XMind files.
    pub hidden: BTreeMap<&'static str, usize>,
    /// Not in the document any more.
    pub lost: BTreeMap<&'static str, usize>,
    /// Lines of a text that were left out.
    pub skipped: Vec<String>,
}

impl Report {
    pub(super) fn new(document: &Document, lost: Vec<&'static str>) -> Self {
        let topics = document.sheets.iter().flat_map(|s| s.topics.values());
        Report {
            hidden: count(topics.flat_map(|topic| hidden_in(&topic.content))),
            lost: count(lost),
            skipped: Vec::new(),
        }
    }

    pub(crate) fn skipped(lines: Vec<String>) -> Self {
        Report {
            skipped: lines,
            ..Report::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty() && self.lost.is_empty() && self.skipped.is_empty()
    }
}

fn count(kinds: impl IntoIterator<Item = &'static str>) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for kind in kinds {
        *counts.entry(kind).or_default() += 1;
    }
    counts
}

/// Kinds of XMind content a topic carries along without showing them.
pub fn hidden_in(content: &Content) -> Vec<&'static str> {
    let Some(original) = &content.original else {
        return Vec::new();
    };
    let json = &original.json;
    let equation = read::equation(json).is_some();
    let unseen = |extension: &&Value| !(equation && extension["provider"] == EQUATION);
    let extensions = items(json, "extensions").filter(unseen);
    let mut kinds: Vec<_> = extensions.filter_map(extension).collect();
    let callouts = content.callouts.iter().filter_map(|c| c.original.as_ref());
    let with_topics = callouts.filter(|callout| callout.json.contains_key("children"));
    kinds.extend(with_topics.map(|_| "Subtopics of callouts"));
    kinds.extend(link(content.address()));
    let unknown = |marker: &&Value| read::marker(marker) == Markers::default();
    let markers = items(json, "markers").filter(unknown);
    kinds.extend(markers.map(|_| "Other markers"));
    let class = text(json, "structureClass");
    if !class.is_empty() && structure_from_class(&class).is_none() {
        kinds.push("Other structures");
    }
    if content.image.is_none() && !equation && json.contains_key("image") {
        kinds.push("Images in other formats");
    }
    let before = read::content(json);
    if before.note == content.note && has_unknown_formatting(json) {
        kinds.push("Colours and fonts in notes");
    }
    if before.title == content.title && has_rich_title(json) {
        kinds.push("Title formatting");
    }
    kinds
}

fn extension(extension: &Value) -> Option<&'static str> {
    let provider = extension["provider"].as_str()?;
    if provider == TASK {
        const SHOWN: [&str; 4] = ["status", "startDate", "dueDate", "assignees"];
        let content = extension["content"].as_object();
        let more = content.is_some_and(|c| c.keys().any(|key| !SHOWN.contains(&key.as_str())));
        return more.then_some("Task details, such as dependencies");
    }
    let name = provider.to_ascii_lowercase();
    let known = [
        ("math", "Equations"),
        ("equation", "Equations"),
        ("latex", "Equations"),
        ("audio", "Audio notes"),
        ("numbering", "Numbering"),
        // Hints for structures, not content.
        ("org.xmind.ui.map", ""),
        ("org.xmind.ui.skeleton", ""),
        ("spreadsheet", ""),
    ];
    let kind = known.iter().find(|(part, _)| name.contains(part));
    let kind = kind.map_or("Other XMind content", |(_, kind)| kind);
    (!kind.is_empty()).then_some(kind)
}

fn link(link: &str) -> Option<&'static str> {
    if link.starts_with(TOPIC_LINK) {
        Some("Links to other sheets")
    } else if link.starts_with(FILE_LINK) {
        Some("Links to missing files")
    } else if link.starts_with("file:") {
        Some("Links to files")
    } else {
        None
    }
}

fn has_unknown_formatting(json: &Object) -> bool {
    let Some(notes) = json.get("notes") else {
        return false;
    };
    let html = notes["realHTML"]["content"].as_str();
    let html = html.unwrap_or_default().to_ascii_lowercase();
    ["<u>", "<u ", " style=", "<img", "<table"]
        .iter()
        .any(|part| html.contains(part))
}

fn has_rich_title(json: &Object) -> bool {
    let mut runs = items(json, "attributedTitle").filter_map(Value::as_object);
    runs.any(|run| run.keys().any(|key| key != "text"))
}
