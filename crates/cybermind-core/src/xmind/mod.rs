//! XMind workbooks: a zip with `content.json` (XMind 2020 and later) or
//! `content.xml` (XMind 8), which is read but never written.
//!
//! Sheets, topics and lines keep the JSON they were read from as their
//! [`Original`](crate::original::Original). The writer compares what that says
//! with the document and changes only what the user changed.

mod legacy;
mod read;
mod report;
mod theme;
mod write;

use serde_json::{Map, Value};

use crate::model::{Content, Shape, Structure};

pub use read::read;
pub use report::{Report, hidden_in};
pub use write::write;

type Object = Map<String, Value>;

/// The extension that makes a topic a to-do.
const TASK: &str = "org.xmind.ui.task";
const EQUATION: &str = "org.xmind.ui.mathJax";
/// The extension that names the columns of a matrix.
const COLUMNS: &str = "org.xmind.ui.spreadsheet";
const TOPIC_LINK: &str = "xmind:#";
const FILE_LINK: &str = "xap:";

/// Marker ids by eighths of completion.
const PROGRESS: [&str; 9] = [
    "task-start",
    "task-oct",
    "task-quarter",
    "task-3oct",
    "task-half",
    "task-5oct",
    "task-3quar",
    "task-7oct",
    "task-done",
];

const SHAPES: [(&str, Shape); 7] = [
    ("org.xmind.topicShape.roundedRect", Shape::Rounded),
    ("org.xmind.topicShape.rect", Shape::Rectangle),
    ("org.xmind.topicShape.ellipserect", Shape::Pill),
    ("org.xmind.topicShape.ellipse", Shape::Ellipse),
    ("org.xmind.topicShape.diamond", Shape::Diamond),
    ("org.xmind.topicShape.hexagon", Shape::Hexagon),
    ("org.xmind.topicShape.underline", Shape::Underline),
];

fn structure_from_class(class: &str) -> Option<Structure> {
    Some(match class.strip_prefix("org.xmind.ui.")? {
        "logic.right" => Structure::LogicRight,
        "logic.left" => Structure::LogicLeft,
        name if name.starts_with("map") => Structure::MindMap,
        name if name.starts_with("brace") => Structure::Brace,
        "org-chart.up" => Structure::OrgUp,
        name if name.starts_with("org-chart") => Structure::OrgDown,
        name if name.starts_with("treetable") => Structure::Table,
        "spreadsheet" => Structure::Matrix,
        name if name.starts_with("tree") => Structure::Tree,
        name if name.starts_with("timeline") => Structure::Timeline,
        name if name.starts_with("fishbone") => Structure::Fishbone,
        _ => return None,
    })
}

fn structure_class(structure: Structure) -> &'static str {
    match structure {
        Structure::MindMap => "org.xmind.ui.map.unbalanced",
        Structure::LogicRight => "org.xmind.ui.logic.right",
        Structure::LogicLeft => "org.xmind.ui.logic.left",
        Structure::Brace => "org.xmind.ui.brace.right",
        Structure::OrgDown => "org.xmind.ui.org-chart.down",
        Structure::OrgUp => "org.xmind.ui.org-chart.up",
        Structure::Tree => "org.xmind.ui.tree.right",
        Structure::Timeline => "org.xmind.ui.timeline.horizontal",
        Structure::Fishbone => "org.xmind.ui.fishbone.leftHeaded",
        Structure::Table => "org.xmind.ui.treetable.toptitle",
        Structure::Matrix => "org.xmind.ui.spreadsheet",
    }
}

/// Names of the columns an XMind matrix has, also of empty ones.
pub(crate) fn columns(content: &Content) -> Vec<String> {
    let original = content.original.as_ref();
    original.map_or_else(Vec::new, |original| read_columns(&original.json))
}

fn read_columns(json: &Object) -> Vec<String> {
    let extension = items(json, "extensions").find(|e| e["provider"] == COLUMNS);
    let groups = extension.and_then(|e| e["content"].as_array());
    let columns = groups
        .into_iter()
        .flatten()
        .find(|g| g["name"] == "columns");
    let columns = columns.and_then(|group| group["content"].as_array());
    let names = columns
        .into_iter()
        .flatten()
        .filter_map(|c| c["content"].as_str());
    names.map(str::to_owned).collect()
}

// ---- JSON of unknown shape --------------------------------------------------

/// The object, or an empty one if the file has something else there.
fn object(value: Value) -> Object {
    match value {
        Value::Object(object) => object,
        _ => Object::new(),
    }
}

fn list(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(list)) => list,
        _ => Vec::new(),
    }
}

fn items<'a>(json: &'a Object, key: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    let list = json.get(key).and_then(Value::as_array);
    list.into_iter().flatten()
}

fn text(json: &Object, key: &str) -> String {
    let value = json.get(key).and_then(Value::as_str);
    value.unwrap_or_default().to_owned()
}

/// Puts a list back, unless nothing is in it.
fn put_list(json: &mut Object, key: &str, list: Vec<Value>) {
    if list.is_empty() {
        json.remove(key);
    } else {
        json.insert(key.to_owned(), list.into());
    }
}

/// Calls `found` with the archive path of every file the JSON refers to.
fn each_file<'a>(value: &'a Value, found: &mut dyn FnMut(&'a str)) {
    match value {
        Value::String(text) => {
            if let Some(name) = text.strip_prefix(FILE_LINK) {
                found(name);
            }
        }
        Value::Array(list) => list.iter().for_each(|item| each_file(item, found)),
        Value::Object(object) => object.values().for_each(|item| each_file(item, found)),
        _ => {}
    }
}

/// Whether a path from a file may name an entry of an archive.
fn is_file_path(name: &str) -> bool {
    let folder = name.starts_with("resources/") || name.starts_with("attachments/");
    folder && !name.ends_with('/') && !name.contains("..") && !name.contains('\\')
}
