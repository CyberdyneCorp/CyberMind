//! The open map: the user's own, or one that several people edit.

use anyhow::{Result, anyhow};
use cybermind_core::{Document, History};
use cybermind_live::Live;

/// Both kinds have undo, so the rest of the editor need not tell them apart.
pub(super) enum Book {
    Own(History),
    Shared(Box<Live>),
}

impl Book {
    pub fn new(document: Document) -> Self {
        Book::Own(History::new(document))
    }

    pub fn document(&self) -> &Document {
        match self {
            Book::Own(history) => history.document(),
            Book::Shared(live) => live.document(),
        }
    }

    pub fn shared(&self) -> Option<&Live> {
        match self {
            Book::Own(_) => None,
            Book::Shared(live) => Some(live),
        }
    }

    pub fn shared_mut(&mut self) -> Option<&mut Live> {
        match self {
            Book::Own(_) => None,
            Book::Shared(live) => Some(live),
        }
    }

    /// Applies a change as one undo step. Returns whether anything changed. A
    /// shared map can refuse a change, see [`Live::take_problem`].
    pub fn change<R>(&mut self, edit: impl FnOnce(&mut Document) -> R) -> (R, bool) {
        match self {
            Book::Own(history) => history.change(edit),
            Book::Shared(live) => live.change(None, edit),
        }
    }

    /// Repeated calls with the same key undo together.
    pub fn change_merged<R>(
        &mut self,
        key: &str,
        edit: impl FnOnce(&mut Document) -> R,
    ) -> (R, bool) {
        match self {
            Book::Own(history) => history.change_merged(key, edit),
            Book::Shared(live) => live.change(Some(key), edit),
        }
    }

    pub fn undo(&mut self) -> bool {
        match self {
            Book::Own(history) => history.undo(),
            Book::Shared(live) => live.undo(),
        }
    }

    pub fn redo(&mut self) -> bool {
        match self {
            Book::Own(history) => history.redo(),
            Book::Shared(live) => live.redo(),
        }
    }

    // ---- changes of an assistant ---------------------------------------

    /// A change that the user has not agreed to. In a shared map only the user
    /// sees it.
    pub fn suggest<R>(&mut self, key: &str, edit: impl FnOnce(&mut Document) -> R) -> (R, bool) {
        match self {
            Book::Own(history) => history.change_merged(key, edit),
            Book::Shared(live) => live.change_draft(edit),
        }
    }

    pub fn agree(&mut self) -> Result<()> {
        let Book::Shared(live) = self else {
            return Ok(());
        };
        if live.keep_draft() {
            return Ok(());
        }
        let problem = live.take_problem();
        Err(anyhow!(problem.unwrap_or_default()))
    }

    /// Goes back to how the map was before the suggestions.
    pub fn disagree(&mut self, before: &Document) {
        match self {
            Book::Own(history) => while history.document() != before && history.undo() {},
            Book::Shared(live) => live.discard_draft(),
        }
    }

    #[cfg(test)]
    pub fn can_undo(&self) -> bool {
        match self {
            Book::Own(history) => history.can_undo(),
            Book::Shared(_) => panic!("tests ask only for maps of one person"),
        }
    }
}
