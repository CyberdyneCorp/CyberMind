//! The steps that a person can take back, without what others did.
//!
//! A step knows what each field was before and after it. A field goes back only
//! if it still has the value from the step, so what others wrote stays. `yrs`
//! can undo too, but it removes a field if someone else wrote it at the same
//! time and lost. It is used only for notes, which merge by character.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use yrs::{Doc, UndoManager};

use crate::guard::ROOT;
use crate::item::Item;
use crate::parts::NOTE;
use crate::read::Records;
use crate::write::Changes;

/// The origin of changes inside of notes.
pub(crate) const NOTES: &str = "notes";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Undo,
    Redo,
}

/// What one step changed: the values before and after it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Step {
    values: BTreeMap<(Item, String), (Option<String>, Option<String>)>,
    /// How many steps `yrs` has, with this one, if it has this one.
    notes: Option<usize>,
}

impl Step {
    /// The fields that go back. Others have changed the rest since, and notes
    /// are left to `yrs`.
    pub fn back(&self, records: &Records) -> Changes {
        let values = self.values.iter().filter(|((_, field), _)| field != NOTE);
        let values = values.filter(|((item, field), (_, after))| {
            let now = records.get(*item).and_then(|fields| fields.get(field));
            now == after.as_ref()
        });
        let back = values.map(|(name, (before, _))| (name.clone(), before.clone()));
        back.collect()
    }

    pub fn notes(&self) -> impl Iterator<Item = Item> {
        let notes = self.values.keys().filter(|(_, field)| field == NOTE);
        notes.map(|(item, _)| *item)
    }

    /// About as many bytes as the notes grow at most.
    pub fn note_size(&self) -> usize {
        let notes = self.values.iter().filter(|((_, field), _)| field == NOTE);
        let sizes = notes.map(|(_, (before, _))| 100 + before.as_ref().map_or(0, String::len));
        sizes.sum()
    }

    fn add(&mut self, before: &Records, changes: &Changes) {
        for (name, after) in changes {
            let (item, field) = name;
            let known = self.values.entry(name.clone()).or_insert_with(|| {
                let before = before.get(*item).and_then(|fields| fields.get(field));
                (before.cloned(), None)
            });
            known.1 = after.clone();
        }
    }
}

pub(crate) struct Steps {
    done: Vec<Step>,
    undone: Vec<Step>,
    notes: UndoManager,
    /// How many steps `yrs` had before the last one began.
    depth: usize,
}

impl Steps {
    pub fn new(doc: &Doc) -> Steps {
        let mut notes = UndoManager::with_options(yrs::undo::Options {
            // Time stands still: `reset` alone says where a step ends.
            capture_timeout_millis: 1,
            timestamp: Arc::new(|| 1),
            tracked_origins: HashSet::from([NOTES.into()]),
            capture_transaction: None,
            init_undo_stack: Vec::new(),
            init_redo_stack: Vec::new(),
        });
        notes.expand_scope(doc, &doc.get_or_insert_map(ROOT));
        Steps {
            done: Vec::new(),
            undone: Vec::new(),
            notes,
            depth: 0,
        }
    }

    /// Call this before the next step is written.
    pub fn begin(&mut self) {
        self.notes.reset();
        self.depth = self.notes.undo_stack().len();
        self.done.push(Step::default());
    }

    /// Adds changes that were written to the step that began last.
    pub fn record(&mut self, before: &Records, changes: &Changes) {
        self.undone.clear();
        self.notes.clear_redo();
        let depth = self.notes.undo_stack().len();
        if let Some(step) = self.done.last_mut() {
            step.add(before, changes);
            step.notes = Some(depth).filter(|depth| *depth > self.depth);
        }
    }

    pub fn can(&self, direction: Direction) -> bool {
        match direction {
            Direction::Undo => !self.done.is_empty(),
            Direction::Redo => !self.undone.is_empty(),
        }
    }

    pub fn take(&mut self, direction: Direction) -> Option<Step> {
        self.from(direction).pop()
    }

    /// The step could not be taken.
    pub fn put_back(&mut self, direction: Direction, step: Step) {
        self.from(direction).push(step);
    }

    /// The step was taken and changed this, so it can go the other way.
    /// `has_notes` is what [`Steps::take_notes`] returned.
    pub fn turn(
        &mut self,
        direction: Direction,
        before: &Records,
        changes: &Changes,
        has_notes: bool,
    ) {
        let mut step = Step::default();
        step.add(before, changes);
        let (depth, to) = match direction {
            Direction::Undo => (self.notes.redo_stack().len(), &mut self.undone),
            Direction::Redo => (self.notes.undo_stack().len(), &mut self.done),
        };
        step.notes = has_notes.then_some(depth);
        to.push(step);
    }

    fn from(&mut self, direction: Direction) -> &mut Vec<Step> {
        match direction {
            Direction::Undo => &mut self.done,
            Direction::Redo => &mut self.undone,
        }
    }

    /// Takes back what the step did to notes. If nothing is left of that, `yrs`
    /// goes on with an earlier step, which is wrong here and is done again.
    /// Returns whether something was left.
    pub fn take_notes(&mut self, direction: Direction, step: &Step) -> bool {
        let Some(depth) = step.notes else {
            return false;
        };
        self.notes.reset();
        let count = |notes: &UndoManager| match direction {
            Direction::Undo => notes.undo_stack().len(),
            Direction::Redo => notes.redo_stack().len(),
        };
        if count(&self.notes) < depth {
            return false;
        }
        let is_done = match direction {
            Direction::Undo => self.notes.undo_blocking(),
            Direction::Redo => self.notes.redo_blocking(),
        };
        let is_other = is_done && count(&self.notes) + 1 < depth;
        if is_other {
            match direction {
                Direction::Undo => self.notes.redo_blocking(),
                Direction::Redo => self.notes.undo_blocking(),
            };
        }
        is_done && !is_other
    }
}
