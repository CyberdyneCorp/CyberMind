//! A document that several people edit at the same time.

use std::borrow::Borrow;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use anyhow::{Context, Result, anyhow, ensure};
use cybermind_core::ids::Random;
use cybermind_core::import::MAX_DEPTH;
use cybermind_core::{Document, FORMAT_VERSION, Sheet, TopicId};
use yrs::block::ClientID;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Any, Doc, GetString, ID, IdSet, Map, Options, Out, ReadTxn, StateVector, Text, TextPrelim,
    TextRef, Transact, TransactionMut, Update, WriteTxn,
};

use crate::files::{Digest, Files, Shelf};
use crate::guard::{Outline, ROOT, Run, inspect, inspect_version};
use crate::item::{Item, key, parse_key};
use crate::parts::NOTE;
use crate::read::{Reading, Records};
use crate::undo::{Direction, NOTES, Step, Steps};
use crate::write::{Changes, compare, misplaced, settle};

/// Largest change that someone makes at once, without pictures and files. What
/// undo or [`Shared::changes_since`] give may be as large as the document.
pub const MAX_UPDATE: usize = 8 * 1024 * 1024;
/// Largest document, with its history but without pictures and files.
pub const MAX_STATE: usize = 64 * 1024 * 1024;
/// Most updates that wait for earlier ones.
const MAX_WAITING: usize = 1000;

/// The origin of what others did. All the rest is sent to them.
const OTHERS: &str = "others";

/// What became of an update from someone else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    Merged,
    /// It builds on changes that have not arrived yet. It is kept until then.
    Waiting,
}

/// What became of updates that are passed on to others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Relayed {
    /// What was new in each of them, for the others. Nothing if it was known.
    Merged(Vec<Option<Vec<u8>>>),
    /// One of them builds on changes that are not here. None was kept.
    Missing,
}

/// The document would be larger than [`MAX_STATE`].
#[derive(Clone, Copy, Debug)]
pub struct TooLarge;

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("the map is too large")
    }
}

impl std::error::Error for TooLarge {}

/// One person's copy of a shared document.
///
/// It is changed like a [`cybermind_core::History`]. Every change gives an
/// update for the others, and [`Shared::receive`] takes theirs, in any order
/// and any number of times. Everyone who has the same updates has the same
/// document.
pub struct Shared {
    // Before `doc`, which it points into.
    steps: Steps,
    doc: Doc,
    /// The same as `doc`, but without what is kept for undo. Updates of others
    /// are tried here first.
    trial: Doc,
    /// What was new in the updates that `trial` got.
    news: Rc<RefCell<Vec<Vec<u8>>>>,
    /// The document has at most as many bytes, with its history.
    size: usize,
    /// Updates that `doc` made for the others.
    sent: Rc<RefCell<Vec<Vec<u8>>>>,
    client: u64,
    records: Records,
    reading: Reading,
    waiting: Vec<(Outline, Vec<u8>)>,
    shelf: Shelf,
    random: Random,
    /// Consecutive changes with the same key are undone together.
    merge_key: Option<String>,
}

/// What comes of updates that are not merged yet.
struct Rehearsal {
    /// For each update.
    news: Vec<Option<Vec<u8>>>,
    records: Records,
    reading: Reading,
}

/// A change that is not written yet, and what comes of it.
struct Plan {
    changes: Changes,
    records: Records,
    reading: Reading,
}

impl Shared {
    /// Begins to share a document.
    pub fn new(document: &Document, files: Box<dyn Files>) -> Result<Shared> {
        Self::new_with(document, files, seed()?)
    }

    /// Joins with what [`Shared::state`] gave someone else.
    pub fn open(state: &[u8], files: Box<dyn Files>) -> Result<Shared> {
        Self::open_with(state, files, seed()?)
    }

    /// Like [`Shared::new`], with chosen random numbers. Two copies must never
    /// have the same.
    pub fn new_with(document: &Document, files: Box<dyn Files>, seed: u64) -> Result<Shared> {
        let mut document = document.clone();
        check(&document)?;
        let (mut shelf, mut random) = (Shelf::new(files), Random::new(seed));
        let nothing = Reading {
            document: Document {
                version: FORMAT_VERSION,
                sheets: Vec::new(),
                original: None,
            },
            sheets: Default::default(),
            clock: 1,
            missing: BTreeSet::new(),
        };
        let records = Records::default();
        let client = random.id();
        let changes = compare(
            &records,
            &nothing,
            &mut document,
            &mut shelf,
            &mut random,
            client,
            &HashSet::new(),
        )?;
        let doc = new_doc(client);
        write_fields(&mut doc.transact_mut(), &changes);
        write_notes(&mut doc.transact_mut(), &changes);
        Self::with(doc, shelf, random)
    }

    /// Like [`Shared::open`], with chosen random numbers. Two copies must never
    /// have the same.
    pub fn open_with(state: &[u8], files: Box<dyn Files>, seed: u64) -> Result<Shared> {
        ensure!(state.len() <= MAX_STATE, TooLarge);
        Self::open_updates([state], files, seed)
    }

    /// Joins with a state and the updates that were merged after it, in this
    /// order. This is faster than receiving them, because the document is read
    /// only once.
    pub fn open_log(log: &[Vec<u8>], files: Box<dyn Files>) -> Result<Shared> {
        Self::open_updates(log.iter().map(Vec::as_slice), files, seed()?)
    }

    fn open_updates<'a>(
        updates: impl IntoIterator<Item = &'a [u8]>,
        files: Box<dyn Files>,
        seed: u64,
    ) -> Result<Shared> {
        let mut random = Random::new(seed);
        let doc = new_doc(random.id());
        for update in updates {
            let version = doc.transact().state_vector();
            let is_whole = inspect(update)?.fits(|client| version.get(&ClientID::new(client)));
            ensure!(is_whole, "parts of the map are missing");
            attempt(&doc, update)?;
        }
        Self::with(doc, Shelf::new(files), random)
    }

    fn with(doc: Doc, mut shelf: Shelf, mut random: Random) -> Result<Shared> {
        let records = scan(&doc)?;
        let reading = Reading::new(&records, &mut shelf, &mut random)?;
        let sent = watch(&doc, |is_from_others| !is_from_others)?;
        let mut shared = Shared {
            steps: Steps::new(&doc),
            client: doc.client_id().get(),
            trial: Doc::new(),
            news: Rc::default(),
            size: 0,
            doc,
            sent,
            records,
            reading,
            waiting: Vec::new(),
            shelf,
            random,
            merge_key: None,
        };
        shared.reset_trial()?;
        ensure!(shared.has_room(0), TooLarge);
        Ok(shared)
    }

    pub fn document(&self) -> &Document {
        &self.reading.document
    }

    /// Changes the document as one undo step. Returns the update for the
    /// others, unless nothing changed. If the change is refused, for example
    /// because the document would get too large, everything stays as it was.
    pub fn change<R>(
        &mut self,
        edit: impl FnOnce(&mut Document) -> R,
    ) -> Result<(R, Option<Vec<u8>>)> {
        self.merge_key = None;
        self.apply(edit)
    }

    /// Like [`Shared::change`], but repeated calls with the same key (typing in
    /// a field, dragging a slider) are undone together.
    pub fn change_merged<R>(
        &mut self,
        key: &str,
        edit: impl FnOnce(&mut Document) -> R,
    ) -> Result<(R, Option<Vec<u8>>)> {
        let is_same = self.merge_key.as_deref() == Some(key);
        self.merge_key = is_same.then(|| key.to_owned());
        let (result, update) = self.apply(edit)?;
        if update.is_some() {
            self.merge_key = Some(key.to_owned());
        }
        Ok((result, update))
    }

    fn apply<R>(&mut self, edit: impl FnOnce(&mut Document) -> R) -> Result<(R, Option<Vec<u8>>)> {
        let mut after = self.document().clone();
        let result = edit(&mut after);
        if after == *self.document() {
            return Ok((result, None));
        }
        check(&after)?;
        // What others did is no part of this step.
        let settled = settle(&self.records, &self.reading)?;
        let base = changed(&self.records, &settled);
        let Some(mut plan) = self.plan(&base, &mut after, &HashSet::new())? else {
            return Ok((result, None));
        };
        let wrong = misplaced(&after, &plan.reading.document);
        if !wrong.is_empty() {
            plan = self.plan(&base, &mut after, &wrong)?.unwrap_or(plan);
        }
        if self.merge_key.is_none() {
            self.steps.begin();
        }
        let mut changes = settled;
        changes.extend(plan.changes.clone());
        self.write(&changes);
        self.steps.record(&base, &plan.changes);
        (self.records, self.reading) = (plan.records, plan.reading);
        Ok((result, self.send()?))
    }

    fn write(&self, changes: &Changes) {
        write_fields(&mut self.doc.transact_mut(), changes);
        if changes.keys().any(|(_, field)| field == NOTE) {
            write_notes(&mut self.doc.transact_mut_with(NOTES), changes);
        }
    }

    /// Finds out how to get from `base` to `after`, if anything is different.
    fn plan(
        &mut self,
        base: &Records,
        after: &mut Document,
        pinned: &HashSet<u64>,
    ) -> Result<Option<Plan>> {
        let changes = compare(
            base,
            &self.reading,
            after,
            &mut self.shelf,
            &mut self.random,
            self.client,
            pinned,
        )?;
        if changes.is_empty() {
            return Ok(None);
        }
        let size = size(&changes);
        ensure!(size <= MAX_UPDATE, "the change is too large");
        ensure!(self.has_room(size), TooLarge);
        let records = changed(base, &changes);
        let reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
        Ok(Some(Plan {
            changes,
            records,
            reading,
        }))
    }

    /// Whether the document stays small enough with this many bytes more.
    /// Counts exactly only when it could be too large.
    fn has_room(&mut self, more: usize) -> bool {
        if self.size + more > MAX_STATE {
            self.size = self.state().len();
        }
        self.size + more <= MAX_STATE
    }

    /// Takes back one's own last change, and leaves what others did since.
    /// Returns the update for the others, unless there was nothing to undo.
    /// If nothing is left of the change, the one before it is taken back.
    pub fn undo(&mut self) -> Result<Option<Vec<u8>>> {
        self.step(Direction::Undo)
    }

    pub fn redo(&mut self) -> Result<Option<Vec<u8>>> {
        self.step(Direction::Redo)
    }

    pub fn can_undo(&self) -> bool {
        self.steps.can(Direction::Undo)
    }

    pub fn can_redo(&self) -> bool {
        self.steps.can(Direction::Redo)
    }

    fn step(&mut self, direction: Direction) -> Result<Option<Vec<u8>>> {
        self.merge_key = None;
        while let Some(step) = self.steps.take(direction) {
            match self.take(direction, &step) {
                Ok(true) => break,
                Ok(false) => {}
                Err(problem) => {
                    self.steps.put_back(direction, step);
                    return Err(problem);
                }
            }
        }
        self.send()
    }

    /// Returns whether anything was left to take back.
    fn take(&mut self, direction: Direction, step: &Step) -> Result<bool> {
        let mut changes = step.back(&self.records);
        let size = size(&changes) + step.note_size();
        ensure!(self.has_room(size), TooLarge);
        let mut records = changed(&self.records, &changes);
        let mut reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
        self.write(&changes);
        let has_notes = self.steps.take_notes(direction, step);
        if changes.is_empty() && !has_notes {
            return Ok(false);
        }
        if has_notes {
            let notes = self.notes(step);
            records = changed(&records, &notes);
            reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
            changes.extend(notes);
        }
        self.steps
            .turn(direction, &self.records, &changes, has_notes);
        (self.records, self.reading) = (records, reading);
        Ok(true)
    }

    /// The notes that a step changed, as they are now.
    fn notes(&self, step: &Step) -> Changes {
        let txn = self.doc.transact();
        let map = txn.get_map(ROOT);
        let text = |item: Item| match map.as_ref()?.get(&txn, &key(item, NOTE))? {
            Out::YText(text) => Some(text.get_string(&txn)),
            _ => None,
        };
        let notes = step.notes();
        notes
            .map(|item| ((item, NOTE.to_owned()), text(item)))
            .collect()
    }

    /// Collects the updates for the others.
    fn send(&mut self) -> Result<Option<Vec<u8>>> {
        let mut sent = std::mem::take(&mut *self.sent.borrow_mut());
        let update = match sent.len() {
            0 => return Ok(None),
            1 => sent.remove(0),
            _ => yrs::merge_updates_v1(sent)?,
        };
        attempt(&self.trial, &update)?;
        self.size += update.len();
        Ok(Some(update))
    }

    /// Merges an update from someone else. If it is refused, the document
    /// stays as it was.
    pub fn receive(&mut self, update: &[u8]) -> Result<Received> {
        ensure!(update.len() <= MAX_STATE, "the update is too large");
        let outline = inspect(update)?;
        let received = self.merge(update, &outline)?;
        if received == Received::Waiting {
            self.wait(update, outline)?;
            return Ok(received);
        }
        // One that arrived earlier may fit now.
        let mut index = 0;
        while index < self.waiting.len() {
            let (outline, update) = self.waiting.remove(index);
            match self.merge(&update, &outline) {
                Ok(Received::Merged) => index = 0,
                Ok(Received::Waiting) => {
                    self.waiting.insert(index, (outline, update));
                    index += 1;
                }
                // It can be refused only now that it can be read.
                Err(_) => {}
            }
        }
        Ok(received)
    }

    /// Merges updates that are passed on to others, for a server: either all of
    /// them or none. The document is read only once, so this is faster than one
    /// after the other. Unlike [`Shared::receive`] it keeps nothing that has to
    /// wait, because all that is merged must also be stored and passed on.
    pub fn relay(&mut self, updates: &[impl AsRef<[u8]>]) -> Result<Relayed> {
        let updates = updates.iter().map(AsRef::as_ref);
        let inspected = updates.map(|update| {
            ensure!(update.len() <= MAX_STATE, TooLarge);
            Ok((update, inspect(update)?))
        });
        let updates: Vec<(&[u8], Outline)> = inspected.collect::<Result<_>>()?;
        let Some(tried) = self.rehearse(&updates)? else {
            return Ok(Relayed::Missing);
        };
        for (update, _) in &updates {
            apply(&self.doc, update)?;
        }
        (self.records, self.reading) = (tried.records, tried.reading);
        Ok(Relayed::Merged(tried.news))
    }

    /// The client ids of all changes in an update that are not here yet. Whoever
    /// passes it on must check that they belong to the sender. Deletions name
    /// no one.
    pub fn authors(&self, update: &[u8]) -> Result<BTreeSet<u64>> {
        let version = self.doc.transact().state_vector();
        authors(update, |client| version.get(&ClientID::new(client)))
    }

    /// Whether an update has nothing new, neither changes nor deletions. This is
    /// much cheaper than merging it.
    pub fn has(&self, update: &[u8]) -> Result<bool> {
        let outline = inspect(update)?;
        let txn = self.doc.transact();
        let version = txn.state_vector();
        let is_known = |run: &Run| run.end <= version.get(&ClientID::new(run.client));
        if !outline.runs.iter().chain(&outline.deleted).all(is_known) {
            return Ok(false);
        }
        if outline.deleted.is_empty() {
            return Ok(true);
        }
        let mut deleted = IdSet::new();
        for run in &outline.deleted {
            let first = ID::new(ClientID::new(run.client), run.start);
            deleted.insert(first, run.end - run.start);
        }
        deleted.diff_with(&txn.snapshot().delete_set);
        Ok(deleted.is_empty())
    }

    /// Whether an update has nothing at all, whatever the document.
    pub fn is_empty(update: &[u8]) -> Result<bool> {
        let outline = inspect(update)?;
        Ok(outline.runs.is_empty() && outline.deleted.is_empty())
    }

    /// Bytes of the document with its history, or a few more.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The client ids of all changes in an update.
    pub fn authors_of(update: &[u8]) -> Result<BTreeSet<u64>> {
        authors(update, |_| 0)
    }

    fn wait(&mut self, update: &[u8], outline: Outline) -> Result<()> {
        if self.waiting.iter().any(|(_, waiting)| waiting == update) {
            return Ok(());
        }
        let size: usize = self.waiting.iter().map(|(_, update)| update.len()).sum();
        ensure!(
            self.waiting.len() < MAX_WAITING && size + update.len() <= MAX_STATE,
            "too many changes are missing"
        );
        self.waiting.push((outline, update.to_vec()));
        Ok(())
    }

    fn merge(&mut self, update: &[u8], outline: &Outline) -> Result<Received> {
        let Some(tried) = self.rehearse(&[(update, outline)])? else {
            return Ok(Received::Waiting);
        };
        apply(&self.doc, update)?;
        (self.records, self.reading) = (tried.records, tried.reading);
        Ok(Received::Merged)
    }

    /// What the document would be with the updates. If one of them has to wait
    /// or is refused, `trial` is the same as `doc` again.
    fn rehearse(&mut self, updates: &[(&[u8], impl Borrow<Outline>)]) -> Result<Option<Rehearsal>> {
        let mut news = Vec::new();
        for (index, (update, outline)) in updates.iter().enumerate() {
            let tried = self.try_one(update, outline.borrow());
            if !matches!(tried, Ok(Received::Merged)) {
                // One that waits has changed nothing.
                if index > 0 || tried.is_err() {
                    self.reset_trial()?;
                }
                return tried.map(|_| None);
            }
            // An update is one transaction, so there is one part at most.
            news.push(self.news.take().pop());
        }
        let read = self.read_trial();
        if read.is_err() {
            self.reset_trial()?;
        }
        let (records, reading) = read?;
        Ok(Some(Rehearsal {
            news,
            records,
            reading,
        }))
    }

    fn try_one(&mut self, update: &[u8], outline: &Outline) -> Result<Received> {
        let version = self.trial.transact().state_vector();
        let known = |client| version.get(&ClientID::new(client));
        ensure!(
            outline.end(self.client) <= known(self.client),
            "someone else pretends to be this copy"
        );
        if !outline.fits(known) {
            return Ok(Received::Waiting);
        }
        // What this copy did itself is not news.
        self.news.take();
        attempt(&self.trial, update)?;
        self.size += update.len();
        Ok(Received::Merged)
    }

    fn read_trial(&mut self) -> Result<(Records, Reading)> {
        ensure!(self.has_room(0), TooLarge);
        let records = scan(&self.trial)?;
        let reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
        Ok((records, reading))
    }

    fn reset_trial(&mut self) -> Result<()> {
        let trial = new_doc(self.random.id());
        let state = encode(&self.doc);
        apply(&trial, &state)?;
        self.news = watch(&trial, |_| true)?;
        self.trial = trial;
        self.size = state.len();
        Ok(())
    }

    /// Everything, for someone who joins or for a file. Updates that wait for
    /// others are not part of it.
    pub fn state(&self) -> Vec<u8> {
        encode(&self.trial)
    }

    /// Says what this copy has, for [`Shared::changes_since`] of another one.
    pub fn version(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// An update with everything that a copy with this version lacks.
    pub fn changes_since(&self, version: &[u8]) -> Result<Vec<u8>> {
        inspect_version(version)?;
        let version = StateVector::decode_v1(version)?;
        Ok(self.trial.transact().encode_state_as_update_v1(&version))
    }

    /// Whether updates wait for others that have not arrived.
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Pictures and files that [`Files`] does not have yet. Until then they are
    /// in the document with their digest as contents.
    pub fn missing_files(&self) -> &BTreeSet<Digest> {
        &self.reading.missing
    }

    /// Names the relationships of a sheet, in their order in the document. Unlike
    /// their positions, the names stay when others add or delete some.
    pub fn lines(&self, sheet: u64) -> &[u64] {
        let index = self.reading.sheets.get(&sheet);
        index.map_or(&[], |index| &index.lines)
    }

    /// The same for the boundaries of a topic.
    pub fn frames(&self, sheet: u64, topic: TopicId) -> &[u64] {
        let index = self.reading.sheets.get(&sheet);
        let frames = index.and_then(|index| index.frames.get(&topic));
        frames.map_or(&[], Vec::as_slice)
    }

    /// Reads the document again after missing files have arrived.
    pub fn refresh_files(&mut self) -> Result<()> {
        self.reading = Reading::new(&self.records, &mut self.shelf, &mut self.random)?;
        Ok(())
    }
}

/// Makes one update of several, for example of all that was typed in a moment.
pub fn merge(updates: Vec<Vec<u8>>) -> Result<Vec<u8>> {
    Ok(yrs::merge_updates_v1(updates)?)
}

fn seed() -> Result<u64> {
    getrandom::u64().map_err(|error| anyhow!("the system has no random numbers: {error}"))
}

fn authors(update: &[u8], known: impl Fn(u64) -> u32) -> Result<BTreeSet<u64>> {
    let runs = inspect(update)?.runs.into_iter();
    let new = runs.filter(|run| run.end > known(run.client));
    Ok(new.map(|run| run.client).collect())
}

fn new_doc(client: u64) -> Doc {
    let doc = Doc::with_options(Options::with_client_id(ClientID::new(client)));
    doc.get_or_insert_map(ROOT);
    doc
}

/// Collects updates that the document makes, of those that are wanted. The
/// question is whether they come from others.
fn watch(
    doc: &Doc,
    is_wanted: impl Fn(bool) -> bool + 'static,
) -> Result<Rc<RefCell<Vec<Vec<u8>>>>> {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let updates = sent.clone();
    doc.observe_update_v1("updates", move |txn, event| {
        if is_wanted(txn.origin().is_some_and(|origin| *origin == OTHERS.into())) {
            updates.borrow_mut().push(event.update.clone());
        }
    })
    .map_err(|error| anyhow!("the map is in use: {error}"))?;
    Ok(sent)
}

fn encode(doc: &Doc) -> Vec<u8> {
    let all = StateVector::default();
    doc.transact().encode_state_as_update_v1(&all)
}

fn changed(records: &Records, changes: &Changes) -> Records {
    let mut records = records.clone();
    for ((item, field), value) in changes {
        records.set(*item, field, value.clone());
    }
    records
}

/// Refuses what others could not read.
fn check(document: &Document) -> Result<()> {
    ensure!(!document.sheets.is_empty(), "the map has no sheets");
    for sheet in &document.sheets {
        sheet.validate()?;
        ensure!(is_shallow(sheet), "the map is nested too deeply");
    }
    Ok(())
}

/// About as many bytes as the update will have, rather more than less.
fn size(changes: &Changes) -> usize {
    let one = |(_, value): (_, &Option<String>)| 100 + value.as_ref().map_or(0, String::len);
    changes.iter().map(one).sum()
}

fn is_shallow(sheet: &Sheet) -> bool {
    let roots = std::iter::once(sheet.root).chain(sheet.floating.iter().copied());
    let mut level: Vec<_> = roots.collect();
    for _ in 0..MAX_DEPTH {
        let topics = level.iter().map(|id| sheet.topic(*id));
        let below = topics.flat_map(|topic| {
            let ends = topic.summaries.iter().map(|summary| summary.topic);
            topic.children.iter().copied().chain(ends)
        });
        level = below.collect();
    }
    level.is_empty()
}

fn apply(doc: &Doc, update: &[u8]) -> Result<()> {
    let update = Update::decode_v1(update).context("the update is damaged")?;
    let mut txn = doc.transact_mut_with(OTHERS);
    txn.apply_update(update).context("the update is damaged")?;
    // What it needs was there, so parts of it need each other.
    ensure!(!txn.has_missing_updates(), "the update is damaged");
    Ok(())
}

/// `yrs` panics when some updates contradict themselves. In a browser that ends
/// the app, which is why the server tries every update before passing it on.
fn attempt(doc: &Doc, update: &[u8]) -> Result<()> {
    let applied = catch_unwind(AssertUnwindSafe(|| apply(doc, update)));
    applied.unwrap_or_else(|_| {
        // Nobody knows what state it is in, so it is not even cleaned up.
        std::mem::forget(doc.clone());
        Err(anyhow!("the update is damaged"))
    })
}

fn scan(doc: &Doc) -> Result<Records> {
    let txn = doc.transact();
    let map = txn.get_map(ROOT).context("the map is empty")?;
    let mut records = Records::default();
    for (name, value) in map.iter(&txn) {
        let (item, field) = parse_key(name)?;
        let text = match value {
            Out::Any(Any::String(text)) if field != NOTE => text.to_string(),
            Out::YText(text) if field == NOTE => text.get_string(&txn),
            _ => anyhow::bail!("a field has the wrong type"),
        };
        records.set(item, field, Some(text));
    }
    Ok(records)
}

/// Writes all but the contents of notes. The texts of new ones are made here,
/// still empty. Undo does not take them back, so after redo a note is still the
/// one that others may have written into.
fn write_fields(txn: &mut TransactionMut, changes: &Changes) {
    let map = txn.get_or_insert_map(ROOT);
    for ((item, field), value) in changes {
        let name = key(*item, field);
        match value {
            None => {
                map.remove(txn, &name);
            }
            Some(_) if field == NOTE => {
                if map.get(txn, &name).is_none() {
                    map.insert(txn, name, TextPrelim::new(""));
                }
            }
            Some(value) => {
                map.insert(txn, name, value.as_str());
            }
        }
    }
}

fn write_notes(txn: &mut TransactionMut, changes: &Changes) {
    let map = txn.get_or_insert_map(ROOT);
    let notes = changes.iter().filter(|((_, field), _)| field == NOTE);
    for ((item, field), note) in notes {
        let text = map.get(txn, &key(*item, field));
        if let (Some(Out::YText(text)), Some(note)) = (text, note) {
            edit_text(txn, &text, note);
        }
    }
}

/// Replaces only what is between the first and last difference.
fn edit_text(txn: &mut TransactionMut, text: &TextRef, new: &str) {
    let old = text.get_string(txn);
    let same = |(a, b): &(char, char)| a == b;
    let length = |(a, _): (char, char)| a.len_utf8();
    let start = old.chars().zip(new.chars()).take_while(same);
    let start: usize = start.map(length).sum();
    let (old, new) = (&old[start..], &new[start..]);
    let end = old.chars().rev().zip(new.chars().rev()).take_while(same);
    let end: usize = end.map(length).sum();
    let removed = old.len() - end;
    if removed > 0 {
        text.remove_range(txn, start as u32, removed as u32);
    }
    if new.len() > end {
        text.insert(txn, start as u32, &new[..new.len() - end]);
    }
}
