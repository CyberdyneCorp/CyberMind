//! Pictures and attached files of a shared map, and which of them the server
//! does not have yet.

use std::cell::{Ref, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use cybermind_core::Blob;
use cybermind_sync::{Digest, Files};

#[derive(Default)]
pub(crate) struct Contents {
    pub known: HashMap<Digest, Blob>,
    /// Added on this side. They leave the list when the server has them.
    pub new: BTreeSet<Digest>,
}

/// Shared between the copy of a map and whoever talks to the server.
#[derive(Clone, Default)]
pub(crate) struct Shelf(Rc<RefCell<Contents>>);

impl Shelf {
    pub fn with(known: HashMap<Digest, Blob>, new: BTreeSet<Digest>) -> Shelf {
        Shelf(Rc::new(RefCell::new(Contents { known, new })))
    }

    pub fn contents(&self) -> Ref<'_, Contents> {
        self.0.borrow()
    }

    pub fn uploaded(&self, digest: Digest) {
        self.0.borrow_mut().new.remove(&digest);
    }

    pub fn arrived(&self, digest: Digest, contents: Blob) {
        self.0.borrow_mut().known.insert(digest, contents);
    }
}

impl Files for Shelf {
    fn put(&mut self, digest: Digest, contents: &Blob) {
        let mut shelf = self.0.borrow_mut();
        if shelf.known.insert(digest, contents.clone()).is_none() {
            shelf.new.insert(digest);
        }
    }

    fn get(&self, digest: Digest) -> Option<Blob> {
        self.contents().known.get(&digest).cloned()
    }
}

/// For a draft: what is only in it must not be sent to anyone.
pub(crate) struct DraftShelf {
    pub below: Shelf,
    pub own: HashMap<Digest, Blob>,
}

impl Files for DraftShelf {
    fn put(&mut self, digest: Digest, contents: &Blob) {
        self.own.insert(digest, contents.clone());
    }

    fn get(&self, digest: Digest) -> Option<Blob> {
        self.below
            .get(digest)
            .or_else(|| self.own.get(&digest).cloned())
    }
}
