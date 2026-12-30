//! One person's copy of a shared map: what to tell the server, and what to make
//! of what it says.

use std::collections::BTreeSet;
use std::time::Duration;

use anyhow::Result;
use cybermind_core::{Document, FORMAT_VERSION, TopicId};
use cybermind_sync::{Digest, Shared, contents, merge};
use serde::{Deserialize, Serialize};

use crate::messages::{Heard, Presence, Role, Say, Welcome, bytes};
use crate::shelf::{DraftShelf, Shelf};

/// The server takes no longer lists.
const MAX_SELECTED: usize = 50;
/// Pictures that are fetched at the same time. The server allows 4 for all
/// windows of a person.
const FETCHES: usize = 2;
const LONGEST_PAUSE: u64 = 60;

/// How things are between this copy and the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Not connected at the moment.
    Offline,
    Online,
    /// The person must sign in again.
    SignedOut,
    /// This copy will never be connected again.
    Over(Over),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// The person has no access any more.
    NoAccess,
    /// The owner has stopped sharing.
    Stopped,
    Deleted,
    /// The server does not take the changes of this copy.
    Refused,
}

/// What survives a restart of the app, next to the document.
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
    pub map: String,
    #[serde(with = "bytes")]
    state: Vec<u8>,
    role: Role,
    /// There are changes that the server has not confirmed.
    owes: bool,
    /// Digests of files that the server does not have.
    #[serde(default)]
    new_files: Vec<String>,
}

pub struct Live {
    pub map: String,
    shared: Shared,
    /// What the assistant makes of the map. The others see nothing of it until
    /// the person keeps it.
    draft: Option<Shared>,
    shelf: Shelf,
    role: Role,
    link: Link,
    /// The server reads only an older format, so it would refuse changes.
    is_newer: bool,
    /// The app needs the map as it is for a moment, and says why.
    frozen: Option<&'static str>,
    /// Why the last change was not made.
    problem: Option<String>,

    /// Between the welcome and the update after it: what the server has.
    catching_up: Option<Vec<u8>>,
    connection: String,
    people: Vec<Presence>,
    selection: Vec<String>,
    is_selection_new: bool,

    /// Changes since the last message, to send them together.
    unsent: Vec<Vec<u8>>,
    /// Numbers of changes that are not confirmed.
    waiting: BTreeSet<u32>,
    number: u32,
    /// The server may lack changes of this copy.
    owes: bool,
    uploading: BTreeSet<Digest>,
    fetching: BTreeSet<Digest>,
    /// Files that were not there, to ask again after a while.
    unknown: BTreeSet<Digest>,
    said: Vec<Say>,
    failures: u32,
}

impl Live {
    /// Prepares to share a document. The state goes to the server, then
    /// [`Live::shared`] begins with the name that it gives.
    pub fn prepare(document: &Document) -> Result<Prepared> {
        let shelf = Shelf::default();
        let shared = Shared::new(document, Box::new(shelf.clone()))?;
        Ok(Prepared { shared, shelf })
    }

    /// Opens a map with what the server says first.
    pub fn open(map: String, welcome: Welcome, state: &[u8]) -> Result<Live> {
        let shelf = Shelf::default();
        let shared = Shared::open(state, Box::new(shelf.clone()))?;
        let mut live = Live::with(map, shared, shelf, welcome.role);
        live.welcome(welcome);
        live.caught_up();
        Ok(live)
    }

    /// Goes on after a restart. `document` is only needed for its pictures.
    pub fn restore(kept: &Kept, document: &Document) -> Result<Live> {
        let new = kept.new_files.iter().map(|digest| digest.parse());
        let shelf = Shelf::with(contents(document), new.collect::<Result<_>>()?);
        let shared = Shared::open(&kept.state, Box::new(shelf.clone()))?;
        let mut live = Live::with(kept.map.clone(), shared, shelf, kept.role);
        live.owes = kept.owes;
        Ok(live)
    }

    fn with(map: String, shared: Shared, shelf: Shelf, role: Role) -> Live {
        Live {
            map,
            shared,
            draft: None,
            shelf,
            role,
            link: Link::Offline,
            is_newer: false,
            frozen: None,
            problem: None,
            catching_up: None,
            connection: String::new(),
            people: Vec::new(),
            selection: Vec::new(),
            is_selection_new: false,
            unsent: Vec::new(),
            waiting: BTreeSet::new(),
            number: 0,
            owes: false,
            uploading: BTreeSet::new(),
            fetching: BTreeSet::new(),
            unknown: BTreeSet::new(),
            said: Vec::new(),
            failures: 0,
        }
    }

    pub fn keep(&self) -> Kept {
        let new = &self.shelf.contents().new;
        Kept {
            map: self.map.clone(),
            state: self.shared.state(),
            role: self.role,
            owes: self.owes,
            new_files: new.iter().map(Digest::to_string).collect(),
        }
    }

    // ---- reading -------------------------------------------------------

    /// With the draft of the assistant, if there is one.
    pub fn document(&self) -> &Document {
        self.shown().document()
    }

    /// What the others see.
    pub fn settled_document(&self) -> &Document {
        self.shared.document()
    }

    fn shown(&self) -> &Shared {
        self.draft.as_ref().unwrap_or(&self.shared)
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }

    /// Names of the relationships of a sheet, see [`Shared::lines`].
    pub fn lines(&self, sheet: u64) -> &[u64] {
        self.shown().lines(sheet)
    }

    /// Names of the boundaries of a topic.
    pub fn frames(&self, sheet: u64, topic: TopicId) -> &[u64] {
        self.shown().frames(sheet, topic)
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn link(&self) -> Link {
        self.link
    }

    /// The others who have the map open.
    pub fn people(&self) -> &[Presence] {
        &self.people
    }

    /// Whether the server may lack something that was changed here.
    pub fn owes(&self) -> bool {
        self.owes
    }

    /// How many pictures and files have not arrived.
    pub fn missing_files(&self) -> usize {
        self.shared.missing_files().len()
    }

    /// Why the map cannot be changed.
    pub fn locked(&self) -> Option<&'static str> {
        if self.frozen.is_some() {
            return self.frozen;
        }
        match self.link {
            Link::Over(_) => Some("This map is not connected any more. Keep it as a copy first"),
            _ if self.role < Role::Editor => Some("You can only view this map"),
            _ if self.is_newer => Some("This map can be changed when its server has been updated"),
            _ => None,
        }
    }

    /// Refuses changes for a moment, and says why.
    pub fn freeze(&mut self, reason: Option<&'static str>) {
        self.frozen = reason;
    }

    /// Why the last change was not made, once.
    pub fn take_problem(&mut self) -> Option<String> {
        self.problem.take()
    }

    // ---- changing ------------------------------------------------------

    /// Changes the map as one undo step. Changes with the same key are one step
    /// together. Returns whether anything changed. If the change is refused,
    /// the edit has still run, on a copy that is thrown away.
    pub fn change<R>(
        &mut self,
        key: Option<&str>,
        edit: impl FnOnce(&mut Document) -> R,
    ) -> (R, bool) {
        let mut after = self.document().clone();
        let result = edit(&mut after);
        if after == *self.document() {
            return (result, false);
        }
        (result, self.replace(key, after))
    }

    fn replace(&mut self, key: Option<&str>, after: Document) -> bool {
        if self.is_locked() || !self.keep_draft() {
            return false;
        }
        let edit = |document: &mut Document| *document = after;
        let changed = match key {
            Some(key) => self.shared.change_merged(key, edit),
            None => self.shared.change(edit),
        };
        self.changed(changed.map(|((), update)| update))
    }

    fn is_locked(&mut self) -> bool {
        let locked = self.locked();
        self.problem = locked.map(str::to_owned);
        locked.is_some()
    }

    fn changed(&mut self, update: Result<Option<Vec<u8>>>) -> bool {
        match update {
            Ok(Some(update)) => {
                self.owes = true;
                if self.link == Link::Online {
                    self.unsent.push(update);
                }
                true
            }
            Ok(None) => false,
            Err(error) => {
                self.problem = Some(format!("This cannot be changed: {error:#}"));
                false
            }
        }
    }

    /// Takes back one's own last change, or what the assistant suggests.
    pub fn undo(&mut self) -> bool {
        if self.draft.take().is_some() {
            return true;
        }
        if self.is_locked() {
            return false;
        }
        let update = self.shared.undo();
        self.changed(update)
    }

    pub fn redo(&mut self) -> bool {
        if self.draft.is_some() || self.is_locked() {
            return false;
        }
        let update = self.shared.redo();
        self.changed(update)
    }

    /// Changes only what this person sees, until [`Live::keep_draft`].
    pub fn change_draft<R>(&mut self, edit: impl FnOnce(&mut Document) -> R) -> (R, bool) {
        let mut after = self.document().clone();
        let result = edit(&mut after);
        if after == *self.document() || self.is_locked() {
            return (result, false);
        }
        let changed = self.draft_or_new().and_then(|draft| {
            let changed = draft.change(|document| *document = after);
            Ok(changed?.1.is_some())
        });
        let changed = changed.unwrap_or_else(|error| {
            self.problem = Some(format!("This cannot be changed: {error:#}"));
            false
        });
        (result, changed)
    }

    fn draft_or_new(&mut self) -> Result<&mut Shared> {
        if self.draft.is_none() {
            let shelf = DraftShelf {
                below: self.shelf.clone(),
                own: Default::default(),
            };
            let draft = Shared::open(&self.shared.state(), Box::new(shelf))?;
            return Ok(self.draft.insert(draft));
        }
        Ok(self.draft.as_mut().expect("it was just checked"))
    }

    /// Makes the draft a change of this person, as one undo step. What others
    /// did meanwhile is in the draft too, so it is no part of the change.
    /// Returns whether that worked; otherwise the draft stays.
    pub fn keep_draft(&mut self) -> bool {
        let Some(draft) = &self.draft else {
            return true;
        };
        let after = draft.document().clone();
        if self.is_locked() {
            return false;
        }
        let update = self.shared.change(|document| *document = after);
        self.changed(update.map(|((), update)| update));
        if self.problem.is_none() {
            self.draft = None;
        }
        self.draft.is_none()
    }

    pub fn discard_draft(&mut self) {
        self.draft = None;
    }

    /// Tells the others what is selected, with names as in [`Presence`].
    pub fn select(&mut self, mut names: Vec<String>) {
        names.truncate(MAX_SELECTED);
        if self.selection != names {
            self.selection = names;
            self.is_selection_new = true;
        }
    }

    // ---- the server ----------------------------------------------------

    /// What a new connection has to say first.
    pub fn version(&self) -> Vec<u8> {
        self.shared.version()
    }

    /// What is to be sent. Changes since the last call are sent as one.
    pub fn say(&mut self) -> Vec<Say> {
        if self.link == Link::Online {
            if !self.unsent.is_empty() {
                let unsent = std::mem::take(&mut self.unsent);
                match merge(unsent) {
                    Ok(update) => self.send(update),
                    Err(_) => self.end(Over::Refused),
                }
            }
            if std::mem::take(&mut self.is_selection_new) {
                self.said.push(Say::Select(self.selection.clone()));
            }
            self.fetch();
        }
        std::mem::take(&mut self.said)
    }

    fn send(&mut self, update: Vec<u8>) {
        self.number += 1;
        self.waiting.insert(self.number);
        let contents = self.shelf.contents();
        let new = contents.new.difference(&self.uploading).copied();
        let files: Vec<_> = new
            .filter_map(|digest| Some((digest, contents.known.get(&digest)?.clone())))
            .collect();
        self.uploading
            .extend(files.iter().map(|(digest, _)| digest));
        self.said.push(Say::Change {
            number: self.number,
            update,
            files,
        });
    }

    fn fetch(&mut self) {
        let missing = self.shared.missing_files().iter();
        let missing = missing.filter(|digest| !self.unknown.contains(digest));
        let new: Vec<Digest> = missing
            .filter(|digest| !self.fetching.contains(digest))
            .take(FETCHES.saturating_sub(self.fetching.len()))
            .copied()
            .collect();
        self.said.extend(new.iter().copied().map(Say::Fetch));
        self.fetching.extend(new);
    }

    /// Returns whether the document is different now.
    pub fn hear(&mut self, heard: Heard) -> bool {
        match heard {
            Heard::Welcome(welcome) => self.welcome(welcome),
            Heard::Update(update) => return self.receive(&update),
            Heard::Confirmed(number) => {
                self.waiting.remove(&number);
                self.owes = !(self.waiting.is_empty() && self.unsent.is_empty());
            }
            Heard::Missing { number, version } => {
                self.waiting.remove(&number);
                self.send_since(&version);
            }
            Heard::Refused { .. } => self.end(Over::Refused),
            Heard::People { here, gone } => {
                let is_old = |person: &Presence| {
                    gone.contains(&person.connection)
                        || here.iter().any(|new| new.connection == person.connection)
                };
                self.people.retain(|person| !is_old(person));
                self.meet(here);
            }
            Heard::Alive => self.unknown.clear(),
            Heard::Uploaded(digest) => {
                self.shelf.uploaded(digest);
                self.uploading.remove(&digest);
            }
            Heard::File(digest, contents) => {
                self.fetching.remove(&digest);
                self.shelf.arrived(digest, contents);
                return self.refresh_files();
            }
            Heard::NoFile(digest) => {
                self.fetching.remove(&digest);
                self.unknown.insert(digest);
            }
            Heard::Closed(reason) => self.closed(reason.as_deref()),
        }
        false
    }

    fn welcome(&mut self, welcome: Welcome) {
        self.connection = welcome.connection;
        self.role = welcome.role;
        self.is_newer = welcome.format < FORMAT_VERSION;
        self.catching_up = Some(welcome.version);
        self.people.clear();
        self.meet(welcome.people);
    }

    fn meet(&mut self, people: Vec<Presence>) {
        let others = people.into_iter();
        let others = others.filter(|person| person.connection != self.connection);
        self.people.extend(others);
        self.people.sort_by(|a, b| {
            let key = |person: &Presence| (person.name.clone(), person.connection.clone());
            key(a).cmp(&key(b))
        });
    }

    fn receive(&mut self, update: &[u8]) -> bool {
        let before = self.document().clone();
        let mut received = self.shared.receive(update);
        if let (Ok(_), Some(draft)) = (&received, &mut self.draft) {
            received = draft.receive(update);
        }
        if received.is_err() {
            // The server has it, so this copy differs from all others.
            self.end(Over::Refused);
            return true;
        }
        self.caught_up();
        before != *self.document()
    }

    /// Now this copy has everything, and may add to it.
    fn caught_up(&mut self) {
        let Some(version) = self.catching_up.take() else {
            return;
        };
        self.link = Link::Online;
        self.failures = 0;
        self.is_selection_new = !self.selection.is_empty();
        if !self.owes {
            return;
        }
        if self.role < Role::Editor {
            return self.end(Over::Refused);
        }
        self.send_since(&version);
    }

    fn send_since(&mut self, version: &[u8]) {
        // It has these too.
        self.unsent.clear();
        match self.shared.changes_since(version) {
            Ok(update) => self.send(update),
            Err(_) => self.end(Over::Refused),
        }
    }

    fn refresh_files(&mut self) -> bool {
        let draft = self.draft.as_mut().map(Shared::refresh_files);
        // It was readable before, and only contents have been added.
        self.shared.refresh_files().is_ok() && draft.is_none_or(|draft| draft.is_ok())
    }

    fn end(&mut self, over: Over) {
        self.disconnect(Link::Over(over));
    }

    fn closed(&mut self, reason: Option<&str>) {
        if matches!(self.link, Link::Over(_)) {
            return;
        }
        self.failures = match reason {
            Some("access-changed") => 0,
            _ => self.failures + 1,
        };
        self.disconnect(match reason {
            Some("no-access" | "unknown") => Link::Over(Over::NoAccess),
            Some("stopped") => Link::Over(Over::Stopped),
            Some("deleted") => Link::Over(Over::Deleted),
            Some("signed-out" | "not-allowed") => Link::SignedOut,
            // Doing the same again would end in the same way.
            Some("invalid") => Link::Over(Over::Refused),
            _ => Link::Offline,
        });
    }

    fn disconnect(&mut self, link: Link) {
        self.link = link;
        self.catching_up = None;
        self.people.clear();
        self.unsent.clear();
        self.waiting.clear();
        self.uploading.clear();
        self.fetching.clear();
        self.unknown.clear();
        self.said.clear();
    }

    /// How long to wait before the next connection, if there should be one.
    /// Partly random, so that not all come back at once after an outage.
    pub fn pause(&self) -> Option<Duration> {
        (self.link == Link::Offline).then(|| pause(self.failures))
    }
}

/// The time to wait after this many attempts have failed in a row.
pub(crate) fn pause(failures: u32) -> Duration {
    let Some(doublings) = failures.checked_sub(1) else {
        return Duration::ZERO;
    };
    let seconds = (1_u64 << doublings.min(10)).min(LONGEST_PAUSE);
    let random = u64::from(getrandom::u32().unwrap_or_default());
    // Between a half and the whole.
    let half = seconds * 500;
    Duration::from_millis(half + half * random / u64::from(u32::MAX))
}

/// A document that is about to be shared.
pub struct Prepared {
    shared: Shared,
    shelf: Shelf,
}

impl Prepared {
    pub fn state(&self) -> Vec<u8> {
        self.shared.state()
    }

    pub fn files(&self) -> Vec<(Digest, cybermind_core::Blob)> {
        let contents = self.shelf.contents();
        let known = contents.known.iter();
        known
            .map(|(digest, blob)| (*digest, blob.clone()))
            .collect()
    }

    /// The server has the state and all files, and calls the map this.
    pub fn shared(self, map: String) -> Live {
        for (digest, _) in self.files() {
            self.shelf.uploaded(digest);
        }
        Live::with(map, self.shared, self.shelf, Role::Owner)
    }
}
