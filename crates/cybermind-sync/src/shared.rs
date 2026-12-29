//! A document that several people edit at the same time.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, ensure};
use cybermind_core::ids::Random;
use cybermind_core::import::MAX_DEPTH;
use cybermind_core::{Document, FORMAT_VERSION, Sheet};
use yrs::block::ClientID;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Any, Doc, GetString, Map, MapRef, Options, Out, ReadTxn, StateVector, Text, TextPrelim,
    TextRef, Transact, TransactionMut, UndoManager, Update, WriteTxn,
};

use crate::files::{Digest, Files, Shelf};
use crate::guard::{ROOT, inspect, inspect_version};
use crate::item::{key, parse_key};
use crate::parts::NOTE;
use crate::read::{Reading, Records};
use crate::write::{Changes, compare};

/// Largest change, without pictures and files.
pub const MAX_UPDATE: usize = 8 * 1024 * 1024;
/// Largest document, with its history but without pictures and files.
pub const MAX_STATE: usize = 64 * 1024 * 1024;
/// Most updates that wait for earlier ones.
const MAX_WAITING: usize = 1000;

/// Who made a change. Only one's own can be undone.
const MINE: &str = "mine";
const OTHERS: &str = "others";

/// What became of an update from someone else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Received {
    Merged,
    /// It builds on changes that have not arrived yet. It is kept until then.
    Waiting,
}

/// One person's copy of a shared document.
///
/// It is changed like a [`cybermind_core::History`]. Every change gives an
/// update for the others, and [`Shared::receive`] takes theirs, in any order
/// and any number of times. Everyone who has the same updates has the same
/// document.
pub struct Shared {
    // Before `doc`, which it points into.
    undo: UndoManager,
    doc: Doc,
    /// The same as `doc`. Updates of others are tried here first.
    trial: Doc,
    /// Updates that `doc` made for the others.
    sent: Rc<RefCell<Vec<Vec<u8>>>>,
    client: u64,
    records: Records,
    reading: Reading,
    waiting: Vec<Vec<u8>>,
    shelf: Shelf,
    random: Random,
    /// Consecutive changes with the same key are undone together.
    merge_key: Option<String>,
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
        let changes = compare(&records, &nothing, &mut document, &mut shelf, &mut random)?;
        let doc = new_doc(random.id());
        write(&mut doc.transact_mut(), &changes);
        Self::with(doc, shelf, random)
    }

    /// Like [`Shared::open`], with chosen random numbers. Two copies must never
    /// have the same.
    pub fn open_with(state: &[u8], files: Box<dyn Files>, seed: u64) -> Result<Shared> {
        ensure!(state.len() <= MAX_STATE, "the map is too large");
        let mut random = Random::new(seed);
        let doc = new_doc(random.id());
        inspect(state)?;
        attempt(&doc, state)?;
        ensure!(!is_waiting(&doc), "parts of the map are missing");
        Self::with(doc, Shelf::new(files), random)
    }

    fn with(doc: Doc, mut shelf: Shelf, mut random: Random) -> Result<Shared> {
        let records = scan(&doc)?;
        let reading = Reading::new(&records, &mut shelf, &mut random)?;
        let sent = Rc::new(RefCell::new(Vec::new()));
        let updates = sent.clone();
        doc.observe_update_v1("sent", move |txn, event| {
            if txn.origin().is_none_or(|origin| *origin != OTHERS.into()) {
                updates.borrow_mut().push(event.update.clone());
            }
        })
        .map_err(|error| anyhow!("the map is in use: {error}"))?;
        let mut undo = UndoManager::with_options(yrs::undo::Options {
            // Time stands still: `reset` alone says where a step ends.
            capture_timeout_millis: 1,
            timestamp: Arc::new(|| 1),
            tracked_origins: [MINE.into()].into(),
            capture_transaction: None,
            init_undo_stack: Vec::new(),
            init_redo_stack: Vec::new(),
        });
        undo.expand_scope(&doc, &doc.get_or_insert_map(ROOT));
        let mut shared = Shared {
            undo,
            client: doc.client_id().get(),
            trial: Doc::new(),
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
        let changes = compare(
            &self.records,
            &self.reading,
            &mut after,
            &mut self.shelf,
            &mut self.random,
        )?;
        if changes.is_empty() {
            return Ok((result, None));
        }
        ensure!(size(&changes) <= MAX_UPDATE, "the change is too large");
        let mut records = self.records.clone();
        for ((item, field), value) in &changes {
            records.set(*item, field, value.clone());
        }
        let reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
        if self.merge_key.is_none() {
            self.undo.reset();
        }
        write(&mut self.doc.transact_mut_with(MINE), &changes);
        (self.records, self.reading) = (records, reading);
        Ok((result, self.send()?))
    }

    /// Takes back one's own last change, and leaves what others did since.
    /// Returns the update for the others, unless there was nothing to undo.
    pub fn undo(&mut self) -> Result<Option<Vec<u8>>> {
        self.step(UndoManager::undo_blocking, UndoManager::redo_blocking)
    }

    pub fn redo(&mut self) -> Result<Option<Vec<u8>>> {
        self.step(UndoManager::redo_blocking, UndoManager::undo_blocking)
    }

    pub fn can_undo(&self) -> bool {
        self.undo.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.undo.can_redo()
    }

    fn step(
        &mut self,
        step: fn(&mut UndoManager) -> bool,
        back: fn(&mut UndoManager) -> bool,
    ) -> Result<Option<Vec<u8>>> {
        self.merge_key = None;
        self.undo.reset();
        if !step(&mut self.undo) {
            return Ok(None);
        }
        let read = scan(&self.doc).and_then(|records| {
            let reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
            Ok((records, reading))
        });
        match read {
            Ok(read) => (self.records, self.reading) = read,
            Err(problem) => {
                back(&mut self.undo);
                self.send()?;
                return Err(problem);
            }
        }
        self.send()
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
        Ok(Some(update))
    }

    /// Merges an update from someone else. If it is refused, the document
    /// stays as it was.
    pub fn receive(&mut self, update: &[u8]) -> Result<Received> {
        ensure!(update.len() <= MAX_UPDATE, "the update is too large");
        let received = self.merge(update)?;
        if received == Received::Waiting {
            self.wait(update)?;
            return Ok(received);
        }
        // One that arrived earlier may fit now.
        let mut index = 0;
        while index < self.waiting.len() {
            let update = self.waiting.remove(index);
            match self.merge(&update) {
                Ok(Received::Merged) => index = 0,
                Ok(Received::Waiting) => {
                    self.waiting.insert(index, update);
                    index += 1;
                }
                // It can be refused only now that it can be read.
                Err(_) => {}
            }
        }
        Ok(received)
    }

    fn wait(&mut self, update: &[u8]) -> Result<()> {
        if self.waiting.iter().any(|waiting| waiting == update) {
            return Ok(());
        }
        let size: usize = self.waiting.iter().map(Vec::len).sum();
        ensure!(
            self.waiting.len() < MAX_WAITING && size + update.len() <= MAX_STATE,
            "too many changes are missing"
        );
        self.waiting.push(update.to_vec());
        Ok(())
    }

    fn merge(&mut self, update: &[u8]) -> Result<Received> {
        let known = self.doc.transact().state_vector();
        for run in inspect(update)? {
            let known = known.get(&ClientID::new(run.client));
            ensure!(
                run.client != self.client || run.end <= known,
                "someone else pretends to be this copy"
            );
            if run.start > known {
                return Ok(Received::Waiting);
            }
        }
        let tried = self.attempt(update);
        if !matches!(tried, Ok(Some(_))) {
            self.reset_trial()?;
        }
        let Some((records, reading)) = tried? else {
            return Ok(Received::Waiting);
        };
        apply(&self.doc, update)?;
        (self.records, self.reading) = (records, reading);
        Ok(Received::Merged)
    }

    /// What the document would be with the update. `None` if something is
    /// missing before it.
    fn attempt(&mut self, update: &[u8]) -> Result<Option<(Records, Reading)>> {
        attempt(&self.trial, update)?;
        if is_waiting(&self.trial) {
            return Ok(None);
        }
        let records = scan(&self.trial)?;
        let reading = Reading::new(&records, &mut self.shelf, &mut self.random)?;
        Ok(Some((records, reading)))
    }

    fn reset_trial(&mut self) -> Result<()> {
        let trial = new_doc(self.random.id());
        apply(&trial, &self.state())?;
        self.trial = trial;
        Ok(())
    }

    /// Everything, for someone who joins or for a file. Updates that wait for
    /// others are not part of it.
    pub fn state(&self) -> Vec<u8> {
        let all = StateVector::default();
        self.doc.transact().encode_state_as_update_v1(&all)
    }

    /// Says what this copy has, for [`Shared::changes_since`] of another one.
    pub fn version(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// An update with everything that a copy with this version lacks.
    pub fn changes_since(&self, version: &[u8]) -> Result<Vec<u8>> {
        inspect_version(version)?;
        let version = StateVector::decode_v1(version)?;
        Ok(self.doc.transact().encode_state_as_update_v1(&version))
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

    /// Reads the document again after missing files have arrived.
    pub fn refresh_files(&mut self) -> Result<()> {
        self.reading = Reading::new(&self.records, &mut self.shelf, &mut self.random)?;
        Ok(())
    }
}

fn seed() -> Result<u64> {
    getrandom::u64().map_err(|error| anyhow!("the system has no random numbers: {error}"))
}

fn new_doc(client: u64) -> Doc {
    let doc = Doc::with_options(Options::with_client_id(ClientID::new(client)));
    doc.get_or_insert_map(ROOT);
    doc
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

fn is_waiting(doc: &Doc) -> bool {
    doc.transact().has_missing_updates()
}

fn apply(doc: &Doc, update: &[u8]) -> Result<()> {
    let update = Update::decode_v1(update).context("the update is damaged")?;
    let mut txn = doc.transact_mut_with(OTHERS);
    txn.apply_update(update).context("the update is damaged")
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
    let mut size = 0;
    for (name, value) in map.iter(&txn) {
        let (item, field) = parse_key(name)?;
        let text = match value {
            Out::Any(Any::String(text)) if field != NOTE => text.to_string(),
            Out::YText(text) if field == NOTE => text.get_string(&txn),
            _ => anyhow::bail!("a field has the wrong type"),
        };
        size += name.len() + text.len();
        ensure!(size <= MAX_STATE, "the map is too large");
        records.set(item, field, Some(text));
    }
    Ok(records)
}

fn write(txn: &mut TransactionMut, changes: &Changes) {
    let map = txn.get_or_insert_map(ROOT);
    for ((item, field), value) in changes {
        let name = key(*item, field);
        match value {
            None => {
                map.remove(txn, &name);
            }
            Some(note) if field == NOTE => write_note(txn, &map, name, note),
            Some(value) => {
                map.insert(txn, name, value.as_str());
            }
        }
    }
}

fn write_note(txn: &mut TransactionMut, map: &MapRef, name: String, note: &str) {
    match map.get(txn, &name) {
        Some(Out::YText(text)) => edit_text(txn, &text, note),
        _ => {
            map.insert(txn, name, TextPrelim::new(note));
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
