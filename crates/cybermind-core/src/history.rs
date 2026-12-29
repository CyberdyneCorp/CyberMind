//! Undo and redo by snapshot. Topics are shared between snapshots, so a step
//! costs one reference count per topic plus whatever actually changed.

use crate::model::Document;

const LIMIT: usize = 500;

#[derive(Debug)]
pub struct History {
    document: Document,
    undo: Vec<Document>,
    redo: Vec<Document>,
    /// Consecutive edits with the same key collapse into one step.
    merge_key: Option<String>,
}

impl History {
    pub fn new(document: Document) -> Self {
        History {
            document,
            undo: Vec::new(),
            redo: Vec::new(),
            merge_key: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Applies a change as one undo step. Returns whether anything changed.
    pub fn change<R>(&mut self, edit: impl FnOnce(&mut Document) -> R) -> (R, bool) {
        self.merge_key = None;
        self.apply(edit)
    }

    /// Like [`History::change`], but repeated calls with the same key (typing in
    /// a field, dragging a slider) undo together.
    pub fn change_merged<R>(
        &mut self,
        key: &str,
        edit: impl FnOnce(&mut Document) -> R,
    ) -> (R, bool) {
        if self.merge_key.as_deref() == Some(key) {
            let before = self.document.clone();
            let result = edit(&mut self.document);
            return (result, self.document != before);
        }
        let (result, changed) = self.apply(edit);
        if changed {
            self.merge_key = Some(key.to_owned());
        }
        (result, changed)
    }

    fn apply<R>(&mut self, edit: impl FnOnce(&mut Document) -> R) -> (R, bool) {
        let before = self.document.clone();
        let result = edit(&mut self.document);
        let changed = self.document != before;
        if changed {
            self.undo.push(before);
            if self.undo.len() > LIMIT {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        (result, changed)
    }

    pub fn undo(&mut self) -> bool {
        self.merge_key = None;
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo
            .push(std::mem::replace(&mut self.document, previous));
        true
    }

    pub fn redo(&mut self) -> bool {
        self.merge_key = None;
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.document, next));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
