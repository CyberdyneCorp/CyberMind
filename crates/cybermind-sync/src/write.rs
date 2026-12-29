//! From a change of the document to a few fields in the CRDT.
//!
//! The editor changes a document as it likes. What it did is found by
//! comparing the document before and after, and only that is written, so it
//! merges with what others do.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use cybermind_core::diagram::Part;
use cybermind_core::ids::Random;
use cybermind_core::{Boundary, Document, Sheet, Summary, Topic, TopicId};

use crate::files::Shelf;
use crate::item::{Item, List};
use crate::order::{arrange, tag};
use crate::parts::{self, COVERS, Fields, MADE, ORDER, PLACE, Place, Spot, TopicParts, json};
use crate::read::{Index, Reading, Records};

/// New values of fields. Fields without a value are removed.
pub(crate) type Changes = BTreeMap<(Item, String), Option<String>>;

struct Writer<'a> {
    records: &'a Records,
    shelf: &'a mut Shelf,
    random: &'a mut Random,
    client: u64,
    /// Marks the order keys of this copy.
    tag: String,
    pinned: &'a HashSet<u64>,
    clock: u64,
    changes: Changes,
}

/// What must be written so that everyone sees `after`. Gives ids to new sheets.
///
/// Where topics hang, what ranges cover and what steps are may differ from what
/// the CRDT says, because of what others did. That is written only for the sheets in `pinned`:
/// it is no change of this person, and may be different again when others undo
/// what they did.
pub(crate) fn compare(
    records: &Records,
    before: &Reading,
    after: &mut Document,
    shelf: &mut Shelf,
    random: &mut Random,
    client: u64,
    pinned: &HashSet<u64>,
) -> Result<Changes> {
    let mut writer = Writer {
        records,
        shelf,
        random,
        client,
        tag: tag(client),
        pinned,
        clock: before.clock,
        changes: Changes::new(),
    };
    writer.document(before, after)?;
    let is_new = |((item, field), value): &(&(Item, String), &mut Option<String>)| {
        let known = records.get(*item).and_then(|fields| fields.get(field));
        known != value.as_ref()
    };
    let mut changes = writer.changes;
    changes.retain(|key, value| is_new(&(key, value)));
    Ok(changes)
}

/// Writes down which moves are ignored. Nobody sees a difference, and it is
/// nobody's change.
pub(crate) fn settle(records: &Records, reading: &Reading) -> Result<Changes> {
    let mut changes = Changes::new();
    for (sheet, index) in &reading.sheets {
        for (id, spot) in &index.returned {
            let item = Item::Topic(*sheet, *id);
            let known = records.get(item).map(parts::place_of).transpose()?;
            if let Some(known) = known.flatten() {
                let place = Place {
                    spot: *spot,
                    moved: reading.clock,
                    ..known
                };
                changes.insert((item, PLACE.to_owned()), Some(json(&place)?));
            }
        }
    }
    Ok(changes)
}

/// The sheets where topics or ranges are not where they were meant to be, or
/// steps of a sequence are not what they were meant to be.
pub(crate) fn misplaced(meant: &Document, shown: &Document) -> HashSet<u64> {
    let sheets = meant.sheets.iter().zip(&shown.sheets);
    let wrong = sheets.filter(|(meant, shown)| !has_shape(shown, meant));
    wrong.map(|(meant, _)| meant.id).collect()
}

/// Boundaries that were hidden may appear together with their topics.
fn has_shape(shown: &Sheet, meant: &Sheet) -> bool {
    let same_ranges = |shown: &Topic, meant: &Topic| {
        let covers = |topic: &Topic| -> Vec<_> {
            let summaries = topic.summaries.iter();
            summaries.map(|s| (s.first, s.last, s.topic)).collect()
        };
        let frame = |frame: &Boundary| (frame.first, frame.last);
        let frames: HashSet<_> = shown.boundaries.iter().map(frame).collect();
        covers(shown) == covers(meant)
            && meant.boundaries.iter().all(|b| frames.contains(&frame(b)))
    };
    let mut topics = meant.topics.iter();
    shown.floating == meant.floating
        && topics.all(|(id, meant)| {
            let shown = shown.get(*id);
            shown.is_some_and(|shown| {
                shown.children == meant.children
                    && shown.content.part == meant.content.part
                    && same_ranges(shown, meant)
            })
        })
}

impl Writer<'_> {
    fn set(&mut self, item: Item, field: &str, value: Option<String>) {
        self.changes.insert((item, field.to_owned()), value);
    }

    /// Writes the fields that differ. Without a `before` the item is new, or
    /// comes back after it was deleted.
    fn put(&mut self, item: Item, before: Option<&Fields>, after: Fields) {
        let kept = self.records.get(item);
        let old = before.or(kept);
        let old = old.into_iter().flat_map(BTreeMap::keys);
        // These are not part of what is compared.
        let is_apart = |name: &String| [MADE, ORDER, PLACE].contains(&name.as_str());
        let left = old.filter(|name| !after.contains_key(*name) && !is_apart(name));
        let left: Vec<String> = left.cloned().collect();
        for name in left {
            self.set(item, &name, None);
        }
        for (name, value) in after {
            if before.is_none_or(|before| before.get(&name) != Some(&value)) {
                self.set(item, &name, Some(value));
            }
        }
        for mark in kept.into_iter().flat_map(parts::gone_marks) {
            self.set(item, mark, None);
        }
        if before.is_none() {
            self.set(item, MADE, Some("true".to_owned()));
        }
    }

    fn delete(&mut self, item: Item) {
        self.set(
            item,
            &parts::gone_mark(self.client),
            Some("true".to_owned()),
        );
    }

    fn document(&mut self, reading: &Reading, after: &mut Document) -> Result<()> {
        let before = &reading.document;
        let fields = parts::split_document(before, self.shelf)?;
        let new = parts::split_document(after, self.shelf)?;
        // Files of an older version become new ones.
        let version = new.get("version").cloned();
        self.put(Item::Document, Some(&fields), new);
        self.set(Item::Document, "version", version);

        let known: HashMap<u64, &Sheet> = before.sheets.iter().map(|s| (s.id, s)).collect();
        let mut ids = HashSet::new();
        for sheet in &mut after.sheets {
            // Topics with the same ids in a sheet from elsewhere are others.
            let is_other = known.contains_key(&sheet.id) && !sheet.ids.are_random();
            while sheet.id == 0
                || is_other && known.contains_key(&sheet.id)
                || !ids.insert(sheet.id)
            {
                sheet.id = self.random.id();
            }
        }
        for id in known.keys().filter(|id| !ids.contains(id)) {
            self.delete(Item::Sheet(*id));
        }
        let new = Index::default();
        for sheet in &after.sheets {
            let index = reading.sheets.get(&sheet.id).unwrap_or(&new);
            self.sheet(known.get(&sheet.id).copied(), sheet, index)?;
        }
        let items = after.sheets.iter().map(|sheet| {
            let item = Item::Sheet(sheet.id);
            (item, sheet.id, known.contains_key(&sheet.id))
        });
        self.sort(items.collect())
    }

    /// Gives items the order they are listed in. They come with the number
    /// that sorts items of equal order, and whether they were there before.
    fn sort(&mut self, items: Vec<(Item, u64, bool)>) -> Result<()> {
        let mut orders = Vec::new();
        for (item, _, was_there) in &items {
            let fields = self.records.get(*item).filter(|_| *was_there);
            orders.push(fields.map(parts::order_of).transpose()?.flatten());
        }
        let known = orders.iter().zip(&items);
        let known: Vec<_> = known
            .map(|(order, (_, key, _))| Some((order.as_deref()?, *key)))
            .collect();
        for (order, (item, ..)) in arrange(&known, &self.tag).into_iter().zip(&items) {
            if let Some(order) = order {
                self.set(*item, ORDER, Some(json(&order)?));
            }
        }
        Ok(())
    }

    fn sheet(&mut self, before: Option<&Sheet>, after: &Sheet, index: &Index) -> Result<()> {
        let id = after.id;
        let old = before.map(|before| parts::split_sheet(before, self.shelf));
        let new = parts::split_sheet(after, self.shelf)?;
        self.put(Item::Sheet(id), old.transpose()?.as_ref(), new);
        if let Some(before) = before {
            self.delete_topics(before, after);
        }
        if self.is_pinned(after) {
            for (step, part) in &index.hidden {
                if would_appear(*part, after) {
                    self.delete(Item::Topic(id, *step));
                }
            }
        }
        self.topics(before, after)?;
        self.places(before, after, index)?;
        self.frames(before, after, index)?;
        let old = before.map_or(&[][..], |before| &before.relationships);
        if old != after.relationships {
            let mut split = |lines: &[_]| -> Result<Vec<Fields>> {
                let lines = lines.iter();
                lines.map(|l| parts::split_line(l, self.shelf)).collect()
            };
            let (old, new) = (split(old)?, split(&after.relationships)?);
            let old = index.lines.iter().copied().zip(old).collect();
            self.list(|key| Item::Line(id, key), old, new)?;
        }
        Ok(())
    }

    /// Marks topics as deleted, but not what is below them: undoing it, or
    /// someone moving a topic out meanwhile, leaves the rest as it is.
    fn delete_topics(&mut self, before: &Sheet, after: &Sheet) {
        for (id, topic) in &before.topics {
            let hung = topic
                .parent
                .is_none_or(|parent| after.get(parent).is_some());
            if hung && after.get(*id).is_none() {
                self.delete(Item::Topic(after.id, *id));
            }
        }
    }

    fn topics(&mut self, before: Option<&Sheet>, after: &Sheet) -> Result<()> {
        let (old, new) = (before.map(summaries).unwrap_or_default(), summaries(after));
        for (id, topic) in &after.topics {
            let item = Item::Topic(after.id, *id);
            let summary = new.get(id).copied();
            let known = before.and_then(|before| before.topics.get(id));
            let is_same = known.is_some_and(|known| Arc::ptr_eq(known, topic));
            if !is_same || old.get(id) != new.get(id) {
                let known = known.map(|t| parts::split_topic(t, old.get(id).copied(), self.shelf));
                let known = known.transpose()?;
                let new = parts::split_topic(topic, summary, self.shelf)?;
                self.lists(after.id, *id, known.as_ref(), &new)?;
                self.put(item, known.as_ref().map(|known| &known.fields), new.fields);
            }
            if self.is_pinned(after) {
                if let Some(summary) = summary {
                    self.set(item, COVERS, Some(json(&(summary.first, summary.last))?));
                }
                self.pin_step(item, topic)?;
            }
        }
        Ok(())
    }

    /// Writes all that a topic is in a sequence.
    fn pin_step(&mut self, item: Item, topic: &Topic) -> Result<()> {
        let known = self.records.get(item).into_iter().flat_map(BTreeMap::keys);
        for name in known.filter(|name| parts::is_of_step(name)) {
            self.set(item, name, None);
        }
        for (name, value) in parts::split_step(topic.content.part)? {
            self.set(item, &name, Some(value));
        }
        Ok(())
    }

    fn lists(
        &mut self,
        sheet: u64,
        topic: TopicId,
        before: Option<&TopicParts>,
        after: &TopicParts,
    ) -> Result<()> {
        for (index, list) in List::ALL.into_iter().enumerate() {
            if before.is_some_and(|before| before.lists[index] == after.lists[index]) {
                continue;
            }
            let entries = self.records.entries(sheet, topic, list)?.into_iter();
            let old = entries.map(|entry| (entry.key, parts::split_entry(entry.value.to_owned())));
            let new = after.lists[index].iter().cloned().map(parts::split_entry);
            let item = |key| Item::Entry(sheet, topic, list, key);
            self.list(item, old.collect(), new.collect())?;
        }
        Ok(())
    }

    fn frames(&mut self, before: Option<&Sheet>, after: &Sheet, index: &Index) -> Result<()> {
        for (id, topic) in &after.topics {
            let known = before.and_then(|before| before.topics.get(id));
            let old = known.map_or(&[][..], |known| &known.boundaries);
            if old == topic.boundaries && !self.is_pinned(after) {
                continue;
            }
            let mut split = |frames: &[_]| -> Result<Vec<Fields>> {
                let frames = frames.iter();
                let split = frames.map(|frame| parts::split_frame(*id, frame, self.shelf));
                split.collect()
            };
            let (old, new) = (split(old)?, split(&topic.boundaries)?);
            let keys = index.frames.get(id).into_iter().flatten().copied();
            let item = |key| Item::Frame(after.id, key);
            let covers: Vec<_> = new.iter().map(|frame| frame.get(COVERS).cloned()).collect();
            let keys = self.list(item, keys.zip(old).collect(), new)?;
            if self.is_pinned(after) {
                for (key, covers) in keys.into_iter().zip(covers) {
                    self.set(item(key), COVERS, covers);
                }
            }
        }
        Ok(())
    }

    /// Writes a list whose items have keys that the document does not show.
    /// Returns the keys.
    fn list(
        &mut self,
        item: impl Fn(u64) -> Item,
        before: Vec<(u64, Fields)>,
        after: Vec<Fields>,
    ) -> Result<Vec<u64>> {
        let found = pair(&before, &after);
        let kept: HashSet<usize> = found.iter().flatten().copied().collect();
        for (index, (key, _)) in before.iter().enumerate() {
            if !kept.contains(&index) {
                self.delete(item(*key));
            }
        }
        let mut items = Vec::new();
        for (found, fields) in found.into_iter().zip(after) {
            let known = found.map(|index| &before[index]);
            let key = known.map_or_else(|| self.random.id(), |(key, _)| *key);
            self.put(item(key), known.map(|(_, fields)| fields), fields);
            items.push((item(key), key, known.is_some()));
        }
        let keys = items.iter().map(|(_, key, _)| *key).collect();
        self.sort(items)?;
        Ok(keys)
    }

    fn is_pinned(&self, sheet: &Sheet) -> bool {
        self.pinned.contains(&sheet.id)
    }

    fn places(&mut self, before: Option<&Sheet>, after: &Sheet, index: &Index) -> Result<()> {
        let is_pinned = self.is_pinned(after);
        let is_same = |old: Option<&[TopicId]>, new: &[TopicId]| {
            !is_pinned && old.is_some_and(|old| old == new)
        };
        self.hang(after.id, Spot::Root, &[after.root], index)?;
        if !is_same(before.map(|sheet| &sheet.floating[..]), &after.floating) {
            self.hang(after.id, Spot::Floating, &after.floating, index)?;
        }
        for (id, topic) in &after.topics {
            let known = before.and_then(|before| before.get(*id));
            if !is_same(known.map(|known| &known.children[..]), &topic.children) {
                self.hang(after.id, Spot::Child(*id), &topic.children, index)?;
            }
            let ends = |topic: &Topic| -> Vec<TopicId> {
                topic.summaries.iter().map(|s| s.topic).collect()
            };
            let (old, new) = (known.map(ends), ends(topic));
            if !is_same(old.as_deref(), &new) {
                self.hang(after.id, Spot::Summary(*id), &new, index)?;
            }
        }
        Ok(())
    }

    /// Hangs all topics of one spot there, in this order.
    fn hang(&mut self, sheet: u64, spot: Spot, ids: &[TopicId], index: &Index) -> Result<()> {
        let mut places = Vec::new();
        for id in ids {
            let fields = self.records.get(Item::Topic(sheet, *id));
            places.push(fields.map(parts::place_of).transpose()?.flatten());
        }
        let was_here = |id: &TopicId| index.spots.get(id) == Some(&spot);
        let known = places.iter().zip(ids);
        let known: Vec<_> = known
            .map(|(place, id)| {
                let place = place.as_ref().filter(|_| was_here(id))?;
                Some((place.order.as_str(), id.0))
            })
            .collect();
        let orders = arrange(&known, &self.tag);
        for ((id, place), order) in ids.iter().zip(places).zip(orders) {
            let shown = index.spots.get(id).copied();
            let place = self.place(place, spot, shown, order, self.pinned.contains(&sheet));
            self.set(Item::Topic(sheet, *id), PLACE, Some(json(&place)?));
        }
        Ok(())
    }

    /// `shown` is where the topic was, which may not be what `known` says.
    fn place(
        &self,
        known: Option<Place>,
        spot: Spot,
        shown: Option<Spot>,
        order: Option<String>,
        is_pinned: bool,
    ) -> Place {
        let Some(known) = known else {
            return Place {
                order: order.unwrap_or_default(),
                spot,
                moved: 0,
                before: None,
            };
        };
        let order = order.unwrap_or(known.order);
        let is_here = shown == Some(spot);
        if is_here && (known.spot == spot || !is_pinned) {
            return Place { order, ..known };
        }
        Place {
            order,
            spot,
            moved: self.clock,
            before: if is_here { known.before } else { shown },
        }
    }
}

/// Whether a hidden step may be shown after a change, which its author would not
/// expect. The rest needs participants that are gone, and is shown again only
/// together with them.
fn would_appear(part: Part, after: &Sheet) -> bool {
    match part {
        // In other sheets steps are shapes.
        _ if !after.is_sequence() => true,
        Part::Branch => true,
        Part::Deactivate { who } => after.get(who).is_some(),
        _ => false,
    }
}

/// The summaries of a sheet by the topic they lead to.
fn summaries(sheet: &Sheet) -> HashMap<TopicId, &Summary> {
    let topics = sheet.topics.values();
    let all = topics.flat_map(|topic| &topic.summaries);
    all.map(|summary| (summary.topic, summary)).collect()
}

/// Finds out which items of a list became which. Equal ones are the same, then
/// lines between the same topics; what is left was changed, in order.
fn pair(before: &[(u64, Fields)], after: &[Fields]) -> Vec<Option<usize>> {
    let at_start = before.iter().zip(after);
    let start = at_start.take_while(|((_, a), b)| a == *b).count();
    let mut left: Vec<usize> = (start..before.len()).collect();
    let mut found: Vec<Option<usize>> = (0..after.len())
        .map(|index| Some(index).filter(|index| *index < start))
        .collect();
    let same_ends = |a: &Fields, b: &Fields| {
        ["from", "to"]
            .iter()
            .all(|end| a.contains_key(*end) && a.get(*end) == b.get(*end))
    };
    type Rule<'a> = &'a dyn Fn(&Fields, &Fields) -> bool;
    let rules: [Rule; 3] = [&|a, b| a == b, &same_ends, &|_, _| true];
    for rule in rules {
        for (found, fields) in found
            .iter_mut()
            .zip(after)
            .filter(|(found, _)| found.is_none())
        {
            let at = left
                .iter()
                .position(|index| rule(&before[*index].1, fields));
            *found = at.map(|at| left.remove(at));
        }
    }
    found
}
