use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Write};
use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{
    COLUMNS, EQUATION, FILE_LINK, Object, PROGRESS, SHAPES, TASK, TOPIC_LINK, each_file,
    is_file_path, items, list, object, put_list, read, read_columns, structure_class,
    structure_from_class, text, theme,
};
use crate::blob::Blob;
use crate::color::Color;
use crate::export;
use crate::math::{self, Formula, Math, Piece};
use crate::model::{
    Callout, Content, Document, Markers, Sheet, Structure, Topic, TopicId, TopicStyle, TopicTree,
};
use crate::note;
use crate::original::Original;
use crate::picture::{Kind, Picture};
use crate::target::Target;

/// Text size of equations in pixels.
const EQUATION_SIZE: f32 = 19.;

pub fn write(document: &Document) -> Result<Vec<u8>> {
    let document = &pictured(document)?;
    let mut writer = Writer::default();
    writer.name_topics(document);
    let sheets = document.sheets.iter().enumerate();
    let sheets: Vec<Value> = sheets.map(|(n, sheet)| writer.sheet(n, sheet)).collect();
    let metadata = writer.metadata(document);

    let names = ["content.json", "metadata.json"].into_iter();
    let names = names.chain(writer.files.keys().map(String::as_str));
    let entries: Object = names.map(|name| (name.to_owned(), json!({}))).collect();
    let manifest = json!({ "file-entries": entries });

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    // The default timestamp needs a clock, which wasm does not have.
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (name, value) in [
        ("content.json", Value::Array(sheets)),
        ("metadata.json", metadata.into()),
        ("manifest.json", manifest),
    ] {
        archive.start_file(name, options)?;
        archive.write_all(&serde_json::to_vec(&value)?)?;
    }
    for (name, data) in &writer.files {
        archive.start_file(name.as_str(), options)?;
        archive.write_all(data)?;
    }
    Ok(archive.finish()?.into_inner())
}

/// XMind has no diagrams, so they become sheets with a picture.
fn pictured(document: &Document) -> Result<Cow<'_, Document>> {
    if !document.sheets.iter().any(Sheet::is_diagram) {
        return Ok(Cow::Borrowed(document));
    }
    let mut document = document.clone();
    for sheet in document.sheets.iter_mut().filter(|s| s.is_diagram()) {
        let scene = export::render(sheet, None);
        let size = scene.bounds();
        let mut tree = TopicTree::new(sheet.title.clone());
        tree.content.image = Some(Picture {
            data: export::png(&scene, 2.)?.into(),
            width: size.w + 80.,
            height: size.h + 80.,
            source: String::new(),
        });
        let mut picture = Sheet::from_tree(sheet.title.clone(), tree);
        picture.id = sheet.id;
        picture.theme = std::mem::take(&mut sheet.theme);
        picture.own_theme = sheet.own_theme.take();
        *sheet = picture;
    }
    Ok(Cow::Owned(document))
}

#[derive(Default)]
struct Writer {
    /// Ids of the central topics, by the ids of their sheets.
    sheets: HashMap<u64, String>,
    files: BTreeMap<String, Blob>,
    /// Every id in the archive; copies of a topic must not share one.
    used: HashSet<String>,
    /// Ids of the topics, by sheet number.
    ids: HashMap<(usize, TopicId), String>,
}

/// A copy of the JSON something was read from, or nothing to start with.
fn start(original: &Option<Arc<Original>>) -> Object {
    let original = original.as_deref();
    original.map(|o| o.json.clone()).unwrap_or_default()
}

fn set(json: &mut Object, key: &str, value: Option<Value>) {
    match value {
        Some(value) => json.insert(key.to_owned(), value),
        None => json.remove(key),
    };
}

/// XMind shows `attributedTitle` instead of the title if there is one.
fn set_title(json: &mut Object, title: &str) {
    if text(json, "title") != title {
        json.remove("attributedTitle");
        json.remove("titleUnedited");
        json.insert("title".to_owned(), title.into());
    }
}

impl Writer {
    // ---- ids -----------------------------------------------------------

    /// Topics keep their ids where possible, because links refer to them.
    fn name_topics(&mut self, document: &Document) {
        let mut unnamed = Vec::new();
        for (index, sheet) in document.sheets.iter().enumerate() {
            for topic in sheet.topics.values() {
                let id = text(&start(&topic.content.original), "id");
                if !id.is_empty() && self.used.insert(id.clone()) {
                    self.ids.insert((index, topic.id), id);
                } else {
                    unnamed.push((index, topic.id));
                }
            }
        }
        for (index, id) in unnamed {
            let name = self.new_id(format!("s{index}t{}", id.0));
            self.ids.insert((index, id), name);
        }
        for (index, sheet) in document.sheets.iter().enumerate() {
            let root = self.ids[&(index, sheet.root)].clone();
            self.sheets.insert(sheet.id, root);
        }
    }

    fn new_id(&mut self, wanted: String) -> String {
        let mut id = wanted.clone();
        let mut copy = 1;
        while !self.used.insert(id.clone()) {
            copy += 1;
            id = format!("{wanted}-{copy}");
        }
        id
    }

    /// Keeps the id in `json` if it is still free.
    fn claim_id(&mut self, json: &mut Object, otherwise: String) {
        let own = Some(text(json, "id")).filter(|id| !id.is_empty());
        let id = self.new_id(own.unwrap_or(otherwise));
        json.insert("id".to_owned(), id.into());
    }

    /// For topics that are only carried along, such as callouts.
    fn claim_carried_ids(&mut self, groups: &mut Object) {
        for topic in groups
            .values_mut()
            .filter_map(Value::as_array_mut)
            .flatten()
        {
            if let Some(topic) = topic.as_object_mut() {
                self.claim_id(topic, "carried".to_owned());
                if let Some(Value::Object(children)) = topic.get_mut("children") {
                    self.claim_carried_ids(children);
                }
            }
        }
    }

    // ---- files ---------------------------------------------------------

    /// Adds a file and returns the path it got. Different files that want the
    /// same path can meet when topics are pasted from another map.
    fn add_file(&mut self, wanted: &str, data: &Blob) -> String {
        let wanted = Some(wanted).filter(|name| is_file_path(name));
        let wanted = wanted.unwrap_or("resources/file");
        let (stem, extension) = match wanted.rsplit_once('.') {
            Some((stem, extension)) => (stem, format!(".{extension}")),
            None => (wanted, String::new()),
        };
        let mut name = wanted.to_owned();
        let mut copy = 1;
        while self.files.get(&name).is_some_and(|taken| taken != data) {
            copy += 1;
            name = format!("{stem}-{copy}{extension}");
        }
        self.files.insert(name.clone(), data.clone());
        name
    }

    /// Adds the files that `json` still refers to.
    fn keep_files(&mut self, json: &mut Object, original: &Option<Arc<Original>>) {
        let Some(original) = original else { return };
        for (name, data) in &original.files {
            let mut needed = false;
            for value in json.values() {
                each_file(value, &mut |found| needed |= found == name);
            }
            if needed {
                let actual = self.add_file(name, data);
                if actual != *name {
                    json.values_mut()
                        .for_each(|value| rename_file(value, name, &actual));
                }
            }
        }
    }

    // ---- document ------------------------------------------------------

    fn metadata(&self, document: &Document) -> Object {
        let mut json = start(&document.original);
        if !self.used.contains(&text(&json, "activeSheetId")) {
            json.remove("activeSheetId");
        }
        let version = env!("CARGO_PKG_VERSION");
        json.entry("creator")
            .or_insert_with(|| json!({ "name": "CyberMind", "version": version }));
        json
    }

    fn sheet(&mut self, index: usize, sheet: &Sheet) -> Value {
        let mut json = start(&sheet.original);
        self.claim_id(&mut json, format!("s{index}"));
        json.insert("class".to_owned(), "sheet".into());
        json.insert("title".to_owned(), sheet.title.clone().into());
        self.keep_files(&mut json, &sheet.original);

        let mut root = self.topic(index, sheet, sheet.topic(sheet.root));
        let floating = sheet.floating.iter().map(|id| {
            let topic = sheet.topic(*id);
            let (x, y) = topic.position.unwrap_or_default();
            let mut value = self.topic(index, sheet, topic);
            value.insert("position".to_owned(), json!({ "x": x, "y": y }));
            value.into()
        });
        let floating: Vec<Value> = floating.collect();
        if !floating.is_empty() {
            let children = root.entry("children").or_insert_with(|| json!({}));
            children["detached"] = floating.into();
        }
        let mut relationships = list(json.remove("relationships"));
        relationships.retain(|line| is_complete(line, &root));
        for (n, line) in sheet.relationships.iter().enumerate() {
            let mut value = start(&line.original);
            self.claim_id(&mut value, format!("s{index}r{n}"));
            value.insert("end1Id".to_owned(), self.id(index, line.from));
            value.insert("end2Id".to_owned(), self.id(index, line.to));
            set_title(&mut value, &line.title);
            self.keep_files(&mut value, &line.original);
            relationships.push(value.into());
        }
        put_list(&mut json, "relationships", relationships);
        json.insert("rootTopic".to_owned(), root.into());
        let before = theme::read(&json);
        // Files without a theme look like the default one.
        let unnamed = sheet.original.is_some() && sheet.theme.is_empty();
        let same = before.as_ref() == Some(sheet.look());
        if !same && !(unnamed && sheet.own_theme.is_none() && before.is_none()) {
            theme::write(&mut json, sheet.look(), || {
                self.new_id(format!("s{index}theme"))
            });
        }
        json.into()
    }

    fn id(&self, sheet: usize, topic: TopicId) -> Value {
        self.ids[&(sheet, topic)].clone().into()
    }

    // ---- topics --------------------------------------------------------

    fn topic(&mut self, index: usize, sheet: &Sheet, topic: &Topic) -> Object {
        let content = &topic.content;
        let mut json = start(&content.original);
        let before = read::content(&json);
        if content.original.is_none() {
            json.insert("class".to_owned(), "topic".into());
            json.insert("title".to_owned(), "".into());
        }
        json.insert("id".to_owned(), self.id(index, topic.id));
        self.title(&mut json, &before, content);
        self.link(&mut json, index, content);
        write_details(&mut json, &before, content);
        write_task(&mut json, &before, content);
        write_markers(&mut json, &content.markers);
        write_style(&mut json, &before.style, &content.style);
        let is_root = topic.id == sheet.root;
        write_structure(&mut json, sheet, content, is_root);
        write_columns(&mut json, sheet, topic);
        self.picture(&mut json, content);
        self.keep_files(&mut json, &content.original);
        self.children(&mut json, index, sheet, topic);
        json
    }

    /// XMind has equations above titles, but none within text.
    fn title(&mut self, json: &mut Object, before: &Content, content: &Content) {
        let had_equation = read::equation(json).is_some();
        // A topic has one picture in XMind, so an image displaces the equation.
        let displaced = had_equation && content.image.is_some();
        if before.title == content.title && !displaced {
            return;
        }
        let equation = equation(content);
        if had_equation {
            json.remove("image");
        }
        let mut extensions = list(json.remove("extensions"));
        if had_equation || equation.is_some() {
            extensions.retain(|e| e["provider"] != EQUATION);
        }
        let title = match equation {
            Some((math, formula, title)) => {
                let latex = math.latex.trim();
                extensions.push(json!({ "provider": EQUATION, "content": { "content": latex } }));
                if let Some(image) = self.equation_image(&formula, content) {
                    json.insert("image".to_owned(), image);
                }
                json.remove("titleUnedited");
                title
            }
            None => &content.title,
        };
        put_list(json, "extensions", extensions);
        set_title(json, title);
    }

    /// The picture XMind shows until the equation is edited there.
    fn equation_image(&mut self, formula: &Formula, content: &Content) -> Option<Value> {
        let style = &content.style;
        let color = style.text.or(style.fill.map(|fill| fill.readable_text()));
        let color = color.unwrap_or(Color::hex(0x1f2328));
        let png = export::formula_png(formula, EQUATION_SIZE, color).ok()?;
        let name = self.add_file("resources/equation.png", &png.into());
        Some(json!({
            "src": format!("{FILE_LINK}{name}"),
            "width": (formula.width * EQUATION_SIZE).ceil(),
            "height": ((formula.ascent + formula.descent) * EQUATION_SIZE).ceil(),
            "isMathJaxImage": true,
        }))
    }

    fn link(&mut self, json: &mut Object, index: usize, content: &Content) {
        let href = match &content.link {
            None => None,
            Some(Target::Address(address)) => Some(address.clone()),
            Some(Target::Topic { topic }) => {
                Some(format!("{TOPIC_LINK}{}", self.ids[&(index, *topic)]))
            }
            Some(Target::Sheet { sheet }) => {
                let root = self.sheets.get(sheet);
                root.map(|root| format!("{TOPIC_LINK}{root}"))
            }
            Some(Target::File(file)) => {
                let path = file.source.strip_prefix(FILE_LINK);
                let new = || format!("resources/{}", file.name);
                let path = path.map_or_else(new, str::to_owned);
                Some(format!("{FILE_LINK}{}", self.add_file(&path, &file.data)))
            }
        };
        if text(json, "href") != href.as_deref().unwrap_or_default() {
            set(json, "href", href.map(Value::from));
        }
    }

    fn picture(&mut self, json: &mut Object, content: &Content) {
        let image = json.get("image");
        let source = image.and_then(|image| image["src"].as_str());
        let Some(picture) = &content.image else {
            if read::equation(json).is_some() {
                return;
            }
            // An image that could not be shown was not removed by the user.
            let name = source.and_then(|source| source.strip_prefix(FILE_LINK));
            let original = content.original.as_ref();
            let hidden = name.is_some_and(|n| original.is_some_and(|o| o.files.contains_key(n)));
            if !hidden {
                json.remove("image");
            }
            return;
        };
        let same_file = source.is_some_and(|source| source == picture.source);
        let same = same_file && read::picture(json, picture.data.clone()).as_ref() == Some(picture);
        let name = self.add_picture(picture);
        let mut image = object(
            json.remove("image")
                .filter(|_| same_file)
                .unwrap_or_default(),
        );
        if !same {
            image.insert("width".to_owned(), picture.width.into());
            image.insert("height".to_owned(), picture.height.into());
        }
        image.insert("src".to_owned(), format!("{FILE_LINK}{name}").into());
        json.insert("image".to_owned(), image.into());
    }

    fn add_picture(&mut self, picture: &Picture) -> String {
        if let Some(name) = picture.source.strip_prefix(FILE_LINK) {
            return self.add_file(name, &picture.data);
        }
        let known = self.files.iter().find(|(_, data)| **data == picture.data);
        if let Some((name, _)) = known {
            return name.clone();
        }
        let extension = Kind::of(&picture.data).map_or("png", Kind::extension);
        self.add_file(&format!("resources/image.{extension}"), &picture.data)
    }

    fn children(&mut self, json: &mut Object, index: usize, sheet: &Sheet, topic: &Topic) {
        let mut children = object(json.remove("children").unwrap_or_default());
        self.claim_carried_ids(&mut children);
        let attached = topic.children.iter();
        let attached = attached.map(|id| self.topic(index, sheet, sheet.topic(*id)).into());
        let attached: Vec<Value> = attached.collect();
        put_list(&mut children, "attached", attached);

        let mut boundaries = list(json.remove("boundaries"));
        for boundary in &topic.boundaries {
            let range = (boundary.first, boundary.last);
            let mut value = self.span(&boundary.original, topic, range);
            set_title(&mut value, &boundary.title);
            boundaries.push(value.into());
        }
        put_list(json, "boundaries", boundaries);

        let mut summaries = list(json.remove("summaries"));
        let mut summary_topics = list(children.remove("summary"));
        for summary in &topic.summaries {
            let range = (summary.first, summary.last);
            let mut value = self.span(&summary.original, topic, range);
            value.insert("topicId".to_owned(), self.id(index, summary.topic));
            summaries.push(value.into());
            let written = self.topic(index, sheet, sheet.topic(summary.topic));
            summary_topics.push(written.into());
        }
        put_list(json, "summaries", summaries);
        put_list(&mut children, "summary", summary_topics);
        let callouts = topic.content.callouts.iter();
        let callouts = callouts.map(|callout| self.callout(callout).into());
        let callouts = callouts.collect();
        put_list(&mut children, "callout", callouts);
        if !children.is_empty() {
            json.insert("children".to_owned(), children.into());
        }
    }

    fn callout(&mut self, callout: &Callout) -> Object {
        let mut json = start(&callout.original);
        self.claim_id(&mut json, "callout".to_owned());
        if let Some(Value::Object(children)) = json.get_mut("children") {
            self.claim_carried_ids(children);
        }
        set_title(&mut json, &callout.title);
        self.keep_files(&mut json, &callout.original);
        json
    }

    /// The common part of boundaries and summaries.
    fn span(
        &mut self,
        original: &Option<Arc<Original>>,
        topic: &Topic,
        (first, last): (TopicId, TopicId),
    ) -> Object {
        let at = |id| topic.children.iter().position(|c| *c == id).unwrap_or(0);
        let range = (at(first), at(last));
        let mut json = start(original);
        self.claim_id(&mut json, "range".to_owned());
        if read::range(&json.clone().into(), topic.children.len()) != Some(range) {
            let range = format!("({},{})", range.0, range.1);
            json.insert("range".to_owned(), range.into());
        }
        self.keep_files(&mut json, original);
        json
    }
}

/// Splits a title that is one formula, or starts with one on its own line.
fn equation(content: &Content) -> Option<(Math<'_>, Formula, &str)> {
    let pieces = math::pieces(&content.title);
    let (math, title) = match pieces[..] {
        [Piece::Math(math)] => (math, ""),
        [Piece::Math(math), Piece::Text(text)] => (math, text.strip_prefix('\n')?),
        _ => return None,
    };
    let formula = Formula::new(math).ok()?;
    content.image.is_none().then_some((math, formula, title))
}

/// Whether both ends of a carried line are still in the sheet.
fn is_complete(line: &Value, root: &Object) -> bool {
    fn contains(value: &Value, id: &Value) -> bool {
        match value {
            Value::Object(object) => {
                object.get("id") == Some(id) || object.values().any(|v| contains(v, id))
            }
            Value::Array(list) => list.iter().any(|v| contains(v, id)),
            _ => false,
        }
    }
    let found = |end: &Value| {
        end.is_string() && (root.get("id") == Some(end) || root.values().any(|v| contains(v, end)))
    };
    found(&line["end1Id"]) && found(&line["end2Id"])
}

fn rename_file(value: &mut Value, from: &str, to: &str) {
    match value {
        Value::String(text) if text.strip_prefix(FILE_LINK) == Some(from) => {
            *text = format!("{FILE_LINK}{to}");
        }
        Value::Array(list) => list.iter_mut().for_each(|v| rename_file(v, from, to)),
        Value::Object(object) => object.values_mut().for_each(|v| rename_file(v, from, to)),
        _ => {}
    }
}

// ---- parts of a topic; each is left alone unless it changed ------------------

fn write_details(json: &mut Object, before: &Content, now: &Content) {
    if before.note != now.note {
        let notes = (!now.note.is_empty()).then(|| {
            // XMind has no formulas in notes and shows their LaTeX.
            let html = note::to_html(&now.note, export::xml_escape);
            json!({
                "plain": { "content": note::plain(&now.note) },
                "realHTML": { "content": html },
            })
        });
        set(json, "notes", notes);
    }
    if before.labels != now.labels {
        let assigned = read::assignees(json);
        let elsewhere = |label: &&String| {
            let person = label.strip_prefix('@');
            person.is_some_and(|name| assigned.iter().any(|a| a == name))
        };
        let labels = now.labels.iter().filter(|label| !elsewhere(label));
        let labels = labels.map(|l| l.as_str().into()).collect();
        put_list(json, "labels", labels);
    }
    if before.collapsed != now.collapsed {
        set(json, "branch", now.collapsed.then(|| "folded".into()));
    }
}

fn write_structure(json: &mut Object, sheet: &Sheet, content: &Content, is_root: bool) {
    let class = json.get("structureClass").and_then(Value::as_str);
    let before = class.and_then(structure_from_class);
    let (same, now) = if is_root {
        let same = class.is_some() && before.unwrap_or_default() == sheet.structure;
        (same, Some(sheet.structure))
    } else {
        (before == content.structure, content.structure)
    };
    if !same {
        let class = now.map(|structure| structure_class(structure).into());
        set(json, "structureClass", class);
    }
}

/// XMind shows only the columns that are listed.
fn write_columns(json: &mut Object, sheet: &Sheet, topic: &Topic) {
    let own = topic.content.structure;
    let structure = own.or((topic.id == sheet.root).then_some(sheet.structure));
    let mut columns = sheet.columns(topic.id);
    columns.retain(|name| !name.is_empty());
    if structure != Some(Structure::Matrix) || columns == read_columns(json) {
        return;
    }
    let columns = columns.iter();
    let columns = columns.map(|name| json!({ "name": "column", "content": name }));
    let columns: Vec<Value> = columns.collect();
    let mut extensions = list(json.remove("extensions"));
    extensions.retain(|e| e["provider"] != COLUMNS);
    extensions.push(json!({
        "provider": COLUMNS, "content": [{ "name": "columns", "content": columns }],
    }));
    put_list(json, "extensions", extensions);
}

fn write_markers(json: &mut Object, now: &Markers) {
    let mut markers = Vec::new();
    let mut covered = Markers::default();
    for item in items(json, "markers") {
        let means = read::marker(item);
        let outdated = (means.priority.is_some() && means.priority != now.priority)
            || (means.progress.is_some() && means.progress != now.progress)
            || (means.flag.is_some() && means.flag != now.flag)
            || (means.star && !now.star);
        if !outdated {
            covered.priority = covered.priority.or(means.priority);
            covered.progress = covered.progress.or(means.progress);
            covered.flag = covered.flag.or(means.flag);
            covered.star |= means.star;
            markers.push(item.clone());
        }
    }
    let priority = now.priority.filter(|_| covered.priority.is_none());
    let progress = now.progress.filter(|_| covered.progress.is_none());
    let flag = now.flag.filter(|_| covered.flag.is_none());
    let star = now.star && !covered.star;
    let added = [
        priority.map(|p| format!("priority-{p}")),
        progress.map(|p| PROGRESS[usize::from(p.min(8))].to_owned()),
        flag.map(|f| format!("flag-{}", f.name())),
        star.then(|| "star-yellow".to_owned()),
    ];
    let added = added.into_iter().flatten();
    markers.extend(added.map(|id| json!({ "markerId": id })));
    put_list(json, "markers", markers);
}

/// State, dates and people of the task. What else it says stays as it is.
fn write_task(json: &mut Object, before: &Content, now: &Content) {
    let (old, new) = (&before.markers, &now.markers);
    let gone: Vec<String> = read::assignees(json)
        .into_iter()
        .filter(|name| !now.people().any(|person| person == name))
        .collect();
    let same_dates = (before.start, before.due) == (now.start, now.due);
    if old.task == new.task && same_dates && gone.is_empty() {
        return;
    }
    let mut extensions = list(json.remove("extensions"));
    let task = extensions.iter().position(|e| e["provider"] == TASK);
    let mut task = task.map_or_else(Object::new, |task| object(extensions.remove(task)));
    let mut content = object(task.remove("content").unwrap_or_default());
    if old.task != new.task {
        let status = new
            .task
            .map(|done| if done { "done" } else { "todo" }.into());
        set(&mut content, "status", status);
    }
    let days = [
        ("startDate", before.start, now.start),
        ("dueDate", before.due, now.due),
    ];
    for (key, before, now) in days {
        if before != now {
            let day = now.map(|day| format!("{day}T00:00:00.000Z").into());
            set(&mut content, key, day);
        }
    }
    if !gone.is_empty() {
        let mut people = list(content.remove("assignees"));
        people.retain(|person| {
            let name = person.as_str().or(person["name"].as_str());
            !name.is_some_and(|name| gone.iter().any(|gone| gone == name))
        });
        put_list(&mut content, "assignees", people);
    }
    if !content.is_empty() {
        task.insert("provider".to_owned(), TASK.into());
        task.insert("content".to_owned(), content.into());
        extensions.push(task.into());
    }
    put_list(json, "extensions", extensions);
}

fn write_style(json: &mut Object, before: &TopicStyle, now: &TopicStyle) {
    if before == now {
        return;
    }
    let mut style = object(json.remove("style").unwrap_or_default());
    let mut properties = object(style.remove("properties").unwrap_or_default());
    let mut update = |key: &str, same: bool, value: Option<String>| {
        if !same {
            set(&mut properties, key, value.map(Value::from));
        }
    };
    let color = |color: Option<crate::color::Color>| color.map(|c| c.to_string());
    update("svg:fill", before.fill == now.fill, color(now.fill));
    update("fo:color", before.text == now.text, color(now.text));
    update("line-color", before.branch == now.branch, color(now.branch));
    let shape = SHAPES.iter().find(|(_, shape)| Some(*shape) == now.shape);
    let shape = shape.map(|(name, _)| (*name).to_owned());
    update("shape-class", before.shape == now.shape, shape);
    let size = now.font_size.map(|size| format!("{size}pt"));
    update("fo:font-size", before.font_size == now.font_size, size);
    let weight = |bold| if bold { "bold" } else { "normal" }.to_owned();
    let weight = now.bold.map(weight);
    update("fo:font-weight", before.bold == now.bold, weight);
    let italic = now.italic.then(|| "italic".to_owned());
    update("fo:font-style", before.italic == now.italic, italic);
    let strike = now.strike.then(|| "line-through".to_owned());
    update("fo:text-decoration", before.strike == now.strike, strike);
    if properties.is_empty() {
        return;
    }
    if !style.contains_key("id") {
        style.insert(
            "id".to_owned(),
            format!("{}-style", text(json, "id")).into(),
        );
    }
    style.insert("properties".to_owned(), properties.into());
    json.insert("style".to_owned(), style.into());
}
