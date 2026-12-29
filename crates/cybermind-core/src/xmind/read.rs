use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use zip::ZipArchive;

use super::{
    EQUATION, FILE_LINK, Object, PROGRESS, Report, SHAPES, TASK, TOPIC_LINK, each_file,
    is_file_path, items, legacy, list, object, put_list, structure_from_class, text, theme,
};
use crate::blob::Blob;
use crate::color::Color;
use crate::date::Date;
use crate::import::MAX_DEPTH;
use crate::math::{self, Formula, Piece};
use crate::model::{
    Callout, Content, Document, FORMAT_VERSION, Flag, Markers, Sheet, Span, Topic, TopicId,
    TopicStyle, TopicTree,
};
use crate::note;
use crate::original::Original;
use crate::picture::Picture;
use crate::target::{Attachment, Target, file_name};

/// Unpacked size limit, so a malicious archive cannot exhaust memory.
const MAX_UNPACKED: u64 = 256 * 1024 * 1024;

pub fn read(bytes: &[u8]) -> Result<(Document, Report)> {
    let mut archive = Archive {
        zip: ZipArchive::new(Cursor::new(bytes)).context("this is not an XMind file")?,
        left: MAX_UNPACKED,
    };
    let mut lost = Vec::new();
    let mut files = archive.files()?;
    let sheets: Vec<Value> = if let Some(text) = archive.text("content.json")? {
        serde_json::from_str(&text).context("content.json is damaged")?
    } else if let Some(text) = archive.text("content.xml")? {
        let styles = archive.text("styles.xml")?.unwrap_or_default();
        files = files.into_iter().map(legacy::moved_file).collect();
        legacy::sheets(&text, &styles, &mut lost)?
    } else {
        anyhow::bail!("the XMind file has no content");
    };
    ensure!(!sheets.is_empty(), "the XMind file has no sheets");
    let metadata = archive.text("metadata.json")?;
    let metadata = metadata.and_then(|text| serde_json::from_str(&text).ok());
    let mut reader = Reader {
        files,
        ids: Vec::new(),
    };
    let sheets = sheets.into_iter().map(|sheet| reader.sheet(sheet));
    let document = Document {
        version: FORMAT_VERSION,
        sheets: sheets.collect::<Result<_>>()?,
        original: metadata.map(|json| reader.original(object(json))),
    };
    let report = Report::new(&document, lost);
    Ok((document, report))
}

struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// Bytes that may still be unpacked.
    left: u64,
}

impl Archive<'_> {
    fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let file = match self.zip.by_name(name) {
            Ok(file) => file,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut bytes = Vec::new();
        file.take(self.left + 1).read_to_end(&mut bytes)?;
        let size = bytes.len() as u64;
        self.left = self
            .left
            .checked_sub(size)
            .context("the XMind file is too large")?;
        Ok(Some(bytes))
    }

    fn text(&mut self, name: &str) -> Result<Option<String>> {
        let bytes = self.bytes(name)?;
        let text = bytes.map(String::from_utf8).transpose();
        text.with_context(|| format!("{name} is damaged"))
    }

    fn files(&mut self) -> Result<BTreeMap<String, Blob>> {
        let names = self.zip.file_names().filter(|name| is_file_path(name));
        let names: Vec<String> = names.map(str::to_owned).collect();
        let mut files = BTreeMap::new();
        for name in names {
            if let Some(bytes) = self.bytes(&name)? {
                files.insert(name, bytes.into());
            }
        }
        Ok(files)
    }
}

struct Reader {
    files: BTreeMap<String, Blob>,
    /// XMind ids of topics in the order [`Sheet::from_tree`] numbers them.
    ids: Vec<String>,
}

impl Reader {
    fn sheet(&mut self, value: Value) -> Result<Sheet> {
        self.ids.clear();
        let mut json = object(value);
        let mut root = object(json.remove("rootTopic").unwrap_or_default());
        let children = root.get_mut("children").and_then(Value::as_object_mut);
        let floating = list(children.and_then(|children| children.remove("detached")));

        let mut tree = self.topic(root.into(), 1)?;
        let structure = tree.content.structure.take().unwrap_or_default();
        let mut sheet = Sheet::from_tree(text(&json, "title"), tree);
        sheet.structure = structure;
        for (index, topic) in floating.into_iter().enumerate() {
            let mut topic = object(topic);
            let position = position(topic.remove("position").as_ref());
            let position = position.unwrap_or((0., 400. + index as f32 * 80.));
            let tree = self.topic(topic.into(), 1)?;
            sheet.insert_floating(position, tree);
        }
        self.link_topics(&mut sheet);
        let relationships = list(json.remove("relationships"));
        let others = self.relationships(&mut sheet, relationships);
        put_list(&mut json, "relationships", others);
        sheet.own_theme = theme::read(&json).map(Arc::new);
        sheet.original = Some(self.original(json));
        sheet.validate()?;
        Ok(sheet)
    }

    /// The topics by their XMind ids.
    fn numbers(&self, sheet: &Sheet) -> HashMap<&str, TopicId> {
        let numbers = sheet.topics.keys().copied();
        self.ids.iter().map(String::as_str).zip(numbers).collect()
    }

    /// Finds the topics that links lead to. Ones on other sheets stay as text.
    fn link_topics(&self, sheet: &mut Sheet) {
        let known = self.numbers(sheet);
        let linked = |topic: &Arc<Topic>| {
            let target = topic.content.address().strip_prefix(TOPIC_LINK)?;
            Some((topic.id, *known.get(target)?))
        };
        let links: Vec<_> = sheet.topics.values().filter_map(linked).collect();
        for (from, topic) in links {
            sheet.edit(from, |c| c.link = Some(Target::Topic { topic }));
        }
    }

    /// Connects topics; returns the lines between other things.
    fn relationships(&self, sheet: &mut Sheet, list: Vec<Value>) -> Vec<Value> {
        let known = self.numbers(sheet);
        let mut others = Vec::new();
        for line in list {
            let end = |key: &str| known.get(line[key].as_str()?).copied();
            let (Some(from), Some(to)) = (end("end1Id"), end("end2Id")) else {
                others.push(line);
                continue;
            };
            if !sheet.relate(from, to) {
                others.push(line);
            } else if let Some(added) = sheet.relationships.last_mut() {
                let line = object(line);
                added.title = text(&line, "title");
                added.original = Some(self.original(line));
            }
        }
        others
    }

    fn topic(&mut self, value: Value, depth: usize) -> Result<TopicTree> {
        ensure!(depth < MAX_DEPTH, "the map is nested too deeply");
        let mut json = object(value);
        self.ids.push(text(&json, "id"));
        let mut children = object(json.remove("children").unwrap_or_default());
        let mut tree = TopicTree::default();
        for child in list(children.remove("attached")) {
            tree.children.push(self.topic(child, depth + 1)?);
        }
        self.boundaries(&mut json, &mut tree);
        self.summaries(&mut json, &mut children, &mut tree, depth)?;
        let callouts = list(children.remove("callout"));
        if !children.is_empty() {
            json.insert("children".to_owned(), children.into());
        }
        tree.content = content(&json);
        tree.content.collapsed &= !tree.children.is_empty();
        // An equation comes with a picture of itself.
        if equation(&json).is_none() {
            tree.content.image = self.picture(&json);
        }
        let callouts = callouts.into_iter().map(|callout| {
            let callout = object(callout);
            Callout {
                title: text(&callout, "title"),
                original: Some(self.original(callout)),
            }
        });
        tree.content.callouts = callouts.collect();
        if let Some(file) = self.attachment(&json) {
            tree.content.link = Some(Target::File(file));
        }
        let original = self.topic_original(json, &tree.content);
        tree.content.original = Some(original);
        Ok(tree)
    }

    /// Takes the boundaries over; ones without a usable range stay in `json`.
    fn boundaries(&self, json: &mut Object, tree: &mut TopicTree) {
        let mut others = Vec::new();
        for boundary in list(json.remove("boundaries")) {
            let Some((first, last)) = range(&boundary, tree.children.len()) else {
                others.push(boundary);
                continue;
            };
            let boundary = object(boundary);
            tree.boundaries.push(Span {
                first,
                last,
                content: text(&boundary, "title"),
                original: Some(self.original(boundary)),
            });
        }
        put_list(json, "boundaries", others);
    }

    fn summaries(
        &mut self,
        json: &mut Object,
        children: &mut Object,
        tree: &mut TopicTree,
        depth: usize,
    ) -> Result<()> {
        let mut topics = list(children.remove("summary"));
        let mut others = Vec::new();
        for summary in list(json.remove("summaries")) {
            let topic = topics.iter().position(|t| t["id"] == summary["topicId"]);
            let range = range(&summary, tree.children.len());
            let (Some(topic), Some((first, last))) = (topic, range) else {
                others.push(summary);
                continue;
            };
            tree.summaries.push(Span {
                first,
                last,
                content: self.topic(topics.remove(topic), depth + 1)?,
                original: Some(self.original(object(summary))),
            });
        }
        put_list(children, "summary", topics);
        put_list(json, "summaries", others);
        Ok(())
    }

    fn picture(&self, json: &Object) -> Option<Picture> {
        let source = json.get("image")?["src"].as_str()?;
        let data = self.files.get(source.strip_prefix(FILE_LINK)?)?;
        picture(json, data.clone())
    }

    fn attachment(&self, json: &Object) -> Option<Attachment> {
        let source = json.get("href")?.as_str()?;
        let path = source.strip_prefix(FILE_LINK)?;
        let title = text(json, "title");
        // XMind renames files, but titles the topic with the old name.
        let ending = path
            .rsplit_once('.')
            .map(|(_, ending)| format!(".{ending}"));
        let named = ending.is_some_and(|ending| title.ends_with(&ending));
        Some(Attachment {
            name: file_name(if named { &title } else { path }),
            data: self.files.get(path)?.clone(),
            source: source.to_owned(),
        })
    }

    fn original(&self, json: Object) -> Arc<Original> {
        let mut files = BTreeMap::new();
        for value in json.values() {
            self.collect(value, &mut files);
        }
        Arc::new(Original { json, files })
    }

    /// Files that the content has already are not kept twice.
    fn topic_original(&self, json: Object, content: &Content) -> Arc<Original> {
        let attached = matches!(content.link, Some(Target::File(_)));
        let known = |key: &str| match key {
            "image" => content.image.is_some(),
            "href" => attached,
            _ => false,
        };
        let mut files = BTreeMap::new();
        for (key, value) in &json {
            if !known(key) {
                self.collect(value, &mut files);
            }
        }
        Arc::new(Original { json, files })
    }

    fn collect(&self, value: &Value, files: &mut BTreeMap<String, Blob>) {
        each_file(value, &mut |name| {
            if let Some(data) = self.files.get(name) {
                files.insert(name.to_owned(), data.clone());
            }
        });
    }
}

// ---- what the JSON means; the writer asks the same questions ----------------

pub(super) fn position(value: Option<&Value>) -> Option<(f32, f32)> {
    let axis = |name: &str| Some(value?[name].as_f64()? as f32);
    Some((axis("x")?, axis("y")?))
}

/// `"(first,last)"`, or `"master"` for the topic with everything below it.
pub(super) fn range(value: &Value, count: usize) -> Option<(usize, usize)> {
    let range = value["range"].as_str()?;
    if range == "master" {
        return Some((0, count.checked_sub(1)?));
    }
    let (first, last) = range.trim_matches(['(', ')']).split_once(',')?;
    let (first, last) = (first.trim().parse().ok()?, last.trim().parse().ok()?);
    (first <= last && last < count).then_some((first, last))
}

/// The topic's image, given the file it refers to.
pub(super) fn picture(json: &Object, data: Blob) -> Option<Picture> {
    let image = json.get("image")?;
    let side = |name: &str| image[name].as_f64().map(|side| side as f32);
    let source = image["src"].as_str()?.to_owned();
    Picture::imported(data, source, side("width"), side("height"))
}

/// The topic's equation, unless CyberMind cannot show it.
pub(super) fn equation(json: &Object) -> Option<&str> {
    let equation = items(json, "extensions").find(|e| e["provider"] == EQUATION)?;
    let latex = equation["content"]["content"].as_str()?.trim();
    let source = format!("$${latex}$$");
    match math::pieces(&source)[..] {
        [Piece::Math(math)] if math.latex == latex => Formula::new(math).ok().map(|_| latex),
        _ => None,
    }
}

/// XMind shows the equation above the title.
fn title(json: &Object) -> String {
    let title = text(json, "title");
    match equation(json) {
        Some(latex) if title.is_empty() => format!("$${latex}$$"),
        Some(latex) => format!("$${latex}$$\n{title}"),
        None => title,
    }
}

/// Everything a topic says that the document can express, but its image.
pub(super) fn content(json: &Object) -> Content {
    let notes = json.get("notes").unwrap_or(&Value::Null);
    let labels = items(json, "labels").filter_map(Value::as_str);
    let assignees = assignees(json).into_iter().map(|name| format!("@{name}"));
    let href = text(json, "href");
    let structure = json.get("structureClass").and_then(Value::as_str);
    let properties = json.get("style").map(|style| &style["properties"]);
    Content {
        title: title(json),
        note: note(notes),
        link: (!href.is_empty()).then_some(Target::Address(href)),
        labels: labels.map(str::to_owned).chain(assignees).collect(),
        start: task_date(json, "startDate"),
        due: task_date(json, "dueDate"),
        markers: markers(json),
        style: style(properties.unwrap_or(&Value::Null)),
        structure: structure.and_then(structure_from_class),
        collapsed: text(json, "branch") == "folded",
        ..Default::default()
    }
}

/// The formatted note, or else the plain one.
fn note(notes: &Value) -> String {
    let content = |kind: &str| notes[kind]["content"].as_str().unwrap_or_default();
    let formatted = note::from_html(content("realHTML"));
    if formatted.is_empty() {
        note::escape(content("plain").trim_end())
    } else {
        formatted
    }
}

fn task(json: &Object) -> Option<&Value> {
    let task = items(json, "extensions").find(|e| e["provider"] == TASK)?;
    task.get("content")
}

fn task_date(json: &Object, key: &str) -> Option<Date> {
    match task(json)?.get(key)? {
        Value::String(text) => text.parse().ok(),
        // Milliseconds since 1970.
        Value::Number(number) => Date::from_unix_seconds(number.as_i64()? / 1000),
        _ => None,
    }
}

/// People of the task, as far as the file names them.
pub(super) fn assignees(json: &Object) -> Vec<String> {
    let people = task(json).and_then(|task| task["assignees"].as_array());
    let name = |person: &Value| {
        person
            .as_str()
            .or(person["name"].as_str())
            .map(str::to_owned)
    };
    people.into_iter().flatten().filter_map(name).collect()
}

fn markers(json: &Object) -> Markers {
    let mut markers = Markers::default();
    for item in items(json, "markers") {
        let next = marker(item);
        markers.priority = next.priority.or(markers.priority);
        markers.progress = next.progress.or(markers.progress);
        markers.flag = next.flag.or(markers.flag);
        markers.star |= next.star;
    }
    let status = task(json).and_then(|task| task["status"].as_str());
    markers.task = status.map(|status| status == "done");
    markers
}

/// What one marker stands for; nothing at all if it is unknown.
pub(super) fn marker(item: &Value) -> Markers {
    let id = item["markerId"].as_str().unwrap_or_default();
    let priority = id.strip_prefix("priority-").and_then(|n| n.parse().ok());
    let flag = id.strip_prefix("flag-");
    Markers {
        priority: priority.filter(|p| (1..=7).contains(p)),
        progress: PROGRESS.iter().position(|p| *p == id).map(|p| p as u8),
        flag: flag.and_then(|color| Flag::ALL.into_iter().find(|f| f.name() == color)),
        star: id.starts_with("star-"),
        ..Default::default()
    }
}

fn style(properties: &Value) -> TopicStyle {
    let property = |key: &str| properties[key].as_str();
    let color = |key: &str| -> Option<Color> { property(key)?.parse().ok() };
    let shape = property("shape-class");
    let size = property("fo:font-size");
    TopicStyle {
        fill: color("svg:fill"),
        text: color("fo:color"),
        branch: color("line-color"),
        shape: SHAPES
            .iter()
            .find(|(name, _)| Some(*name) == shape)
            .map(|(_, shape)| *shape),
        font_size: size.and_then(|size| {
            let number = size.trim_end_matches("pt").trim_end_matches("px");
            number.parse().ok()
        }),
        bold: match property("fo:font-weight") {
            Some("bold" | "600" | "700" | "800" | "900") => Some(true),
            Some("normal" | "400" | "500") => Some(false),
            _ => None,
        },
        italic: property("fo:font-style") == Some("italic"),
        strike: property("fo:text-decoration") == Some("line-through"),
        size: None,
    }
}
