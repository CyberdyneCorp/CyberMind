//! Parts of a document as fields: JSON texts that merge on their own.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use cybermind_core::diagram::{Fragment, Message, Part, Side};
use cybermind_core::{
    Boundary, Connector, Content, Diagram, Document, FORMAT_VERSION, Original, Relationship, Sheet,
    Summary, Topic, TopicId,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::files::{Shelf, is_digest, visit_content, visit_original};
use crate::item::{Item, List};
use crate::order;

/// JSON by the name of the field. Only [`NOTE`] is plain text.
pub(crate) type Fields = BTreeMap<String, String>;

/// Merges by character.
pub(crate) const NOTE: &str = "note";
/// Only whoever makes an item sets this. If they undo that, the item is no
/// more, although fields that others have changed stay.
pub(crate) const MADE: &str = "made";
/// Set on items that were deleted. They stay, so that undoing the deletion
/// also brings back what others changed in the meantime. Everyone who deletes
/// an item sets a field of their own that begins with this, so it is back when
/// all of them have undone it.
const GONE: &str = "gone-";
/// Sorts sheets, lines, frames and entries.
pub(crate) const ORDER: &str = "order";
/// The same for topics, see [`Place`].
pub(crate) const PLACE: &str = "place";
/// First and last topic under a boundary or summary.
pub(crate) const COVERS: &str = "covers";
/// The parent of the topics in a boundary.
pub(crate) const PARENT: &str = "parent";
const BRACKET: &str = "bracket";
const ORIGINAL: &str = "original";
/// Without this, a sheet is a map.
const KIND: &str = "diagram.kind";
const POSITION: &str = "position";
const OFFSET: &str = "offset";
const VALUE: &str = "value";
/// What a topic is in a sequence.
const STEP: &str = "part";

/// Parts whose fields merge on their own.
const NESTED: [&str; 4] = ["markers", "style", "diagram", STEP];

/// Where a topic hangs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Spot {
    Root,
    Floating,
    Child(TopicId),
    /// The topic at the end of a summary over children of the parent.
    Summary(TopicId),
}

impl Spot {
    pub fn parent(self) -> Option<TopicId> {
        match self {
            Spot::Root | Spot::Floating => None,
            Spot::Child(parent) | Spot::Summary(parent) => Some(parent),
        }
    }
}

/// One field, so that parent and order always belong together.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub spot: Spot,
    pub order: String,
    /// Greater than that of every move its author knew.
    #[serde(default)]
    pub moved: u64,
    /// Where the topic was before. It returns there if the move would form a
    /// loop with the move of someone else.
    #[serde(default)]
    pub before: Option<Spot>,
}

pub(crate) fn gone_mark(client: u64) -> String {
    format!("{GONE}{client}")
}

pub(crate) fn gone_marks(fields: &Fields) -> impl Iterator<Item = &String> {
    fields.keys().filter(|name| name.starts_with(GONE))
}

pub(crate) fn is_gone(fields: &Fields) -> bool {
    gone_marks(fields).next().is_some()
}

pub(crate) fn json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

pub(crate) fn parse<T: DeserializeOwned>(fields: &Fields, name: &str) -> Result<Option<T>> {
    let Some(text) = fields.get(name) else {
        return Ok(None);
    };
    let value = serde_json::from_str(text);
    Ok(Some(value.with_context(|| {
        format!("the field \"{name}\" is damaged")
    })?))
}

pub(crate) fn order_of(fields: &Fields) -> Result<Option<String>> {
    let order: Option<String> = parse(fields, ORDER)?;
    let is_valid = order.as_deref().is_none_or(order::is_valid);
    ensure!(is_valid, "an item has an unusable order");
    Ok(order)
}

pub(crate) fn place_of(fields: &Fields) -> Result<Option<Place>> {
    let place: Option<Place> = parse(fields, PLACE)?;
    let is_valid = place.as_ref().is_none_or(|p| order::is_valid(&p.order));
    ensure!(is_valid, "a topic has an unusable order");
    Ok(place)
}

fn object(value: &impl Serialize) -> Result<Map<String, Value>> {
    match serde_json::to_value(value)? {
        Value::Object(map) => Ok(map),
        _ => anyhow::bail!("a part has no fields"),
    }
}

/// Fields of nested parts get names such as `style.fill`.
fn flatten(map: Map<String, Value>) -> Map<String, Value> {
    let mut flat = Map::new();
    for (name, value) in map {
        match value {
            Value::Object(inner) if NESTED.contains(&name.as_str()) => {
                let inner = inner.into_iter();
                flat.extend(inner.map(|(key, value)| (format!("{name}.{key}"), value)));
            }
            _ => {
                flat.insert(name, value);
            }
        }
    }
    flat
}

fn unflatten(fields: &Fields) -> Result<Map<String, Value>> {
    let mut map = Map::new();
    for (name, text) in fields {
        if name == NOTE {
            map.insert(name.clone(), Value::String(text.clone()));
            continue;
        }
        let value: Value = serde_json::from_str(text)
            .with_context(|| format!("the field \"{name}\" is damaged"))?;
        insert(&mut map, name, value)?;
    }
    Ok(map)
}

/// Puts a value back into the part that its name says.
fn insert(map: &mut Map<String, Value>, name: &str, value: Value) -> Result<()> {
    let Some((outer, inner)) = name.split_once('.') else {
        ensure!(!NESTED.contains(&name), "a part has no fields");
        map.insert(name.to_owned(), value);
        return Ok(());
    };
    ensure!(NESTED.contains(&outer), "a part of a field is unknown");
    let nested = map.entry(outer).or_insert_with(|| Map::new().into());
    let nested = nested.as_object_mut().context("a field has two meanings")?;
    nested.insert(inner.to_owned(), value);
    Ok(())
}

fn to_fields(map: Map<String, Value>) -> Fields {
    let fields = map.into_iter();
    fields
        .map(|(name, value)| (name, value.to_string()))
        .collect()
}

/// Files of an original, translated by the shelf.
fn put_original(original: &mut Option<Arc<Original>>, shelf: &mut Shelf) {
    visit_original(original, &mut |contents| shelf.put(contents));
}

fn read_original(fields: &Fields, name: &str) -> Result<Option<Arc<Original>>> {
    let mut original = parse(fields, name)?.flatten();
    let mut are_digests = true;
    visit_original(&mut original, &mut |c| are_digests &= is_digest(c));
    ensure!(are_digests, "a file has no digest");
    Ok(original)
}

// ---- topics --------------------------------------------------------------

/// A topic without its place: its fields, and the entries of its lists.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct TopicParts {
    pub fields: Fields,
    pub lists: [Vec<String>; List::ALL.len()],
}

/// `summary` is the one that leads to the topic.
pub(crate) fn split_topic(
    topic: &Topic,
    summary: Option<&Summary>,
    shelf: &mut Shelf,
) -> Result<TopicParts> {
    let Topic {
        id: _,
        // Kept in the places of the children.
        parent: _,
        children: _,
        content,
        position,
        offset,
        // Items of their own.
        boundaries: _,
        // Kept in the topic they lead to.
        summaries: _,
    } = topic;
    if let Some(part) = &content.part {
        // Each of these is a field, see [`StepFields`].
        match part {
            Part::Message {
                kind: _,
                from: _,
                to: _,
            }
            | Part::Note {
                side: _,
                from: _,
                to: _,
            }
            | Part::Activate { who: _ }
            | Part::Deactivate { who: _ }
            | Part::Fragment { kind: _ }
            | Part::Branch => {}
        }
    }
    let mut content = content.clone();
    visit_content(&mut content, &mut |contents| shelf.put(contents));
    let mut map = flatten(object(&content)?);
    let lists = List::ALL.map(|list| match map.remove(list.field()) {
        Some(Value::Array(entries)) => entries.iter().map(Value::to_string).collect(),
        _ => Vec::new(),
    });
    map.remove(NOTE);
    let mut fields = to_fields(map);
    // Also an empty one: if two people begin a note at once, both must write
    // into the same text.
    fields.insert(NOTE.to_owned(), content.note);
    if let Some(position) = position {
        fields.insert(POSITION.to_owned(), json(position)?);
    }
    if let Some(offset) = offset {
        fields.insert(OFFSET.to_owned(), json(offset)?);
    }
    if let Some(summary) = summary {
        let Summary {
            first,
            last,
            topic: _,
            original,
        } = summary;
        fields.insert(COVERS.to_owned(), json(&(first, last))?);
        if original.is_some() {
            let mut original = original.clone();
            put_original(&mut original, shelf);
            fields.insert(BRACKET.to_owned(), json(&original)?);
        }
    }
    Ok(TopicParts { fields, lists })
}

#[derive(Debug, Default)]
pub(crate) struct ReadTopic {
    pub content: Content,
    pub position: Option<(f32, f32)>,
    pub offset: Option<(f32, f32)>,
    /// First and last topic, if it was made as the end of a summary.
    pub covers: Option<(TopicId, TopicId)>,
    pub bracket: Option<Arc<Original>>,
    /// A step that lacks a field, because people made different ones of it.
    pub is_half: bool,
}

/// The fields of steps of all sorts. They merge one by one, so a step can have
/// fields of another sort, or lack some.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StepFields {
    is: Option<Sort>,
    kind: Option<StepKind>,
    side: Option<Side>,
    from: Option<TopicId>,
    to: Option<TopicId>,
    who: Option<TopicId>,
}

/// The names of [`Part`]s.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Sort {
    Message,
    Note,
    Activate,
    Deactivate,
    Fragment,
    Branch,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum StepKind {
    Message(Message),
    Fragment(Fragment),
}

impl StepFields {
    /// Nothing for a step that lacks a field.
    fn part(&self, sort: Sort) -> Option<Part> {
        Some(match (sort, self.kind) {
            (Sort::Message, Some(StepKind::Message(kind))) => Part::Message {
                kind,
                from: self.from?,
                to: self.to?,
            },
            (Sort::Fragment, Some(StepKind::Fragment(kind))) => Part::Fragment { kind },
            (Sort::Message | Sort::Fragment, _) => return None,
            (Sort::Note, _) => Part::Note {
                side: self.side?,
                from: self.from?,
                to: self.to?,
            },
            (Sort::Activate, _) => Part::Activate { who: self.who? },
            (Sort::Deactivate, _) => Part::Deactivate { who: self.who? },
            (Sort::Branch, _) => Part::Branch,
        })
    }
}

/// The fields that say what a topic is in a sequence.
pub(crate) fn split_step(part: Option<Part>) -> Result<Fields> {
    Ok(Writer::new().field(STEP, &part)?.fields())
}

pub(crate) fn is_of_step(field: &str) -> bool {
    field.split_once('.').is_some_and(|(part, _)| part == STEP)
}

/// Contents of files are still digests.
pub(crate) fn join_topic(
    fields: &Fields,
    lists: [Vec<&str>; List::ALL.len()],
) -> Result<ReadTopic> {
    let mut map = unflatten(fields)?;
    for (list, entries) in List::ALL.into_iter().zip(lists) {
        if entries.is_empty() {
            continue;
        }
        let entries = entries.into_iter().map(serde_json::from_str::<Value>);
        let entries = entries.collect::<Result<_, _>>()?;
        insert(&mut map, list.field(), Value::Array(entries))?;
    }
    let step = map.remove(STEP).map(serde_json::from_value::<StepFields>);
    let step = step.transpose().context("a step is damaged")?;
    let step = step.unwrap_or_default();
    let part = step.is.and_then(|sort| step.part(sort));
    let mut content: Content =
        serde_json::from_value(Value::Object(map)).context("a topic is damaged")?;
    content.validate()?;
    content.part = part;
    let mut are_digests = true;
    visit_content(&mut content, &mut |c| are_digests &= is_digest(c));
    ensure!(are_digests, "a picture or file has no digest");
    let position: Option<(f32, f32)> = parse(fields, POSITION)?;
    let offset: Option<(f32, f32)> = parse(fields, OFFSET)?;
    let mut places = position.into_iter().chain(offset);
    ensure!(
        places.all(|(x, y)| x.is_finite() && y.is_finite()),
        "a topic has an invalid position"
    );
    Ok(ReadTopic {
        content,
        position,
        offset,
        covers: parse(fields, COVERS)?,
        bracket: read_original(fields, BRACKET)?,
        is_half: step.is.is_some() && part.is_none(),
    })
}

pub(crate) fn split_entry(value: String) -> Fields {
    [(VALUE.to_owned(), value)].into()
}

pub(crate) fn entry_value(fields: &Fields) -> Option<&str> {
    fields.get(VALUE).map(String::as_str)
}

/// Checks an item that nobody sees. Its maker may redo it, or someone may undo
/// that it was deleted, and then everyone must be able to read it.
pub(crate) fn check_hidden(item: Item, fields: &Fields) -> Result<()> {
    // Undoing that an item was made leaves only what others have changed.
    let needed: &[(&str, &str)] = match item {
        Item::Sheet(_) => &[("title", "\"\""), ("root", "0")],
        Item::Line(..) => &[("from", "0"), ("to", "0")],
        Item::Frame(..) => &[(PARENT, "0"), (COVERS, "[0,0]")],
        Item::Document | Item::Topic(..) | Item::Entry(..) => &[],
    };
    let mut fields = fields.clone();
    for (name, value) in needed {
        let field = fields.entry((*name).to_owned());
        field.or_insert_with(|| (*value).to_owned());
    }
    order_of(&fields)?;
    match item {
        Item::Sheet(id) => join_sheet(id, &fields).map(drop),
        Item::Line(..) => join_line(&fields).map(drop),
        Item::Frame(..) => join_frame(&fields).map(drop),
        Item::Entry(_, _, list, _) => {
            let mut lists = [const { Vec::new() }; List::ALL.len()];
            lists[list as usize].extend(entry_value(&fields));
            join_topic(&Fields::new(), lists).map(drop)
        }
        // Always read.
        Item::Document | Item::Topic(..) => Ok(()),
    }
}

// ---- the rest ------------------------------------------------------------

/// The value of one field after another.
struct Writer(Map<String, Value>);

impl Writer {
    fn new() -> Self {
        Writer(Map::new())
    }

    /// Fields without a value are left out.
    fn field(mut self, name: &str, value: &impl Serialize) -> Result<Self> {
        let value = serde_json::to_value(value)?;
        if !value.is_null() {
            self.0.insert(name.to_owned(), value);
        }
        Ok(self)
    }

    fn fields(self) -> Fields {
        to_fields(flatten(self.0))
    }
}

pub(crate) fn split_line(line: &Relationship, shelf: &mut Shelf) -> Result<Fields> {
    let Relationship {
        from,
        to,
        title,
        style,
        start,
        end,
        bend,
        original,
    } = line;
    let Connector {
        line: _,
        start: _,
        end: _,
        route: _,
    } = style;
    let mut original = original.clone();
    put_original(&mut original, shelf);
    let writer = Writer::new()
        .field("from", from)?
        .field("to", to)?
        .field("title", title)?
        .field("style", style)?
        .field("start", start)?
        .field("end", end)?
        .field("bend", bend)?
        .field(ORIGINAL, &original)?;
    Ok(writer.fields())
}

pub(crate) fn join_line(fields: &Fields) -> Result<Relationship> {
    let map = Value::Object(unflatten(fields)?);
    let mut line: Relationship = serde_json::from_value(map).context("a line is damaged")?;
    line.original = read_original(fields, ORIGINAL)?;
    Ok(line)
}

pub(crate) fn split_frame(parent: TopicId, frame: &Boundary, shelf: &mut Shelf) -> Result<Fields> {
    let Boundary {
        first,
        last,
        title,
        original,
    } = frame;
    let mut original = original.clone();
    put_original(&mut original, shelf);
    let writer = Writer::new()
        .field(PARENT, &parent)?
        .field(COVERS, &(first, last))?
        .field("title", title)?
        .field(ORIGINAL, &original)?;
    Ok(writer.fields())
}

/// The boundary and the parent of the topics in it.
pub(crate) fn join_frame(fields: &Fields) -> Result<(TopicId, Boundary)> {
    let parent = parse(fields, PARENT)?.context("a boundary has no parent")?;
    let covers: Option<(TopicId, TopicId)> = parse(fields, COVERS)?;
    let (first, last) = covers.context("a boundary has no topics")?;
    let frame = Boundary {
        first,
        last,
        title: parse(fields, "title")?.unwrap_or_default(),
        original: read_original(fields, ORIGINAL)?,
    };
    Ok((parent, frame))
}

pub(crate) fn split_sheet(sheet: &Sheet, shelf: &mut Shelf) -> Result<Fields> {
    let Sheet {
        title,
        // The name of the item.
        id: _,
        diagram,
        root,
        // Kept in the places of topics.
        floating: _,
        // Items of their own.
        topics: _,
        relationships: _,
        structure,
        theme,
        own_theme,
        original,
        // Each side makes its own.
        ids: _,
    } = sheet;
    if let Some(diagram) = diagram {
        let Diagram {
            kind: _,
            direction: _,
            numbered: _,
        } = diagram;
    }
    let mut original = original.clone();
    put_original(&mut original, shelf);
    let writer = Writer::new()
        .field("title", title)?
        .field("diagram", diagram)?
        .field("root", root)?
        .field("structure", structure)?
        .field("theme", theme)?
        .field("own_theme", own_theme)?
        .field(ORIGINAL, &original)?;
    Ok(writer.fields())
}

/// The sheet without topics and lines.
pub(crate) fn join_sheet(id: u64, fields: &Fields) -> Result<Sheet> {
    let mut map = unflatten(fields)?;
    map.insert("id".to_owned(), id.into());
    map.insert("topics".to_owned(), Value::Array(Vec::new()));
    map.insert("next_id".to_owned(), 0.into());
    for others in ["floating", "relationships"] {
        map.remove(others);
    }
    let mut sheet: Sheet =
        serde_json::from_value(Value::Object(map)).context("a sheet is damaged")?;
    if !fields.contains_key(KIND) {
        // Someone changed a detail of a diagram that is none any more.
        sheet.diagram = None;
    }
    sheet.look().validate()?;
    sheet.original = read_original(fields, ORIGINAL)?;
    Ok(sheet)
}

pub(crate) fn split_document(document: &Document, shelf: &mut Shelf) -> Result<Fields> {
    let Document {
        version: _,
        sheets: _,
        original,
    } = document;
    let mut original = original.clone();
    put_original(&mut original, shelf);
    let writer = Writer::new()
        .field("version", &FORMAT_VERSION)?
        .field(ORIGINAL, &original)?;
    Ok(writer.fields())
}

/// The document without sheets.
pub(crate) fn join_document(fields: &Fields) -> Result<Document> {
    let version: u32 = parse(fields, "version")?.context("the map has no version")?;
    ensure!(
        version <= FORMAT_VERSION,
        "this map was changed by a newer version (format {version})"
    );
    Ok(Document {
        version: FORMAT_VERSION,
        sheets: Vec::new(),
        original: read_original(fields, ORIGINAL)?,
    })
}
