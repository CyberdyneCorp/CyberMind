//! Several apps and a server without a network: messages wait in queues, and
//! connections break at any point.

use std::collections::{HashMap, VecDeque};

use cybermind_core::ids::Random;
use cybermind_core::{Blob, Document, Picture, Sheet, TopicId, TopicTree};
use cybermind_live::{Heard, Kept, Link, Live, Over, Presence, Role, Say, Welcome};
use cybermind_sync::{Digest, Relayed, Shared};

fn document() -> Document {
    let tree = TopicTree::new("root").with([TopicTree::new("a"), TopicTree::new("b")]);
    Document::from_sheet(Sheet::from_tree("Map", tree))
}

/// Does what `PROTOCOL.md` says, for one map.
struct Server {
    shared: Shared,
    files: HashMap<Digest, Blob>,
    /// Whose client ids are whose.
    authors: HashMap<u64, usize>,
    roles: Vec<Role>,
}

struct Person {
    live: Live,
    /// On the way to the server, and from there.
    says: VecDeque<Say>,
    hears: VecDeque<Heard>,
    connected: bool,
}

struct World {
    server: Server,
    people: Vec<Person>,
}

impl World {
    fn new(roles: &[Role]) -> World {
        let prepared = Live::prepare(&document()).unwrap();
        let state = prepared.state();
        let shared = Shared::open(&state, Box::new(HashMap::new())).unwrap();
        let authors = Shared::authors_of(&state).unwrap().into_iter();
        let mut world = World {
            server: Server {
                shared,
                files: HashMap::new(),
                authors: authors.map(|author| (author, 0)).collect(),
                roles: roles.to_vec(),
            },
            people: Vec::new(),
        };
        let mut first = Some(prepared.shared("map".to_owned()));
        for index in 0..roles.len() {
            let live = first.take().unwrap_or_else(|| world.join(index));
            world.people.push(Person {
                live,
                says: VecDeque::new(),
                hears: VecDeque::new(),
                connected: false,
            });
            world.connect(index);
        }
        world.settle();
        world
    }

    fn welcome(&self, person: usize) -> Welcome {
        Welcome {
            connection: person.to_string(),
            role: self.server.roles[person],
            people: Vec::new(),
            version: self.server.shared.version(),
            format: cybermind_core::FORMAT_VERSION,
        }
    }

    fn join(&self, person: usize) -> Live {
        let state = self.server.shared.state();
        Live::open("map".to_owned(), self.welcome(person), &state).unwrap()
    }

    fn connect(&mut self, index: usize) {
        self.disconnect(index, None);
        let version = self.people[index].live.version();
        let update = self.server.shared.changes_since(&version).unwrap();
        let welcome = self.welcome(index);
        let person = &mut self.people[index];
        person.hears.push_back(Heard::Welcome(welcome));
        person.hears.push_back(Heard::Update(update));
        person.connected = true;
    }

    fn disconnect(&mut self, index: usize, reason: Option<&str>) {
        let person = &mut self.people[index];
        person.says.clear();
        person.hears.clear();
        if person.connected {
            person.live.hear(Heard::Closed(reason.map(str::to_owned)));
        }
        person.connected = false;
    }

    /// One message of a person reaches the server.
    fn deliver(&mut self, index: usize) {
        let Some(say) = self.people[index].says.pop_front() else {
            return;
        };
        match say {
            Say::Change {
                number,
                update,
                files,
            } => {
                for (digest, file) in files {
                    assert_eq!(Digest::of(&file), digest);
                    self.server.files.insert(digest, file);
                    self.answer(index, Heard::Uploaded(digest));
                }
                self.change(index, number, &update);
            }
            Say::Fetch(digest) => {
                let file = self.server.files.get(&digest).cloned();
                let news = file.map_or(Heard::NoFile(digest), |file| Heard::File(digest, file));
                self.answer(index, news);
            }
            Say::Select(_) => {}
        }
    }

    fn change(&mut self, index: usize, number: u32, update: &[u8]) {
        let refused = |reason: &str| Heard::Refused {
            number,
            reason: reason.to_owned(),
        };
        if self.server.roles[index] < Role::Editor {
            return self.answer(index, refused("not-allowed"));
        }
        for author in self.server.shared.authors(update).unwrap() {
            let owner = *self.server.authors.entry(author).or_insert(index);
            assert_eq!(owner, index, "a change by someone else");
        }
        match self.server.shared.relay(&[update]) {
            Ok(Relayed::Missing) => {
                let version = self.server.shared.version();
                self.answer(index, Heard::Missing { number, version });
            }
            Ok(Relayed::Merged(news)) => {
                self.answer(index, Heard::Confirmed(number));
                for other in (0..self.people.len()).filter(|other| *other != index) {
                    for update in news.iter().flatten() {
                        self.answer(other, Heard::Update(update.clone()));
                    }
                }
            }
            Err(error) => panic!("a change is refused: {error:#}"),
        }
    }

    fn answer(&mut self, index: usize, news: Heard) {
        if self.people[index].connected {
            self.people[index].hears.push_back(news);
        }
    }

    fn hear(&mut self, index: usize) {
        if let Some(heard) = self.people[index].hears.pop_front() {
            self.people[index].live.hear(heard);
        }
    }

    fn speak(&mut self, index: usize) {
        let person = &mut self.people[index];
        person.says.extend(person.live.say());
    }

    /// Everything that is on the way arrives.
    fn settle(&mut self) {
        loop {
            let mut is_quiet = true;
            for index in 0..self.people.len() {
                self.speak(index);
                let person = &self.people[index];
                is_quiet &= person.says.is_empty() && person.hears.is_empty();
                self.deliver(index);
                self.hear(index);
            }
            if is_quiet {
                return;
            }
        }
    }

    fn add(&mut self, index: usize, title: &str) -> TopicId {
        self.people[index].add(title)
    }

    fn assert_equal(&self) {
        let expected = self.server.shared.document();
        for (index, person) in self.people.iter().enumerate() {
            let titles = |document: &Document| {
                let sheet = &document.sheets[0];
                cybermind_core::export::plain_text(sheet, sheet.root)
            };
            let own = person.live.settled_document();
            assert_eq!(titles(own), titles(expected), "person {index}");
            assert!(own.sheets == strip(expected, own).sheets, "person {index}");
            assert!(!person.live.owes(), "person {index}");
        }
    }
}

/// The server knows only digests of pictures, apps know the pictures.
fn strip(server: &Document, own: &Document) -> Document {
    let mut server = server.clone();
    for (sheet, own) in server.sheets.iter_mut().zip(&own.sheets) {
        let ids: Vec<TopicId> = sheet.topics.keys().copied().collect();
        for id in ids {
            let image = own.get(id).and_then(|topic| topic.content.image.clone());
            sheet.edit(id, |content| {
                if let (Some(mine), Some(theirs)) = (&image, &mut content.image) {
                    assert_eq!(Digest::of(&mine.data).0[..], theirs.data[..]);
                    theirs.data = mine.data.clone();
                }
            });
        }
    }
    server
}

impl Person {
    fn add(&mut self, title: &str) -> TopicId {
        let (id, changed) = self.live.change(None, |document| {
            let sheet = &mut document.sheets[0];
            sheet.append(sheet.root, TopicTree::new(title))
        });
        assert!(changed);
        id
    }

    fn has(&self, title: &str) -> bool {
        has(self.live.document(), title)
    }
}

fn has(document: &Document, title: &str) -> bool {
    let mut topics = document.sheets[0].topics.values();
    topics.any(|topic| topic.content.title == title)
}

const TWO: [Role; 2] = [Role::Owner, Role::Editor];

#[test]
fn what_one_person_adds_reaches_the_other() {
    let mut world = World::new(&TWO);
    let id = world.add(0, "new");
    assert!(world.people[0].live.owes());
    world.settle();
    let other = world.people[1].live.document();
    // The editor keeps ids of what it has just added.
    assert_eq!(other.sheets[0].content(id).title, "new");
    world.assert_equal();
}

#[test]
fn what_is_typed_in_a_moment_is_one_message() {
    let mut world = World::new(&TWO);
    let id = world.add(0, "");
    for text in ["h", "he", "hey"] {
        let edit = |d: &mut Document| d.sheets[0].edit(id, |c| c.title = text.to_owned());
        world.people[0].live.change(Some("title"), edit);
    }
    world.speak(0);
    assert_eq!(world.people[0].says.len(), 1);
    world.settle();
    assert!(world.people[1].has("hey"));
}

#[test]
fn changes_without_a_connection_arrive_later() {
    let mut world = World::new(&TWO);
    world.disconnect(0, None);
    assert_eq!(world.people[0].live.link(), Link::Offline);
    world.add(0, "offline");
    world.add(1, "meanwhile");
    world.settle();
    assert!(!world.people[1].has("offline"));
    world.connect(0);
    world.settle();
    world.assert_equal();
    assert!(world.people[1].has("offline") && world.people[0].has("meanwhile"));
}

#[test]
fn a_confirmation_that_was_lost_does_no_harm() {
    let mut world = World::new(&TWO);
    world.add(0, "once");
    world.speak(0);
    world.deliver(0);
    // The server has it, but the app does not know.
    world.disconnect(0, None);
    assert!(world.people[0].live.owes());
    world.connect(0);
    world.settle();
    world.assert_equal();
    let titles = world.server.shared.document().sheets[0].topics.values();
    let count = titles.filter(|t| t.content.title == "once").count();
    assert_eq!(count, 1);
}

fn restart(person: &mut Person) {
    let kept = serde_json::to_string(&person.live.keep()).unwrap();
    let document = person.live.document().to_json().unwrap();
    let kept: Kept = serde_json::from_str(&kept).unwrap();
    let document = Document::from_json(&document).unwrap();
    person.live = Live::restore(&kept, &document).unwrap();
    person.connected = false;
    person.says.clear();
    person.hears.clear();
}

#[test]
fn changes_and_pictures_survive_a_restart_without_a_connection() {
    let mut world = World::new(&TWO);
    world.disconnect(0, None);
    let id = world.add(0, "picture");
    let picture: Blob = vec![7; 1000].into();
    let data = picture.clone();
    world.people[0].live.change(None, |document| {
        document.sheets[0].edit(id, |content| {
            content.image = Some(Picture {
                data,
                width: 40.,
                height: 40.,
                source: String::new(),
            });
        });
    });
    restart(&mut world.people[0]);
    assert!(world.people[0].live.owes());
    world.connect(0);
    world.settle();
    world.assert_equal();
    let topic = world.people[1].live.document().sheets[0].content(id);
    assert!(topic.image.as_ref().unwrap().data == picture);
    assert_eq!(world.people[1].live.missing_files(), 0);
}

#[test]
fn undo_leaves_what_others_did() {
    let mut world = World::new(&TWO);
    world.add(0, "mine");
    world.settle();
    world.add(1, "theirs");
    world.settle();
    assert!(world.people[0].live.undo());
    world.settle();
    world.assert_equal();
    assert!(!world.people[1].has("mine") && world.people[1].has("theirs"));
    assert!(world.people[0].live.redo());
    world.settle();
    assert!(world.people[1].has("mine"));
}

#[test]
fn others_see_what_the_assistant_did_only_when_it_is_kept() {
    let mut world = World::new(&TWO);
    let suggest = |live: &mut Live, title: &'static str| {
        let (_, changed) = live.change_draft(|document| {
            let sheet = &mut document.sheets[0];
            sheet.append(sheet.root, TopicTree::new(title));
        });
        assert!(changed);
    };
    suggest(&mut world.people[0].live, "bad idea");
    world.add(1, "meanwhile");
    world.settle();
    assert!(world.people[0].has("bad idea") && world.people[0].has("meanwhile"));
    world.people[0].live.discard_draft();
    world.settle();
    world.assert_equal();
    // Not even in what is hidden.
    let state = world.server.shared.state();
    assert!(!state.windows(8).any(|bytes| bytes == b"bad idea"));

    suggest(&mut world.people[0].live, "good");
    suggest(&mut world.people[0].live, "better");
    world.add(1, "again");
    world.settle();
    assert!(!world.people[1].has("good"));
    assert!(world.people[0].live.keep_draft());
    world.settle();
    world.assert_equal();
    assert!(world.people[1].has("good") && world.people[1].has("better"));
    // One step, without what the other did meanwhile.
    assert!(world.people[0].live.undo());
    world.settle();
    let other = &world.people[1];
    assert!(!other.has("good") && !other.has("better") && other.has("again"));
}

#[test]
fn pictures_of_a_discarded_draft_are_not_uploaded() {
    let mut world = World::new(&TWO);
    let picture = |document: &mut Document| {
        let root = document.sheets[0].root;
        document.sheets[0].edit(root, |content| {
            content.image = Some(Picture {
                data: vec![1; 100].into(),
                width: 40.,
                height: 40.,
                source: String::new(),
            });
        });
    };
    world.people[0].live.change_draft(picture);
    world.people[0].live.discard_draft();
    world.add(0, "other");
    world.settle();
    assert!(world.server.files.is_empty());
    world.people[0].live.change_draft(picture);
    world.people[0].live.keep_draft();
    world.settle();
    assert_eq!(world.server.files.len(), 1);
    world.assert_equal();
}

#[test]
fn viewers_change_nothing() {
    let mut world = World::new(&[Role::Owner, Role::Viewer]);
    let live = &mut world.people[1].live;
    let (_, changed) = live.change(None, |d| d.sheets[0].title = "mine".to_owned());
    assert!(!changed && !live.undo() && !live.owes());
    assert!(live.take_problem().is_some());
    let (_, changed) = live.change_draft(|d| d.sheets[0].title = "mine".to_owned());
    assert!(!changed && !live.has_draft());
    world.add(0, "new");
    world.settle();
    assert!(world.people[1].has("new"));
    world.assert_equal();
}

#[test]
fn whoever_lost_the_right_to_edit_keeps_a_copy() {
    let mut world = World::new(&TWO);
    world.disconnect(1, None);
    world.add(1, "too late");
    world.server.roles[1] = Role::Viewer;
    world.connect(1);
    world.settle();
    let live = &world.people[1].live;
    assert_eq!(live.link(), Link::Over(Over::Refused));
    assert!(live.pause().is_none() && live.locked().is_some());
    assert!(world.people[1].has("too late"));
    assert!(!world.people[0].has("too late"));
}

#[test]
fn reasons_for_the_end_lead_to_the_right_step() {
    for (reason, link) in [
        (None, Link::Offline),
        (Some("reconnect"), Link::Offline),
        (Some("something new"), Link::Offline),
        (Some("access-changed"), Link::Offline),
        (Some("signed-out"), Link::SignedOut),
        (Some("no-access"), Link::Over(Over::NoAccess)),
        (Some("stopped"), Link::Over(Over::Stopped)),
        (Some("deleted"), Link::Over(Over::Deleted)),
        (Some("invalid"), Link::Over(Over::Refused)),
    ] {
        let mut world = World::new(&TWO);
        world.disconnect(0, reason);
        let live = &world.people[0].live;
        assert_eq!(live.link(), link, "{reason:?}");
        assert_eq!(live.pause().is_some(), link == Link::Offline, "{reason:?}");
        let at_once = live.pause().is_some_and(|pause| pause.is_zero());
        assert_eq!(at_once, reason == Some("access-changed"), "{reason:?}");
    }
}

#[test]
fn pauses_grow_and_have_an_end() {
    let mut world = World::new(&TWO);
    let live = &mut world.people[0].live;
    let mut longest = 0;
    for _ in 0..50 {
        live.hear(Heard::Closed(None));
        let pause = live.pause().unwrap().as_millis();
        assert!((500..=60_000).contains(&pause));
        longest = longest.max(pause);
    }
    assert!(longest >= 30_000);
}

#[test]
fn people_come_and_go() {
    let mut world = World::new(&TWO);
    let person = |connection: &str, selection: &[&str]| Presence {
        connection: connection.to_owned(),
        user: "ann".to_owned(),
        name: "Ann".to_owned(),
        selection: selection.iter().map(|name| (*name).to_owned()).collect(),
    };
    let live = &mut world.people[0].live;
    let here = vec![person("0", &[]), person("x", &[])];
    let gone = Vec::new();
    live.hear(Heard::People { here, gone });
    assert_eq!(live.people(), [person("x", &[])], "without oneself");
    let here = vec![person("x", &["topic/1/2"])];
    let gone = Vec::new();
    live.hear(Heard::People { here, gone });
    assert_eq!(live.people(), [person("x", &["topic/1/2"])]);
    let gone = vec!["x".to_owned()];
    let here = Vec::new();
    live.hear(Heard::People { here, gone });
    assert!(live.people().is_empty());
}

#[test]
fn a_selection_is_told_once_and_again_after_a_break() {
    let mut world = World::new(&TWO);
    let names = vec!["topic/1/2".to_owned()];
    world.people[0].live.select(names.clone());
    assert_eq!(world.people[0].live.say(), [Say::Select(names.clone())]);
    world.people[0].live.select(names.clone());
    assert!(world.people[0].live.say().is_empty());
    world.disconnect(0, None);
    world.connect(0);
    world.hear(0);
    world.hear(0);
    assert_eq!(world.people[0].live.say(), [Say::Select(names)]);
}

/// Any order of edits, messages, breaks, restarts and suggestions.
#[test]
fn everyone_ends_up_with_the_same_map() {
    for seed in 0..150 {
        let mut random = Random::new(seed);
        let mut below = |limit: usize| (random.number() % limit as u64) as usize;
        let mut world = World::new(&[Role::Owner, Role::Editor, Role::Editor]);
        for step in 0..120 {
            let index = below(3);
            match below(14) {
                0..=2 => drop(world.add(index, &format!("{seed}/{step}"))),
                3 => {
                    world.people[index].live.change(None, |document| {
                        let sheet = &mut document.sheets[0];
                        let ids: Vec<TopicId> = sheet.topics.keys().copied().collect();
                        let id = ids[below(ids.len())];
                        if id != sheet.root {
                            sheet.remove_all(&[id]);
                        }
                    });
                }
                4 => {
                    let value = below(4);
                    world.people[index].live.change(None, |document| {
                        let root = document.sheets[0].root;
                        document.sheets[0].edit(root, |content| {
                            content.image = Some(Picture {
                                data: vec![value as u8; 50].into(),
                                width: 40.,
                                height: 40.,
                                source: String::new(),
                            });
                        });
                    });
                }
                5 => drop(world.people[index].live.undo()),
                6 => drop(world.people[index].live.redo()),
                7 => {
                    world.people[index].live.change_draft(|document| {
                        let sheet = &mut document.sheets[0];
                        sheet.append(sheet.root, TopicTree::new(format!("draft {step}")));
                    });
                }
                8 if below(2) == 0 => world.people[index].live.discard_draft(),
                8 => drop(world.people[index].live.keep_draft()),
                9 => world.disconnect(index, None),
                10 => world.connect(index),
                11 if below(3) == 0 => restart(&mut world.people[index]),
                11 => world.speak(index),
                12 => world.deliver(index),
                _ => world.hear(index),
            }
        }
        for index in 0..3 {
            world.people[index].live.discard_draft();
            world.connect(index);
        }
        world.settle();
        world.assert_equal();
    }
}
