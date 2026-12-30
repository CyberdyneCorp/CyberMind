//! Two editors in one map, with a stand-in for the server between them.

use std::collections::HashMap;

use cybermind_core::diagram::{Kind, Row};
use cybermind_core::{Blob, Callout, Document, Picture, Primitive, Sheet, TopicId, TopicTree};
use cybermind_live::{Heard, Live, Presence, Role, Say, Welcome};
use cybermind_sync::{Digest, Relayed, Shared};
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui::{Entity, Focusable, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::dialogs::Dialog;
use super::files::Session;
use super::tests::{find, screen, settle};
use super::{Editor, Selection};
use crate::commands::Command;

struct Window {
    editor: Entity<Editor>,
    cx: VisualTestContext,
    says: UnboundedReceiver<Say>,
    role: Role,
    selection: Vec<String>,
}

/// Does what the server does, as far as editors notice.
struct Hub {
    server: Shared,
    files: HashMap<Digest, Blob>,
    windows: Vec<Window>,
}

fn map() -> Sheet {
    let tree = TopicTree::new("Root").with([
        TopicTree::new("A").with([TopicTree::new("A1"), TopicTree::new("A2")]),
        TopicTree::new("B"),
    ]);
    Sheet::from_tree("Test", tree)
}

fn window(document: Document, cx: &mut TestAppContext) -> (Entity<Editor>, VisualTestContext) {
    let handle =
        cx.add_window(|window, cx| Editor::with_document(document, Session::default(), window, cx));
    let editor = handle.root(cx).unwrap();
    let mut cx = VisualTestContext::from_window(handle.into(), cx);
    settle(&editor, &mut cx);
    (editor, cx)
}

impl Hub {
    fn new(sheet: Sheet, roles: &[Role], cx: &mut TestAppContext) -> Hub {
        cx.update(|cx| {
            crate::commands::bind_keys(cx);
            crate::text_input::bind_keys(cx);
        });
        let document = Document::from_sheet(sheet);
        let prepared = Live::prepare(&document).unwrap();
        let server = Shared::open(&prepared.state(), Box::new(HashMap::new())).unwrap();
        let mut hub = Hub {
            server,
            files: prepared.files().into_iter().collect(),
            windows: Vec::new(),
        };
        let mut first = Some(prepared.shared("map".to_owned()));
        for role in roles {
            let (editor, mut cx) = window(document.clone(), cx);
            let (sender, says) = unbounded();
            let state = hub.server.state();
            let welcome = hub.welcome(*role);
            editor.update(&mut cx, |editor, cx| {
                if let Some(live) = first.take() {
                    editor.shared(live, cx);
                } else {
                    editor.join_map("map".to_owned(), cx);
                    editor.heard(Heard::Welcome(welcome), cx);
                    editor.heard(Heard::Update(state), cx);
                }
                editor.sharing.says = Some(sender);
            });
            hub.windows.push(Window {
                editor,
                cx,
                says,
                role: *role,
                selection: Vec::new(),
            });
            let last = hub.windows.len() - 1;
            hub.connect(last);
        }
        hub.settle();
        hub
    }

    fn welcome(&self, role: Role) -> Welcome {
        let people = self.windows.iter().enumerate();
        Welcome {
            connection: self.windows.len().to_string(),
            role,
            people: people.map(|(index, _)| self.person(index)).collect(),
            version: self.server.version(),
            format: cybermind_core::FORMAT_VERSION,
        }
    }

    fn person(&self, index: usize) -> Presence {
        Presence {
            connection: index.to_string(),
            user: format!("user {index}"),
            name: format!("Person {index}"),
            selection: self.windows[index].selection.clone(),
        }
    }

    fn connect(&mut self, index: usize) {
        let mut welcome = self.welcome(self.windows[index].role);
        welcome.connection = index.to_string();
        let server = &self.server;
        let window = &mut self.windows[index];
        window.editor.update(&mut window.cx, |editor, cx| {
            let version = editor.history.shared().unwrap().version();
            let update = server.changes_since(&version).unwrap();
            editor.heard(Heard::Welcome(welcome), cx);
            editor.heard(Heard::Update(update), cx);
        });
    }

    fn tell(&mut self, index: usize, news: Heard) {
        let window = &mut self.windows[index];
        let hear = |editor: &mut Editor, cx: &mut gpui::Context<Editor>| editor.heard(news, cx);
        window.editor.update(&mut window.cx, hear);
    }

    fn tell_others(&mut self, index: usize, news: &Heard) {
        for other in (0..self.windows.len()).filter(|other| *other != index) {
            self.tell(other, news.clone());
        }
    }

    fn take(&mut self, index: usize, say: Say) {
        match say {
            Say::Change {
                number,
                update,
                files,
            } => {
                for (digest, file) in files {
                    self.files.insert(digest, file);
                    self.tell(index, Heard::Uploaded(digest));
                }
                let Ok(Relayed::Merged(news)) = self.server.relay(&[&update]) else {
                    panic!("the server does not take a change");
                };
                self.tell(index, Heard::Confirmed(number));
                for update in news.into_iter().flatten() {
                    self.tell_others(index, &Heard::Update(update));
                }
            }
            Say::Select(parts) => {
                self.windows[index].selection = parts;
                let here = vec![self.person(index)];
                let gone = Vec::new();
                self.tell_others(index, &Heard::People { here, gone });
            }
            Say::Fetch(digest) => {
                let file = self.files[&digest].clone();
                self.tell(index, Heard::File(digest, file));
            }
        }
    }

    /// Everything that was said has arrived everywhere.
    fn settle(&mut self) {
        loop {
            let mut said = Vec::new();
            for (index, window) in self.windows.iter_mut().enumerate() {
                let moment = std::time::Duration::from_millis(200);
                window.cx.executor().advance_clock(moment);
                window.cx.run_until_parked();
                while let Ok(say) = window.says.try_recv() {
                    said.push((index, say));
                }
            }
            if said.is_empty() {
                break;
            }
            for (index, say) in said {
                self.take(index, say);
            }
        }
        for window in &mut self.windows {
            settle(&window.editor, &mut window.cx);
        }
    }

    fn at(&mut self, index: usize) -> (Entity<Editor>, &mut VisualTestContext) {
        let window = &mut self.windows[index];
        (window.editor.clone(), &mut window.cx)
    }

    fn click(&mut self, index: usize, title: &str) {
        let (editor, cx) = self.at(index);
        let at = screen(&editor, title, cx);
        cx.simulate_click(at, Modifiers::none());
    }

    fn keys(&mut self, index: usize, keys: &str) {
        self.at(index).1.simulate_keystrokes(keys);
    }

    fn type_text(&mut self, index: usize, text: &str) {
        self.at(index).1.simulate_input(text);
    }

    fn run(&mut self, index: usize, command: Command) {
        let (editor, cx) = self.at(index);
        editor.update_in(cx, |editor, window, cx| editor.run(command, window, cx));
    }

    fn edit<R>(&mut self, index: usize, change: impl FnOnce(&mut Sheet) -> R) -> R {
        let (editor, cx) = self.at(index);
        editor.update(cx, |editor, cx| editor.edit(cx, change))
    }

    fn read<R>(&mut self, index: usize, read: impl FnOnce(&Editor) -> R) -> R {
        let (editor, cx) = self.at(index);
        editor.read_with(cx, |editor, _| read(editor))
    }

    fn find(&mut self, index: usize, title: &str) -> TopicId {
        let (editor, cx) = self.at(index);
        find(&editor, title, cx)
    }

    fn outline(&mut self, index: usize) -> String {
        self.read(index, |editor| {
            let sheet = editor.current();
            cybermind_core::export::plain_text(sheet, sheet.root)
        })
    }

    fn assert_equal(&mut self) {
        let first = self.read(0, |editor| editor.history.document().clone());
        for index in 1..self.windows.len() {
            assert!(self.read(index, |editor| *editor.history.document() == first));
        }
    }
}

const TWO: [Role; 2] = [Role::Owner, Role::Editor];

#[gpui::test]
fn two_people_type_at_the_same_time(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    for (index, topic) in [(0, "A"), (1, "B")] {
        hub.click(index, topic);
        hub.keys(index, "tab");
    }
    for (ann, ben) in ["on", "e!"].into_iter().zip(["tw", "o!"]) {
        hub.type_text(0, ann);
        hub.type_text(1, ben);
        hub.settle();
    }
    hub.keys(0, "enter");
    hub.keys(1, "enter");
    hub.settle();
    hub.assert_equal();
    let expected = "Root\n\tA\n\t\tA1\n\t\tA2\n\t\tone!\n\tB\n\t\ttwo!\n";
    assert_eq!(hub.outline(0), expected);
    assert_eq!(
        hub.read(0, |editor| editor.connection_text()),
        Some("Saved")
    );
    assert!(!hub.read(0, |editor| editor.unsaved));
}

#[gpui::test]
fn two_people_type_in_the_same_note(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    let b = hub.find(0, "B");
    hub.edit(0, |sheet| {
        sheet.edit(b, |content| content.note = "middle".to_owned())
    });
    hub.settle();
    for (index, place) in [(0, "home"), (1, "end")] {
        hub.click(index, "B");
        hub.run(index, Command::EditNote);
        hub.keys(index, place);
    }
    for _ in 0..3 {
        hub.type_text(0, "x");
        hub.type_text(1, "y");
        hub.settle();
    }
    hub.assert_equal();
    let note = hub.read(0, |editor| editor.current().content(b).note.clone());
    assert_eq!(note, "xxxmiddleyyy");
}

/// One of the two titles wins, and both see which.
#[gpui::test]
fn two_people_type_in_the_same_title(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    let b = hub.find(0, "B");
    for index in 0..2 {
        hub.click(index, "B");
        hub.keys(index, "f2 end");
    }
    hub.type_text(0, "x");
    hub.type_text(1, "y");
    hub.settle();
    hub.assert_equal();
    for index in 0..2 {
        let (title, input) = hub.read(index, |editor| {
            let edit = editor.title_edit.as_ref().unwrap();
            (
                editor.current().content(b).title.clone(),
                edit.input.clone(),
            )
        });
        assert!(["Bx", "By"].contains(&title.as_str()));
        let cx = hub.at(index).1;
        assert_eq!(
            input.read_with(cx, |input, _| input.text().to_owned()),
            title
        );
    }
}

#[gpui::test]
fn undo_takes_back_only_what_one_did(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.click(0, "A1");
    hub.keys(0, "delete");
    hub.settle();
    hub.click(1, "A2");
    hub.keys(1, "delete");
    hub.settle();
    hub.run(0, Command::Undo);
    hub.settle();
    hub.assert_equal();
    assert_eq!(hub.outline(1), "Root\n\tA\n\t\tA1\n\tB\n");
    hub.run(0, Command::Redo);
    hub.settle();
    assert_eq!(hub.outline(1), "Root\n\tA\n\tB\n");
}

#[gpui::test]
fn a_selection_stays_on_the_same_thing(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    let [a1, a2, b] = ["A1", "A2", "B"].map(|title| hub.find(0, title));
    hub.edit(0, |sheet| {
        sheet.relate(a1, b);
        sheet.relate(a2, b);
        for title in ["one", "two"] {
            sheet.edit(b, |content| {
                content.callouts.push(Callout {
                    title: title.to_owned(),
                    original: None,
                });
            });
        }
    });
    hub.settle();
    let line = |editor: &Editor| match editor.selection {
        Selection::Relationship(index) => Some(editor.current().relationships[index].from),
        _ => None,
    };
    let last = hub.read(1, |editor| {
        let mut lines = editor.current().relationships.iter();
        lines.position(|line| line.from == a2).unwrap()
    });
    let (editor, cx) = hub.at(1);
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Relationship(last), cx)
    });
    hub.edit(0, |sheet| {
        sheet.relationships.retain(|line| line.from != a1)
    });
    hub.settle();
    assert_eq!(hub.read(1, line), Some(a2));

    let (editor, cx) = hub.at(1);
    editor.update(cx, |editor, cx| editor.select(Selection::Callout(b, 1), cx));
    hub.edit(0, |sheet| {
        sheet.edit(b, |content| drop(content.callouts.remove(0)))
    });
    hub.settle();
    assert!(hub.read(1, |editor| editor.selection == Selection::Callout(b, 0)));
    // What is gone cannot stay selected.
    hub.edit(0, |sheet| sheet.edit(b, |content| content.callouts.clear()));
    hub.settle();
    assert!(hub.read(1, |editor| editor.selection == Selection::None));
}

#[gpui::test]
fn the_open_sheet_stays_open(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.run(0, Command::AddDiagram(Kind::Class));
    hub.settle();
    let title = |editor: &Editor| editor.current().title.clone();
    assert_eq!(hub.read(1, title), "Test");
    hub.run(1, Command::NextSheet);
    let class = hub.read(1, title);
    // Another one comes before it.
    hub.run(0, Command::PreviousSheet);
    hub.run(0, Command::AddSheet);
    hub.settle();
    assert_eq!(hub.read(1, title), class);
    hub.assert_equal();
    // Someone deletes it.
    hub.run(0, Command::NextSheet);
    assert_eq!(hub.read(0, title), class);
    hub.run(0, Command::DeleteSheet);
    hub.settle();
    assert_ne!(hub.read(1, title), class);
    assert!(hub.read(1, |editor| editor.message.is_some()));
}

#[gpui::test]
fn rows_of_classes_keep_their_selection(cx: &mut TestAppContext) {
    let mut sheet = Sheet::new_diagram("Classes", Kind::Class);
    let mut tree = TopicTree::new("User");
    tree.content.rows = ["+a", "+b"].map(|row| Row::parse(Kind::Class, row)).into();
    let id = sheet.append(sheet.root, tree);
    let mut hub = Hub::new(sheet, &TWO, cx);
    let (editor, cx) = hub.at(1);
    editor.update(cx, |editor, cx| editor.select(Selection::Row(id, 1), cx));
    hub.edit(0, |sheet| {
        let row = Row::parse(Kind::Class, "+first");
        sheet.edit(id, |content| content.rows.insert(0, row));
    });
    hub.settle();
    assert!(hub.read(1, |editor| editor.selection == Selection::Row(id, 2)));
    hub.assert_equal();
}

#[gpui::test]
fn viewers_look_but_do_not_touch(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &[Role::Owner, Role::Viewer], cx);
    let before = hub.outline(0);
    hub.click(1, "B");
    for keys in ["tab", "enter", "f2", "delete", "alt-c", "alt-b", "alt-up"] {
        hub.keys(1, keys);
        hub.type_text(1, "x");
        assert!(hub.read(1, |editor| editor.title_edit.is_none()), "{keys}");
    }
    for entry in crate::commands::COMMANDS {
        if entry.command.changes_map() {
            hub.run(1, entry.command);
        }
    }
    // Neither with the mouse nor in the panel on the right.
    let (editor, cx) = hub.at(1);
    let (from, to) = (screen(&editor, "A1", cx), screen(&editor, "B", cx));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    editor.update_in(cx, |editor, window, cx| {
        editor.edit_note(window, cx);
        assert!(editor.fields.note.focus_handle(cx).is_focused(window));
    });
    hub.type_text(1, "note");
    let note = hub.read(1, |editor| editor.fields.note.clone());
    let cx = hub.at(1).1;
    assert_eq!(note.read_with(cx, |note, _| note.text().to_owned()), "");
    hub.settle();
    assert_eq!(hub.outline(1), before);
    hub.assert_equal();
    let text = hub.read(1, |editor| editor.connection_text());
    assert_eq!(text, Some("View only"));
}

#[gpui::test]
fn others_see_selections_with_names(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.click(1, "A2");
    hub.settle();
    let (names, labels) = hub.read(0, |editor| {
        let mut items = Vec::new();
        editor.overlay_people(1., &mut items);
        let (mut names, mut labels) = (Vec::new(), Vec::new());
        for item in items {
            match item {
                Primitive::Text(run) => names.push(run.text),
                Primitive::Rect { rect, fill, .. } if fill.is_some() => labels.push(rect),
                _ => {}
            }
        }
        // They hide no title.
        let mut topics = editor.shown.values();
        assert!(!topics.any(|topic| labels.iter().any(|label| label.intersects(topic))));
        (names, labels.len())
    });
    assert_eq!(labels, 1);
    assert_eq!(names, ["Person 1"]);
}

#[gpui::test]
fn suggestions_of_the_assistant_are_private_until_kept(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    let parent = hub.find(0, "B").0;
    let suggest = |hub: &mut Hub, title: &str| {
        let args = serde_json::json!({ "parent": parent, "outline": title });
        let (editor, cx) = hub.at(0);
        editor.update(cx, |editor, cx| {
            editor.remote_call(0, "add_topics", args, cx).unwrap();
        });
        hub.settle();
    };
    suggest(&mut hub, "idea");
    assert!(hub.outline(0).contains("idea") && !hub.outline(1).contains("idea"));
    // The other goes on, and the marks stay right.
    hub.click(1, "A1");
    hub.keys(1, "delete");
    hub.settle();
    let idea = hub.find(0, "idea");
    assert_eq!(hub.read(0, |editor| editor.marked().to_vec()), [idea]);
    let (editor, cx) = hub.at(0);
    editor.update(cx, |editor, cx| editor.discard_changes(cx));
    hub.settle();
    hub.assert_equal();
    assert!(!hub.outline(0).contains("idea") && !hub.outline(0).contains("A1"));

    suggest(&mut hub, "better");
    let (editor, cx) = hub.at(0);
    editor.update(cx, |editor, cx| editor.keep_changes(cx));
    hub.settle();
    hub.assert_equal();
    assert!(hub.outline(1).contains("better"));
    assert!(hub.read(0, |editor| editor.pending.is_none()));
    hub.run(0, Command::Undo);
    hub.settle();
    assert!(!hub.outline(1).contains("better") && !hub.outline(1).contains("A1"));
}

#[gpui::test]
fn pictures_reach_the_others(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    let b = hub.find(0, "B");
    let data: Blob = vec![3; 200].into();
    let picture = Picture {
        data: data.clone(),
        width: 50.,
        height: 40.,
        source: String::new(),
    };
    hub.edit(0, |sheet| {
        sheet.edit(b, |content| content.image = Some(picture))
    });
    hub.settle();
    let arrived = hub.read(1, |editor| editor.current().content(b).image.clone());
    assert!(arrived.unwrap().data == data);
    hub.assert_equal();
}

#[gpui::test]
fn closing_a_shared_map_brings_the_own_one_back(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.edit(0, |sheet| sheet.title = "Changed".to_owned());
    hub.settle();
    hub.run(1, Command::CloseShared);
    assert!(hub.read(1, |editor| editor.history.shared().is_none()));
    let title = |editor: &Editor| editor.current().title.clone();
    assert_eq!(hub.read(1, title), "Test");
    hub.run(1, Command::Undo);
    assert_eq!(hub.read(1, title), "Test", "everything was saved");
}

#[gpui::test]
fn unsaved_changes_come_back_with_undo_after_closing(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.tell(1, Heard::Closed(None));
    hub.edit(1, |sheet| sheet.title = "Offline".to_owned());
    let text = hub.read(1, |editor| editor.connection_text());
    assert_eq!(text, Some("Offline, changes are kept here"));
    hub.run(1, Command::CloseShared);
    let title = |editor: &Editor| editor.current().title.clone();
    assert_eq!(hub.read(1, title), "Test");
    hub.run(1, Command::Undo);
    assert_eq!(hub.read(1, title), "Offline");
    assert!(hub.read(1, |editor| editor.history.shared().is_none()));
}

#[gpui::test]
fn whoever_loses_access_can_keep_a_copy(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.edit(0, |sheet| sheet.title = "Shared".to_owned());
    hub.settle();
    hub.tell(1, Heard::Closed(Some("no-access".to_owned())));
    assert!(hub.read(1, |editor| matches!(editor.dialog, Some(Dialog::Share))));
    hub.click(1, "B");
    let before = hub.outline(1);
    hub.keys(1, "delete");
    assert_eq!(hub.outline(1), before);
    let (editor, cx) = hub.at(1);
    editor.update(cx, |editor, cx| editor.keep_copy(cx));
    let title = |editor: &Editor| editor.current().title.clone();
    assert_eq!(hub.read(1, title), "Shared");
    assert!(hub.read(1, |editor| editor.unsaved
        && editor.history.shared().is_none()));
    hub.run(1, Command::Undo);
    assert_eq!(hub.read(1, title), "Test");
}

#[gpui::test]
fn offline_work_survives_a_restart(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    hub.tell(1, Heard::Closed(None));
    hub.edit(1, |sheet| sheet.title = "Offline".to_owned());
    let session = hub.read(1, |editor| editor.session_text().unwrap());
    let session: Session = serde_json::from_str(&session).unwrap();
    let handle = cx.add_window(|window, cx| Editor::new(Some(session), window, cx));
    let editor = handle.root(cx).unwrap();
    let cx = VisualTestContext::from_window(handle.into(), cx);
    let (sender, says) = unbounded();
    let window = &mut hub.windows[1];
    (window.editor, window.cx, window.says) = (editor.clone(), cx, says);
    editor.update(&mut window.cx, |editor, _| {
        editor.sharing.says = Some(sender)
    });
    assert!(hub.read(1, |editor| editor.history.shared().unwrap().owes()));
    hub.connect(1);
    hub.settle();
    hub.assert_equal();
    let title = |editor: &Editor| editor.current().title.clone();
    assert_eq!(hub.read(0, title), "Offline");
    hub.run(1, Command::CloseShared);
    assert_eq!(hub.read(1, title), "Test");
}

/// Whoever has just shared a map wants to invite someone next.
#[gpui::test]
fn the_dialog_asks_who_has_access_once_a_map_is_shared(cx: &mut TestAppContext) {
    let mut hub = Hub::new(map(), &TWO, cx);
    for index in 0..2 {
        hub.tell(index, Heard::Closed(None));
        let window = &mut hub.windows[index];
        window.editor.update(&mut window.cx, |editor, _| {
            let account = cybermind_live::Account {
                server: "http://127.0.0.1:1".to_owned(),
                app: "http://127.0.0.1:1/".to_owned(),
                token: "token".to_owned(),
                organization: None,
            };
            editor.sharing.api = Some(cybermind_live::Api::new(account).unwrap());
            editor.dialog = Some(Dialog::Share);
        });
        hub.connect(index);
        // There is no server that could answer.
        let window = &mut hub.windows[index];
        let work = window
            .editor
            .update(&mut window.cx, |editor, _| editor.sharing.work.take());
        assert_eq!(work.is_some(), index == 0, "only the owner may know");
    }
}

#[gpui::test]
fn without_a_server_nothing_is_said_of_sharing(cx: &mut TestAppContext) {
    let (editor, cx) = window(Document::from_sheet(map()), cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.connection_text().is_none());
        for entry in crate::commands::COMMANDS {
            let is_there = editor.offers(entry.command);
            assert_eq!(is_there, !entry.command.is_for_sharing());
        }
    });
}
