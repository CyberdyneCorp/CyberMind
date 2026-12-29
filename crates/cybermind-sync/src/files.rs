//! Pictures and attached files stay outside of the CRDT. It holds only their
//! SHA-256, in the place where the document has the contents.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use cybermind_core::diagram::Row;
use cybermind_core::{
    Attachment, Blob, Callout, Content, Markers, Original, Picture, Target, TopicStyle,
};
use sha2::{Digest as _, Sha256};

/// The SHA-256 of a picture or file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Digest(pub [u8; 32]);

impl Digest {
    pub fn of(contents: &[u8]) -> Digest {
        Digest(Sha256::digest(contents).into())
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Where the contents are kept.
pub trait Files {
    /// Keeps contents that are new on this side.
    fn put(&mut self, digest: Digest, contents: &Blob);

    /// Whoever gets contents from elsewhere checks them against the digest.
    fn get(&self, digest: Digest) -> Option<Blob>;
}

/// Keeps everything in memory.
impl Files for HashMap<Digest, Blob> {
    fn put(&mut self, digest: Digest, contents: &Blob) {
        self.insert(digest, contents.clone());
    }

    fn get(&self, digest: Digest) -> Option<Blob> {
        HashMap::get(self, &digest).cloned()
    }
}

/// Translates between contents and digests.
pub(crate) struct Shelf {
    files: Box<dyn Files>,
    /// What the document holds now, by [`Blob::key`]. Large files must not be
    /// read again for every edit, and what is kept here keeps its key.
    known: HashMap<usize, (Digest, Blob)>,
    /// All digests that a document ever had as contents. The clipboard may
    /// still hold a topic with one, long after `known` has forgotten it.
    stand_ins: HashSet<Digest>,
}

impl Shelf {
    pub fn new(files: Box<dyn Files>) -> Self {
        Shelf {
            files,
            known: HashMap::new(),
            stand_ins: HashSet::new(),
        }
    }

    /// What stands for the contents in the CRDT.
    pub fn put(&mut self, contents: &mut Blob) {
        if as_digest(contents).is_some_and(|digest| self.stand_ins.contains(&digest)) {
            return;
        }
        let (digest, _) = self.known.entry(contents.key()).or_insert_with(|| {
            let digest = Digest::of(contents);
            self.files.put(digest, contents);
            (digest, contents.clone())
        });
        *contents = digest.0.to_vec().into();
    }

    /// Finds all contents that a document refers to, and forgets the others.
    pub fn fetch(&mut self) -> Fetch<'_> {
        let known = std::mem::take(&mut self.known).into_values();
        Fetch {
            old: known.collect(),
            shelf: self,
            missing: BTreeSet::new(),
        }
    }
}

pub(crate) struct Fetch<'a> {
    shelf: &'a mut Shelf,
    old: HashMap<Digest, Blob>,
    /// Contents that are not here yet. The document has the digest instead,
    /// which goes back unchanged into the CRDT.
    pub missing: BTreeSet<Digest>,
}

impl Fetch<'_> {
    pub fn get(&mut self, contents: &mut Blob) {
        let Some(digest) = as_digest(contents) else {
            return;
        };
        let old = self.old.get(&digest).cloned();
        match old.or_else(|| self.shelf.files.get(digest)) {
            Some(found) => *contents = found,
            None => {
                self.missing.insert(digest);
                self.shelf.stand_ins.insert(digest);
                return;
            }
        }
        let entry = (digest, contents.clone());
        self.shelf.known.insert(contents.key(), entry);
    }
}

fn as_digest(contents: &Blob) -> Option<Digest> {
    let bytes: &[u8] = contents;
    bytes.try_into().ok().map(Digest)
}

/// Checks what another person's app says about contents.
pub(crate) fn is_digest(contents: &Blob) -> bool {
    as_digest(contents).is_some()
}

/// Calls `visit` with all pictures and files of a topic.
///
/// Every field is named here and in `parts.rs`, so that a new one does not
/// compile until someone has decided how it merges:
/// - Contents of files must be visited here.
/// - Ids of topics may lead to topics that others have deleted. `read.rs` must
///   make sense of them, whatever was changed at the same time.
/// - Anything else merges as a whole, the last change wins. That needs no more
///   code. `parts.rs` lists what merges more finely.
pub(crate) fn visit_content(content: &mut Content, visit: &mut dyn FnMut(&mut Blob)) {
    let Content {
        title: _,
        note: _,
        link,
        callouts,
        start: _,
        due: _,
        labels: _,
        image,
        stereotype: _,
        rows,
        // Has fields of its own, see `parts.rs`.
        part: _,
        markers,
        style,
        structure: _,
        collapsed: _,
        original,
    } = content;
    match link {
        Some(Target::File(file)) => {
            let Attachment {
                name: _,
                data,
                source: _,
            } = file;
            visit(data);
        }
        Some(Target::Address(_) | Target::Topic { topic: _ } | Target::Sheet { sheet: _ })
        | None => {}
    }
    if let Some(picture) = image {
        let Picture {
            data,
            width: _,
            height: _,
            source: _,
        } = picture;
        visit(data);
    }
    for callout in callouts {
        let Callout { title: _, original } = callout;
        visit_original(original, visit);
    }
    for row in rows {
        let Row {
            name: _,
            kind: _,
            comment: _,
            keys: _,
            access: _,
            scope: _,
        } = row;
    }
    let Markers {
        priority: _,
        progress: _,
        flag: _,
        star: _,
        task: _,
        stickers: _,
    } = markers;
    let TopicStyle {
        shape: _,
        fill: _,
        text: _,
        branch: _,
        font_size: _,
        bold: _,
        italic: _,
        strike: _,
        size: _,
    } = style;
    visit_original(original, visit);
}

pub(crate) fn visit_original(
    original: &mut Option<Arc<Original>>,
    visit: &mut dyn FnMut(&mut Blob),
) {
    let Some(original) = original else { return };
    let Original { json: _, files } = &**original;
    // Most have none, and need no copy.
    if !files.is_empty() {
        let files = &mut Arc::make_mut(original).files;
        files.values_mut().for_each(visit);
    }
}
