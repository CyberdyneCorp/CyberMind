//! From the fields in the CRDT to a document.
//!
//! Whatever people changed at the same time, the result is a valid document,
//! and the same for everyone. Only fields that no CyberMind app writes are
//! refused.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use cybermind_core::diagram::{Part, is_near};
use cybermind_core::ids::Random;
use cybermind_core::{
    Boundary, Document, Ids, Original, Relationship, Sheet, Summary, Topic, TopicId,
};

use crate::files::{Digest, Fetch, Shelf, visit_content, visit_original};
use crate::item::{Item, List};
use crate::parts::{self, Fields, MADE, ReadTopic, Spot};
use crate::tree::{Hung, Loose, Places, Topics, Tree, grow, places, span};

/// Most topics, lines, boundaries, entries and sheets in a document, with those
/// that were deleted.
const MAX_ITEMS: usize = 200_000;

/// Everything in the CRDT, by item. Copies share what did not change.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Records(BTreeMap<Item, Arc<Fields>>);

impl Records {
    pub fn get(&self, item: Item) -> Option<&Fields> {
        self.0.get(&item).map(Arc::as_ref)
    }

    pub fn set(&mut self, item: Item, field: &str, value: Option<String>) {
        let fields = Arc::make_mut(self.0.entry(item).or_default());
        match value {
            Some(value) => fields.insert(field.to_owned(), value),
            None => fields.remove(field),
        };
        if fields.is_empty() {
            self.0.remove(&item);
        }
    }

    /// Entries of a list that are there, in order, with key and order.
    pub fn entries(&self, sheet: u64, topic: TopicId, list: List) -> Result<Vec<Entry<'_>>> {
        let all = Item::Entry(sheet, topic, list, 0)..=Item::Entry(sheet, topic, list, u64::MAX);
        let mut found = Vec::new();
        for (item, fields) in self.0.range(all) {
            let (Item::Entry(.., key), Some(value)) = (item, parts::entry_value(fields)) else {
                continue;
            };
            let sorted = Records::order(fields, *key)?.filter(|entry| !entry.is_gone);
            found.extend(sorted.map(|Sorted { order, key, .. }| Entry { key, order, value }));
        }
        found.sort_by(|a, b| (&a.order, a.key).cmp(&(&b.order, b.key)));
        Ok(found)
    }

    /// Checks what no document shows.
    fn check_hidden(&self) -> Result<()> {
        for (item, fields) in &self.0 {
            let is_read = match *item {
                Item::Entry(sheet, topic, ..) => self.0.contains_key(&Item::Topic(sheet, topic)),
                _ => true,
            };
            let is_there = fields.contains_key(MADE) && !parts::is_gone(fields);
            if !is_there || !is_read {
                parts::check_hidden(*item, fields)?;
            }
        }
        Ok(())
    }

    /// The place of an item among others of its kind, unless its maker undid it.
    fn order(fields: &Fields, key: u64) -> Result<Option<Sorted>> {
        let order = parts::order_of(fields)?;
        Ok(order
            .filter(|_| fields.contains_key(MADE))
            .map(|order| Sorted {
                is_gone: parts::is_gone(fields),
                order,
                key,
            }))
    }
}

pub(crate) struct Entry<'a> {
    pub key: u64,
    pub order: String,
    pub value: &'a str,
}

/// Compares as items are sorted.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Sorted {
    is_gone: bool,
    order: String,
    key: u64,
}

/// A document, and where its parts are in the CRDT.
pub(crate) struct Reading {
    pub document: Document,
    pub sheets: HashMap<u64, Index>,
    /// Greater than all moves so far.
    pub clock: u64,
    pub missing: BTreeSet<Digest>,
}

/// Where the parts of a sheet are in the CRDT.
#[derive(Debug, Default)]
pub(crate) struct Index {
    /// Topics whose last move is ignored because it would form a loop, and
    /// where they are instead. The next change writes this down, or they would
    /// move when someone else breaks up the loop later.
    pub returned: Vec<(TopicId, Spot)>,
    /// Where each topic hangs, which may differ from what the CRDT says. Also
    /// those that are deleted.
    pub spots: HashMap<TopicId, Spot>,
    /// Keys of the relationships.
    pub lines: Vec<u64>,
    /// Keys of the boundaries of a topic.
    pub frames: HashMap<TopicId, Vec<u64>>,
    /// Steps of a sequence that make no sense now and are not shown.
    pub hidden: Vec<(TopicId, Part)>,
}

impl Reading {
    pub fn new(records: &Records, shelf: &mut Shelf, random: &mut Random) -> Result<Reading> {
        ensure!(records.0.len() <= MAX_ITEMS, "the map has too many parts");
        let fields = records.get(Item::Document);
        let document = parts::join_document(fields.context("the map is empty")?)?;
        let mut reading = Reading {
            document,
            sheets: HashMap::new(),
            clock: 1,
            missing: BTreeSet::new(),
        };
        records.check_hidden()?;
        let mut sheets = Unread::sort(records)?;
        for id in sheets_in_order(records)? {
            let sheet = sheets.remove(&id).unwrap_or_default();
            reading.add_sheet(id, records, sheet, random)?;
        }
        ensure!(!reading.document.sheets.is_empty(), "the map has no sheets");
        // What is deleted was checked, but is not shown.
        let mut fetch = shelf.fetch();
        fetch_files(&mut reading.document, &mut fetch);
        reading.missing = fetch.missing;
        for sheet in &reading.document.sheets {
            sheet.validate()?;
        }
        Ok(reading)
    }

    fn add_sheet(
        &mut self,
        id: u64,
        records: &Records,
        unread: Unread,
        random: &mut Random,
    ) -> Result<()> {
        let fields = records.get(Item::Sheet(id)).context("a sheet is missing")?;
        let mut sheet = parts::join_sheet(id, fields)?;
        let places = unread.topics.values().map(|topic| topic.place.moved);
        let latest = places.max().unwrap_or(0);
        self.clock = self.clock.max(latest.saturating_add(1));
        let is_diagram = sheet.is_diagram();
        let mut tree = grow(&unread.topics, sheet.root, is_diagram);
        sheet.floating = std::mem::take(&mut tree.floating);
        let mut contents = unread.contents;
        let topics = tree.topics.iter().map(|(id, hung)| {
            let read = contents.remove(id).unwrap_or_default();
            (*id, read, hung)
        });
        let topics: Vec<_> = topics.collect();
        let brackets = topics.iter();
        let brackets = brackets
            .filter_map(|(id, read, _)| Some((*id, read.bracket.clone()?)))
            .collect();
        let shown = Shown {
            tree: &tree,
            is_diagram,
            is_sequence: sheet.is_sequence(),
            brackets,
        };
        for (id, read, hung) in topics {
            let topic = shown.topic(id, read, hung);
            sheet.topics.insert(id, Arc::new(topic));
        }
        let mut index = Index {
            returned: tree.returned,
            spots: tree.spots,
            ..Index::default()
        };
        if !is_diagram {
            add_frames(&mut sheet, &mut index, unread.frames);
        }
        if sheet.is_sequence() {
            mend(&mut sheet, &mut index);
        } else {
            add_lines(&mut sheet, &mut index, unread.lines);
        }
        let next = sheet.topics.last_key_value().map_or(0, |(id, _)| id.0);
        sheet.ids = Ids::random(next.saturating_add(1), Random::new(random.number()));
        self.document.sheets.push(sheet);
        self.sheets.insert(id, index);
        Ok(())
    }
}

/// Sheets that are there. If two people deleted the last two at once, one of
/// them stays.
fn sheets_in_order(records: &Records) -> Result<Vec<u64>> {
    let mut sheets = Vec::new();
    for (item, fields) in records.0.range(Item::Sheet(0)..=Item::Sheet(u64::MAX)) {
        if let Item::Sheet(id) = item {
            ensure!(*id > 0, "a sheet has no id");
            if let Some(sorted) = Records::order(fields, *id)? {
                sheets.push(sorted);
            }
        }
    }
    sheets.sort();
    let shown = sheets.iter().filter(|sheet| !sheet.is_gone).count();
    sheets.truncate(shown.max(1));
    Ok(sheets.into_iter().map(|sheet| sheet.key).collect())
}

/// Parts of a sheet that do not know each other yet.
#[derive(Default)]
struct Unread {
    topics: Topics,
    contents: HashMap<TopicId, ReadTopic>,
    lines: Vec<(Sorted, Relationship)>,
    frames: Vec<(Sorted, TopicId, Boundary)>,
}

impl Unread {
    fn sort(records: &Records) -> Result<HashMap<u64, Unread>> {
        let mut sheets: HashMap<u64, Unread> = HashMap::new();
        for (item, fields) in &records.0 {
            match *item {
                Item::Topic(sheet, topic) => {
                    let read = read_topic(records, sheet, topic, fields)?;
                    let place = parts::place_of(fields)?;
                    if let Some(place) = place.filter(|_| fields.contains_key(MADE)) {
                        let unread = sheets.entry(sheet).or_default();
                        let loose = Loose {
                            place,
                            is_gone: parts::is_gone(fields) || read.is_half,
                            covers: read.covers,
                        };
                        unread.topics.insert(topic, loose);
                        unread.contents.insert(topic, read);
                    }
                }
                Item::Line(sheet, key) => {
                    if let Some(sorted) = Records::order(fields, key)? {
                        let line = parts::join_line(fields)?;
                        sheets.entry(sheet).or_default().lines.push((sorted, line));
                    }
                }
                Item::Frame(sheet, key) => {
                    if let Some(sorted) = Records::order(fields, key)? {
                        let (parent, frame) = parts::join_frame(fields)?;
                        let unread = sheets.entry(sheet).or_default();
                        unread.frames.push((sorted, parent, frame));
                    }
                }
                Item::Document | Item::Sheet(_) | Item::Entry(..) => {}
            }
        }
        for unread in sheets.values_mut() {
            unread.lines.retain(|(sorted, _)| !sorted.is_gone);
            unread.lines.sort_by(|a, b| a.0.cmp(&b.0));
            unread.frames.retain(|(sorted, ..)| !sorted.is_gone);
            unread.frames.sort_by(|a, b| a.0.cmp(&b.0));
        }
        Ok(sheets)
    }
}

fn read_topic(records: &Records, sheet: u64, topic: TopicId, fields: &Fields) -> Result<ReadTopic> {
    let mut lists = [const { Vec::new() }; List::ALL.len()];
    for (values, list) in lists.iter_mut().zip(List::ALL) {
        let entries = records.entries(sheet, topic, list)?;
        values.extend(entries.into_iter().map(|entry| entry.value));
    }
    parts::join_topic(fields, lists)
}

/// What everyone sees of a sheet.
struct Shown<'a> {
    tree: &'a Tree,
    is_diagram: bool,
    is_sequence: bool,
    /// What files said about the summaries, by their topics.
    brackets: HashMap<TopicId, Arc<Original>>,
}

impl Shown<'_> {
    fn topic(&self, id: TopicId, read: ReadTopic, hung: &Hung) -> Topic {
        let (mut content, mut position) = (read.content, read.position);
        let linked = content.linked_topic();
        if linked.is_some_and(|id| !self.tree.topics.contains_key(&id)) {
            content.link = None;
        }
        if self.is_diagram {
            position = position.filter(|position| is_near(*position));
            content.style.size = content.style.size.filter(|size| is_near(*size));
        }
        // In other sheets steps are nothing.
        content.part = content.part.filter(|_| self.is_sequence);
        if self.tree.spots.get(&id) == Some(&Spot::Floating) {
            // Someone else may have put it back into the tree meanwhile.
            position = position.or(Some((0., 0.)));
        }
        let summaries = hung.summaries.iter();
        Topic {
            id,
            parent: hung.parent,
            children: hung.children.clone(),
            content,
            position,
            boundaries: Vec::new(),
            summaries: summaries
                .map(|(first, last, topic)| Summary {
                    first: *first,
                    last: *last,
                    topic: *topic,
                    original: self.brackets.get(topic).cloned(),
                })
                .collect(),
        }
    }
}

fn add_frames(sheet: &mut Sheet, index: &mut Index, frames: Vec<(Sorted, TopicId, Boundary)>) {
    let mut known: HashMap<TopicId, Places> = HashMap::new();
    for (sorted, parent, frame) in frames {
        let Some(topic) = sheet.topic_mut(parent) else {
            continue;
        };
        let children = known.entry(parent);
        let children = children.or_insert_with(|| places(&topic.children));
        if let Some((first, last)) = span(children, frame.first, frame.last) {
            topic.boundaries.push(Boundary {
                first,
                last,
                ..frame
            });
            index.frames.entry(parent).or_default().push(sorted.key);
        }
    }
}

/// Lets the core repair what several people made of a sequence together.
fn mend(sheet: &mut Sheet, index: &mut Index) {
    let before = sheet.topics.clone();
    sheet.mend();
    for (id, topic) in &sheet.topics {
        if let Some(parent) = topic.parent {
            index.spots.insert(*id, Spot::Child(parent));
        }
    }
    let hidden = before
        .values()
        .filter(|topic| sheet.get(topic.id).is_none());
    let hidden = hidden.filter_map(|topic| Some((topic.id, topic.content.part?)));
    index.hidden = hidden.collect();
}

fn add_lines(sheet: &mut Sheet, index: &mut Index, lines: Vec<(Sorted, Relationship)>) {
    for (sorted, line) in lines {
        let is_shown = |id: TopicId| {
            // The root of a diagram is hidden.
            sheet.get(id).is_some() && !(sheet.is_diagram() && id == sheet.root)
        };
        if is_shown(line.from) && is_shown(line.to) {
            sheet.relationships.push(line);
            index.lines.push(sorted.key);
        }
    }
}

fn fetch_files(document: &mut Document, fetch: &mut Fetch) {
    let mut get = |contents: &mut _| fetch.get(contents);
    visit_original(&mut document.original, &mut get);
    for sheet in &mut document.sheets {
        visit_original(&mut sheet.original, &mut get);
        for line in &mut sheet.relationships {
            visit_original(&mut line.original, &mut get);
        }
        for topic in sheet.topics.values_mut() {
            let topic = Arc::make_mut(topic);
            visit_content(&mut topic.content, &mut get);
            for frame in &mut topic.boundaries {
                visit_original(&mut frame.original, &mut get);
            }
            for summary in &mut topic.summaries {
                visit_original(&mut summary.original, &mut get);
            }
        }
    }
}
