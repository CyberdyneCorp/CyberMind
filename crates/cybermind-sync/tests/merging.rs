//! What becomes of changes that people make at the same moment.

mod common;

use common::*;
use cybermind_core::diagram::{Kind, Row};
use cybermind_core::*;
use cybermind_sync::{Digest, Files, Received, Shared};

#[test]
fn every_field_survives_the_way_into_the_crdt_and_back() {
    let mut document = full_document();
    let [first, second] = people::<2>(&document);
    assert!(first.missing_files().is_empty());
    for person in [&first, &second] {
        // Sheets get ids, so that links and changes find them.
        for (sheet, shared) in document.sheets.iter_mut().zip(&person.document().sheets) {
            assert!(shared.id > 0 && (sheet.id == 0 || sheet.id == shared.id));
            sheet.id = shared.id;
        }
        assert_eq!(person.document(), &document);
    }
    // As a file too, that others can go on editing.
    let json = second.document().to_json().unwrap();
    assert_eq!(Document::from_json(&json).unwrap(), document);
}

#[test]
fn a_document_can_be_replaced_piece_by_piece() {
    // Every field gets a value, and loses it again.
    let [mut first, mut second] = people(&map());
    let full = full_document();
    let mut empty = map();
    empty.sheets[0].id = sheet(&first).id;
    let (_, update) = first.change(|document| *document = full.clone()).unwrap();
    second.receive(&update.unwrap()).unwrap();
    assert_eq!(second.document(), first.document());
    let mut written = first.document().clone();
    for (sheet, known) in written.sheets.iter_mut().zip(&full.sheets) {
        sheet.id = known.id;
    }
    assert_eq!(written, full);

    let (_, update) = second.change(|document| *document = empty.clone()).unwrap();
    first.receive(&update.unwrap()).unwrap();
    assert_eq!(first.document(), &empty);
    assert_eq!(second.document(), &empty);

    first.receive(&second.undo().unwrap().unwrap()).unwrap();
    for (sheet, known) in written.sheets.iter_mut().zip(&first.document().sheets) {
        sheet.id = known.id;
    }
    assert_eq!(first.document(), &written);
    assert_eq!(second.document(), &written);
}

#[test]
fn different_fields_of_one_topic_are_both_kept() {
    let [mut ann, mut bob] = people(&map());
    let a = find(sheet(&ann), "a");
    edit(&mut ann, |sheet| sheet.edit(a, |c| c.title = "A".into()));
    let red = Some(Color::hex(0xff0000));
    edit(&mut bob, |sheet| sheet.edit(a, |c| c.style.fill = red));
    edit(&mut bob, |sheet| sheet.edit(a, |c| c.markers.star = true));
    edit(&mut ann, |sheet| sheet.edit(a, |c| c.style.italic = true));
    let mut people = [ann, bob];
    meet(&mut people);
    let content = sheet(&people[0]).content(a);
    assert_eq!((content.title.as_str(), content.style.fill), ("A", red));
    assert!(content.markers.star && content.style.italic);
}

#[test]
fn topics_added_at_the_same_moment_are_both_there() {
    let mut people = people::<3>(&map());
    let a = find(sheet(&people[0]), "a");
    for (index, person) in people.iter_mut().enumerate() {
        edit(person, |sheet| {
            for number in 0..3 {
                sheet.insert(a, 1 + number, TopicTree::new(format!("{index}-{number}")));
            }
        });
    }
    meet(&mut people);
    let titles = titles(sheet(&people[0]), "a");
    assert_eq!(titles.len(), 11);
    assert_eq!((&titles[0][..], &titles[10][..]), ("a1", "a2"));
    // Those of one person stay together.
    for at in [1, 4, 7] {
        let person = &titles[at][..1];
        for number in 0..3 {
            assert_eq!(titles[at + number], format!("{person}-{number}"));
        }
    }
}

#[test]
fn moves_that_would_form_a_loop_keep_both_topics() {
    let [mut ann, mut bob] = people(&map());
    let [a, b] = ["a", "b"].map(|title| find(sheet(&ann), title));
    edit(&mut ann, |sheet| assert!(sheet.move_to(a, b, 0)));
    edit(&mut bob, |sheet| assert!(sheet.move_to(b, a, 0)));
    let mut people = [ann, bob];
    meet(&mut people);
    let merged = sheet(&people[0]);
    assert_eq!(merged.topics.len(), 10);
    // Both moves are equally old, so that of the higher id is ignored.
    assert_eq!(merged.topic(a).parent, Some(b));
    assert_eq!(merged.topic(b).parent, Some(merged.root));

    // The ignored move does not come back when the other one is undone by hand.
    let root = merged.root;
    edit(&mut people[1], |sheet| assert!(sheet.move_to(a, root, 0)));
    meet(&mut people);
    assert_eq!(titles(sheet(&people[0]), "root"), ["a", "b", "c"]);
}

#[test]
fn an_edit_in_a_deleted_branch_comes_back_with_it() {
    let [mut ann, mut bob] = people(&map());
    let [a, a1, a2, b] = ["a", "a1", "a2", "b"].map(|title| find(sheet(&ann), title));
    edit(&mut ann, |sheet| sheet.relate(a1, b));
    let state = ann.state();
    bob.receive(&state).unwrap();
    let (_, deleted) = edit(&mut ann, |sheet| assert!(sheet.remove(a)));
    let (_, edited) = edit(&mut bob, |sheet| {
        sheet.edit(a1, |c| c.title = "edited".into());
        sheet.append(a1, TopicTree::new("added"));
        sheet.move_to(a2, b, 0);
    });
    ann.receive(&edited).unwrap();
    bob.receive(&deleted).unwrap();
    for person in [&ann, &bob] {
        assert!(!has(sheet(person), "edited") && !has(sheet(person), "added"));
        // What was moved out in time is still there.
        assert_eq!(titles(sheet(person), "b"), ["a2", "b1", "b2"]);
        assert!(sheet(person).relationships.is_empty());
    }
    let undone = ann.undo().unwrap().unwrap();
    bob.receive(&undone).unwrap();
    assert_eq!(ann.document(), bob.document());
    assert_eq!(titles(sheet(&bob), "a"), ["edited"]);
    assert_eq!(titles(sheet(&bob), "edited"), ["added"]);
    assert_eq!(sheet(&bob).relationships.len(), 1);
}

#[test]
fn undo_takes_back_only_ones_own_changes() {
    let [mut ann, mut bob] = people(&map());
    let [a, b] = ["a", "b"].map(|title| find(sheet(&ann), title));
    let (_, update) = edit(&mut ann, |sheet| {
        sheet.append(a, TopicTree::new("new"));
    });
    bob.receive(&update).unwrap();
    let (_, update) = edit(&mut bob, |sheet| sheet.edit(b, |c| c.title = "B".into()));
    ann.receive(&update).unwrap();

    bob.receive(&ann.undo().unwrap().unwrap()).unwrap();
    for person in [&ann, &bob] {
        assert!(!has(sheet(person), "new") && has(sheet(person), "B"));
    }
    assert!(!ann.can_undo() && ann.can_redo());
    assert_eq!(ann.undo().unwrap(), None);
    bob.receive(&ann.redo().unwrap().unwrap()).unwrap();
    assert!(has(sheet(&bob), "new") && has(sheet(&bob), "B"));
    assert_eq!(ann.document(), bob.document());
}

#[test]
fn undo_leaves_what_someone_else_wrote_over_it() {
    let [mut ann, mut bob] = people(&map());
    let a = find(sheet(&ann), "a");
    let (_, update) = edit(&mut ann, |sheet| sheet.edit(a, |c| c.title = "ann".into()));
    bob.receive(&update).unwrap();
    let (_, update) = edit(&mut bob, |sheet| sheet.edit(a, |c| c.title = "bob".into()));
    ann.receive(&update).unwrap();
    if let Some(update) = ann.undo().unwrap() {
        bob.receive(&update).unwrap();
    }
    assert_eq!(sheet(&ann).content(a).title, "bob");
    assert_eq!(ann.document(), bob.document());
}

#[test]
fn undoing_a_new_topic_keeps_what_others_put_into_it_for_redo() {
    let [mut ann, mut bob] = people(&map());
    let root = sheet(&ann).root;
    let (new, update) = edit(&mut ann, |sheet| sheet.append(root, TopicTree::new("new")));
    bob.receive(&update).unwrap();
    let (_, update) = edit(&mut bob, |sheet| {
        sheet.edit(new, |content| {
            content.title = "renamed".into();
            content.note = "by bob".into();
            content.labels.push("label".into());
        });
        sheet.append(new, TopicTree::new("below"));
    });
    ann.receive(&update).unwrap();
    bob.receive(&ann.undo().unwrap().unwrap()).unwrap();
    assert!(sheet(&bob).get(new).is_none() && !has(sheet(&bob), "below"));
    bob.receive(&ann.redo().unwrap().unwrap()).unwrap();
    assert_eq!(ann.document(), bob.document());
    let content = sheet(&bob).content(new);
    assert_eq!(
        (&content.title[..], &content.note[..]),
        ("renamed", "by bob")
    );
    assert_eq!(content.labels, ["label"]);
    assert_eq!(titles(sheet(&bob), "renamed"), ["below"]);
}

#[test]
fn a_new_sheet_that_others_changed_can_be_undone() {
    let [mut ann, mut bob] = people(&map());
    let mut added = map().sheets.remove(0);
    added.title = "Second".into();
    let (_, update) = ann.change(|document| document.sheets.push(added)).unwrap();
    bob.receive(&update.unwrap()).unwrap();
    // Bob's fields stay when Ann takes back hers.
    let changed = bob.change(|document| {
        document.sheets.swap(0, 1);
        document.sheets[0].theme = "other".into();
        let root = document.sheets[0].root;
        document.sheets[0].append(root, TopicTree::new("from bob"));
    });
    ann.receive(&changed.unwrap().1.unwrap()).unwrap();
    let whole = ann.document().clone();
    bob.receive(&ann.undo().unwrap().unwrap()).unwrap();
    for person in [&ann, &bob] {
        assert_eq!(person.document().sheets.len(), 1);
        assert!(has(sheet(person), "a"));
    }
    bob.receive(&ann.redo().unwrap().unwrap()).unwrap();
    assert_eq!(ann.document(), &whole);
    assert_eq!(bob.document(), &whole);
}

#[test]
fn an_ignored_move_does_not_lead_into_a_deleted_branch() {
    let [mut ann, mut bob] = people(&map());
    let [a, a1, b, c] = ["a", "a1", "b", "c"].map(|title| find(sheet(&ann), title));
    let (x, update) = edit(&mut ann, |sheet| sheet.append(a1, TopicTree::new("x")));
    bob.receive(&update).unwrap();
    // Ann takes `x` out of `a1`, and then deletes `a1`. Bob moves `a` below
    // `x`. The last move of Ann is the latest, so it is ignored.
    for parent in [b, c, a1, a] {
        edit(&mut ann, |sheet| assert!(sheet.move_to(x, parent, 0)));
    }
    edit(&mut ann, |sheet| assert!(sheet.remove(a1)));
    edit(&mut bob, |sheet| assert!(sheet.move_to(x, b, 0)));
    edit(&mut bob, |sheet| assert!(sheet.move_to(a, x, 0)));
    let mut people = [ann, bob];
    meet(&mut people);
    let merged = sheet(&people[0]);
    assert_eq!(merged.topic(x).parent, Some(merged.root));
    assert_eq!(merged.topic(a).parent, Some(x));
    assert!(merged.get(a1).is_none());

    // The next change writes this down, and nothing appears or moves again.
    let root = merged.root;
    edit(&mut people[1], |sheet| assert!(sheet.move_to(a, root, 0)));
    meet(&mut people);
    let merged = sheet(&people[0]);
    assert_eq!(merged.topic(x).parent, Some(root));
    assert!(merged.get(a1).is_none());
}

#[test]
fn a_sheet_from_elsewhere_with_a_known_id_is_a_new_one() {
    // Its topics count from 1 like those of the sheet it replaces, but they
    // are others.
    let [mut ann, mut bob] = people(&map());
    let root = sheet(&ann).root;
    let mut other = Sheet::from_tree("Other", TopicTree::new("another root"));
    other.id = sheet(&ann).id;
    let (_, update) = ann.change(|document| document.sheets[0] = other).unwrap();
    edit(&mut bob, |sheet| sheet.append(root, TopicTree::new("new")));
    bob.receive(&update.unwrap()).unwrap();
    assert_eq!(bob.document().sheets.len(), 1);
    assert_eq!(sheet(&bob).topics.len(), 1);
    assert_eq!(
        sheet(&bob).topic(sheet(&bob).root).content.title,
        "another root"
    );
}

#[test]
fn one_change_is_one_step_and_typing_is_too() {
    let [mut ann] = people(&map());
    let before = ann.document().clone();
    let [a, b] = ["a", "b"].map(|title| find(sheet(&ann), title));
    ann.change(|document| {
        let chart = document.turn_into_flowchart(0, a);
        document.sheets[0].remove(b);
        document.sheets.swap(0, chart);
    })
    .unwrap();
    let changed = ann.document().clone();
    assert_eq!(changed.sheets.len(), 2);
    ann.undo().unwrap();
    assert_eq!(ann.document(), &before);
    ann.redo().unwrap();
    assert_eq!(ann.document(), &changed);
    ann.undo().unwrap();

    let type_text = |person: &mut Shared, key: &str, text: &str| {
        let change = |document: &mut Document| {
            document.sheets[0].edit(a, |content| content.title = text.to_owned());
        };
        person.change_merged(key, change).unwrap().1.unwrap()
    };
    for text in ["t", "ty", "typ"] {
        type_text(&mut ann, "a", text);
    }
    type_text(&mut ann, "b", "other");
    ann.undo().unwrap();
    assert_eq!(sheet(&ann).content(a).title, "typ");
    // Begins a new step, although the key is the same as before.
    type_text(&mut ann, "a", "again");
    ann.undo().unwrap();
    assert_eq!(sheet(&ann).content(a).title, "typ");
    ann.undo().unwrap();
    assert_eq!(ann.document(), &before);
    assert!(!ann.can_undo());
}

#[test]
fn notes_merge_by_character() {
    let [mut ann, mut bob] = people(&map());
    let a = find(sheet(&ann), "a");
    let write = |person: &mut Shared, note: &str| {
        edit(person, |sheet| sheet.edit(a, |c| c.note = note.to_owned())).1
    };
    let update = write(&mut ann, "Größe: 🚀 und Ziel");
    bob.receive(&update).unwrap();
    write(&mut ann, "Die Größe: 🚀 und Ziel");
    write(&mut bob, "Größe: 🌍 und Ziel!");
    let mut people = [ann, bob];
    meet(&mut people);
    let note = |person: &Shared| sheet(person).content(a).note.clone();
    assert_eq!(note(&people[0]), "Die Größe: 🌍 und Ziel!");
    people[0].undo().unwrap();
    assert_eq!(note(&people[0]), "Größe: 🌍 und Ziel!");
}

#[test]
fn notes_begun_at_the_same_moment_are_both_kept() {
    let mut people = people::<2>(&map());
    let a = find(sheet(&people[0]), "a");
    for (person, note) in people.iter_mut().zip(["ann ", "bob "]) {
        edit(person, |sheet| sheet.edit(a, |c| c.note = note.into()));
    }
    meet(&mut people);
    let note = &sheet(&people[0]).content(a).note;
    assert!(note == "ann bob " || note == "bob ann ", "{note}");
}

#[test]
fn lists_merge_by_entry() {
    let mut document = Document::from_sheet(full_diagram(Kind::Entity));
    let first = document.sheets[0].shapes()[0];
    let row = |name: &str| Row {
        name: name.into(),
        ..Row::default()
    };
    let rows = ["one", "two", "three"].map(row);
    document.sheets[0].edit(first, |content| content.rows = rows.to_vec());
    let [mut ann, mut bob] = people(&document);
    edit(&mut ann, |sheet| {
        sheet.edit(first, |content| {
            content.rows.push(row("ann"));
            content.labels.push("x".into());
            content.rows[0].kind = "int".into();
        });
    });
    edit(&mut bob, |sheet| {
        sheet.edit(first, |content| {
            content.rows.remove(1);
            content.rows.insert(0, row("bob"));
            content.labels.push("y".into());
        });
    });
    let mut people = [ann, bob];
    meet(&mut people);
    let content = sheet(&people[1]).content(first);
    let names: Vec<&str> = content.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["bob", "one", "three", "ann"]);
    assert_eq!(content.rows[1].kind, "int");
    assert_eq!(content.labels.len(), 2);
}

#[test]
fn connectors_merge_by_field() {
    let mut people = people::<2>(&Document::from_sheet(full_diagram(Kind::Flowchart)));
    let count = sheet(&people[0]).relationships.len();
    edit(&mut people[0], |sheet| {
        sheet.relationships[1].title = "yes".into();
        sheet.relationships[2].style.line = LineKind::Dashed;
    });
    edit(&mut people[1], |sheet| {
        sheet.relationships[1].style.end = Mark::Circle;
        sheet.relationships[2].style.route = Route::Elbow;
        sheet.relationships.remove(0);
        let shapes = sheet.shapes();
        sheet.connect(shapes[1], shapes[1]).unwrap();
    });
    meet(&mut people);
    let lines = &sheet(&people[0]).relationships;
    assert_eq!(lines.len(), count);
    assert_eq!(
        (&lines[0].title[..], lines[0].style.end),
        ("yes", Mark::Circle)
    );
    let style = lines[1].style;
    assert_eq!((style.line, style.route), (LineKind::Dashed, Route::Elbow));
}

#[test]
fn ranges_follow_what_others_do_to_their_ends() {
    let mut people = people::<2>(&map());
    let [a, b, c] = ["a", "b", "c"].map(|title| find(sheet(&people[0]), title));
    edit(&mut people[0], |sheet| {
        sheet.add_boundary(&[a, b]);
        sheet.add_boundary(&[a]);
        sheet.add_summary(&[b, c], "sum").unwrap();
        let end = sheet.add_summary(&[a], "sum of a").unwrap();
        sheet.append(end, TopicTree::new("work"));
    });
    edit(&mut people[1], |sheet| {
        sheet.move_to(a, c, 0);
        sheet.move_to(c, sheet.root, 0);
    });
    meet(&mut people);
    let merged = sheet(&people[1]);
    let root = merged.topic(merged.root);
    let frames = root
        .boundaries
        .iter()
        .map(|frame| (frame.first, frame.last));
    assert_eq!(frames.collect::<Vec<_>>(), [(b, b)]);
    let [summary] = &root.summaries[..] else {
        panic!("{:?}", root.summaries)
    };
    assert_eq!((summary.first, summary.last), (c, b));
    // There is nothing left to sum up, but the topics are still there.
    assert!(titles(merged, "root").contains(&"sum of a".to_owned()));
    assert_eq!(titles(merged, "sum of a"), ["work"]);
}

#[test]
fn a_topic_floated_and_moved_at_once_has_a_place() {
    let mut people = people::<2>(&map());
    let [a, b, c] = ["a", "b", "c"].map(|title| find(sheet(&people[0]), title));
    for (floater, mover) in [(0, 1), (1, 0)] {
        let topic = [a, b][floater];
        edit(&mut people[floater], |s| s.move_floating(topic, (5., 6.)));
        edit(&mut people[mover], |s| s.move_to(topic, c, 0));
    }
    meet(&mut people);
    assert_eq!(sheet(&people[0]).topics.len(), 10);
}

#[test]
fn one_sheet_stays_when_two_people_delete_different_ones() {
    let mut document = map();
    document
        .sheets
        .push(Sheet::from_tree("Two", TopicTree::new("two")));
    let mut people = people::<2>(&document);
    for (index, person) in people.iter_mut().enumerate() {
        person
            .change(|document| document.sheets.remove(index))
            .unwrap();
    }
    meet(&mut people);
    assert_eq!(people[0].document().sheets.len(), 1);
    // It is a sheet like any other.
    people[0]
        .change(|d| d.sheets[0].title = "Left".into())
        .unwrap();
    people[1]
        .change(|d| {
            d.sheets
                .push(Sheet::from_tree("New", TopicTree::new("new")))
        })
        .unwrap();
    meet(&mut people);
    let titles = people[1]
        .document()
        .sheets
        .iter()
        .map(|sheet| &sheet.title[..]);
    assert_eq!(titles.collect::<Vec<_>>(), ["Left", "New"]);
}

#[test]
fn sheets_linked_at_the_same_moment_get_different_ids() {
    let mut people = people::<2>(&map());
    for (person, title) in people.iter_mut().zip(["a", "b"]) {
        let branch = find(sheet(person), title);
        person.change(|d| d.turn_into_flowchart(0, branch)).unwrap();
    }
    meet(&mut people);
    let document = people[0].document();
    assert_eq!(document.sheets.len(), 3);
    for title in ["a", "b"] {
        let topic = find(&document.sheets[0], title);
        let Some(Target::Sheet { sheet }) = document.sheets[0].content(topic).link else {
            panic!("no link");
        };
        let linked = document.sheet_with_id(sheet).unwrap();
        assert_eq!(document.sheets[linked].title, title);
    }
}

#[test]
fn updates_wait_for_the_ones_before_them() {
    let [mut ann, mut bob, mut eve] = people(&map());
    let a = find(sheet(&ann), "a");
    let (new, first) = edit(&mut ann, |sheet| sheet.append(a, TopicTree::new("new")));
    bob.receive(&first).unwrap();
    let (_, second) = edit(&mut bob, |sheet| {
        sheet.edit(new, |c| c.note = "note".into())
    });
    let (_, third) = edit(&mut bob, |sheet| {
        sheet.edit(new, |c| c.title = "newer".into())
    });
    let before = eve.document().clone();
    for _ in 0..2 {
        assert_eq!(eve.receive(&third).unwrap(), Received::Waiting);
        assert_eq!(eve.receive(&second).unwrap(), Received::Waiting);
    }
    assert!(eve.is_waiting() && *eve.document() == before);
    assert_eq!(eve.receive(&first).unwrap(), Received::Merged);
    assert!(!eve.is_waiting());
    assert_eq!(eve.document(), bob.document());
    assert_eq!(eve.receive(&second).unwrap(), Received::Merged);
}

#[test]
fn someone_who_was_away_asks_for_what_is_new() {
    let [mut ann, mut bob] = people(&map());
    let a = find(sheet(&ann), "a");
    edit(&mut ann, |sheet| sheet.edit(a, |c| c.title = "A".into()));
    edit(&mut bob, |sheet| sheet.remove(find(sheet, "b")));
    let missing = ann.changes_since(&bob.version()).unwrap();
    assert!(missing.len() < 200, "{}", missing.len());
    bob.receive(&missing).unwrap();
    ann.receive(&bob.changes_since(&ann.version()).unwrap())
        .unwrap();
    assert_eq!(ann.document(), bob.document());
}

#[test]
fn small_changes_are_small_updates() {
    let template = map().sheets[0].tree(TopicId(1));
    let root = TopicTree::new("root").with((0..200).map(|_| template.clone()));
    let mut sheet = Sheet::from_tree("Large", root);
    let first = sheet.topic(sheet.root).children[0];
    sheet.edit(first, |content| content.image = Some(picture(3)));
    let [mut ann] = people(&Document::from_sheet(sheet));
    let sizes = [
        edit(&mut ann, |s| s.edit(first, |c| c.title = "x".into()))
            .1
            .len(),
        edit(&mut ann, |s| s.move_to(first, s.root, 100)).1.len(),
        edit(&mut ann, |s| s.edit(first, |c| c.note = "x".into()))
            .1
            .len(),
        edit(&mut ann, |s| s.remove(first)).1.len(),
    ];
    assert!(sizes.iter().all(|size| *size < 300), "{sizes:?}");
}

#[test]
fn pictures_stay_outside_and_can_arrive_later() {
    let files = Store::default();
    let mut ann = Shared::new_with(&map(), Box::new(files.clone()), 1).unwrap();
    let elsewhere = Store::default();
    let mut bob = Shared::open_with(&ann.state(), Box::new(elsewhere.clone()), 2).unwrap();
    let a = find(sheet(&ann), "a");
    let image = Picture {
        data: vec![5; 100_000].into(),
        ..picture(0)
    };
    let digest = Digest::of(&image.data);
    let (_, update) = edit(&mut ann, |s| s.edit(a, |c| c.image = Some(image.clone())));
    assert!(update.len() < 500);
    assert!(files.get(digest).is_some());

    bob.receive(&update).unwrap();
    assert_eq!(Vec::from_iter(bob.missing_files()), [&digest]);
    // Editing around it does not lose it.
    let (_, update) = edit(&mut bob, |s| {
        s.edit(a, |c| {
            c.title = "A".into();
            c.image.as_mut().unwrap().width = 50.;
        });
    });
    ann.receive(&update).unwrap();
    let wider = Picture {
        width: 50.,
        ..image
    };
    assert_eq!(sheet(&ann).content(a).image, Some(wider.clone()));

    elsewhere.0.borrow_mut().insert(digest, wider.data.clone());
    bob.refresh_files().unwrap();
    assert!(bob.missing_files().is_empty());
    assert_eq!(bob.document(), ann.document());
}

#[test]
fn a_change_that_others_could_not_read_is_refused() {
    let [mut ann] = people(&map());
    let before = ann.document().clone();
    let state = ann.state();
    let a = find(sheet(&ann), "a");
    assert!(ann.change(|document| document.sheets.clear()).is_err());
    let deep = ann.change(|document| {
        let sheet = &mut document.sheets[0];
        (0..250).fold(a, |parent, _| sheet.append(parent, TopicTree::new("x")))
    });
    assert!(deep.is_err());
    let large = "x".repeat(cybermind_sync::MAX_UPDATE);
    let large = ann.change(|d| d.sheets[0].edit(a, |content| content.title = large));
    assert!(large.is_err());
    assert_eq!((ann.document(), ann.state()), (&before, state));
    assert!(!ann.can_undo());
}
