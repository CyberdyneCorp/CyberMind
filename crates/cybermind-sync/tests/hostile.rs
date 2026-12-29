//! Updates from people who do not use CyberMind, or not as intended.

mod common;

use std::collections::HashMap;

use common::*;
use cybermind_core::diagram::{Kind, Part, step};
use cybermind_core::ids::Random;
use cybermind_core::*;
use cybermind_sync::{Digest, Received, Shared};
use yrs::updates::decoder::Decode;
use yrs::{Any, Array, Doc, Map, ReadTxn, StateVector, Text, Transact, Update};

/// A document with everything of `person` that can be changed at will.
fn copy(person: &Shared) -> (Doc, StateVector) {
    let doc = Doc::new();
    let state = Update::decode_v1(&person.state()).unwrap();
    doc.transact_mut().apply_update(state).unwrap();
    let version = doc.transact().state_vector();
    (doc, version)
}

fn update_of((doc, version): &(Doc, StateVector)) -> Vec<u8> {
    doc.transact().encode_diff_v1(version)
}

/// Sets fields as no app would, and returns the update.
fn forge(person: &Shared, fields: &[(String, Option<&str>)]) -> Vec<u8> {
    let copy = copy(person);
    let map = copy.0.get_or_insert_map("items");
    let mut txn = copy.0.transact_mut();
    for (name, value) in fields {
        match value {
            Some(value) => _ = map.insert(&mut txn, name.as_str(), *value),
            None => _ = map.remove(&mut txn, name),
        }
    }
    drop(txn);
    update_of(&copy)
}

/// Checks that an update changes nothing, now and later.
fn assert_refused(person: &mut Shared, update: &[u8], what: &str) {
    let (document, state) = (person.document().clone(), person.state());
    assert!(person.receive(update).is_err(), "{what}");
    assert_eq!(person.document(), &document, "{what}");
    assert_eq!(person.state(), state, "{what}");
    assert!(!person.is_waiting(), "{what}");
}

/// Everything still works.
fn assert_works(person: &mut Shared) {
    let root = person.document().sheets[0].root;
    let (_, update) = edit(person, |sheet| sheet.append(root, TopicTree::new("works")));
    let mut other = people::<2>(&map());
    other[1] = Shared::open(&person.state(), Box::new(HashMap::<Digest, Blob>::new())).unwrap();
    assert_eq!(other[1].receive(&update).unwrap(), Received::Merged);
    assert!(has(sheet(&other[1]), "works"));
    person.undo().unwrap();
}

#[test]
fn damaged_fields_are_refused() {
    let [mut ann] = people(&Document::from_sheet(full_map()));
    let id = sheet(&ann).id;
    let a = find(sheet(&ann), "a").0;
    let topic = |field: &str| format!("topic/{id}/{a}:{field}");
    let deep = "[".repeat(100_000);
    let place = |order: &str| format!(r#"{{"spot":"floating","order":"{order}"}}"#);
    let (empty, zero, long) = (place(""), place("V0"), place(&"V".repeat(1000)));
    let cases = [
        (topic("title"), "no json"),
        (topic("title"), "7"),
        (topic("title"), &deep),
        (topic("markers"), "3"),
        (topic("style.shape"), "\"blob\""),
        (topic("style.size"), "[1e300,1]"),
        (topic("position"), "[1,1e39]"),
        (topic("image"), r#"{"data":"AAAA","width":40,"height":40}"#),
        (topic("image"), r#"{"data":"","width":-1,"height":40}"#),
        (topic("covers"), "[1]"),
        (topic("part"), "null"),
        (topic("part"), r#"{"is":"branch"}"#),
        (topic("part.is"), "\"nothing\""),
        (topic("part.kind"), "\"none\""),
        (topic("part.side"), "\"below\""),
        (topic("part.from"), "-1"),
        (topic("part.who"), "\"1\""),
        (topic("part.when"), "1"),
        (topic("place"), "null0"),
        (topic("place"), &empty),
        (topic("place"), &zero),
        (topic("place"), &long),
        (topic("original"), r#"{"json":{},"files":{"a":"AAAA"}}"#),
        ("topic/1:title".into(), "\"x\""),
        ("topic/01/1:title".into(), "\"x\""),
        ("title".into(), "\"x\""),
        ("unknown/1:title".into(), "\"x\""),
        ("document:version".into(), "9999"),
        ("document:version".into(), "\"4\""),
        (format!("sheet/{id}:root"), "-1"),
        (format!("sheet/{id}:diagram"), "null"),
        (format!("sheet/{id}:diagram.kind"), "\"none\""),
        (format!("sheet/{id}:diagram.numbered"), "1"),
        (format!("sheet/{id}:own_theme.line_width"), "1"),
        (format!("sheet/{id}:own_theme"), r##"{"id":"own"}"##),
        ("sheet/0:made".into(), "true"),
    ];
    for (name, value) in &cases {
        let update = forge(&ann, &[(name.clone(), Some(value))]);
        assert_refused(&mut ann, &update, &format!("{name} = {value:.60}"));
    }
    let update = forge(&ann, &[("document:version".into(), None)]);
    assert_refused(&mut ann, &update, "no version");
    assert_works(&mut ann);
}

/// The names of all fields `field` of items that are `kind`.
fn fields(person: &Shared, kind: &str, field: &str) -> Vec<String> {
    let (doc, _) = copy(person);
    let map = doc.get_or_insert_map("items");
    let txn = doc.transact();
    let names = map.keys(&txn).map(str::to_owned);
    let end = format!(":{field}");
    names
        .filter(|name| name.starts_with(kind) && name.ends_with(&end))
        .collect()
}

/// What is not shown is checked too, or undo and redo would be refused later,
/// and people would no longer have the same document.
#[test]
fn damage_that_is_hidden_is_refused_at_once() {
    let mut document = Document::from_sheet(full_map());
    document.sheets.push(map().sheets.remove(0));
    let kinds = [
        ("sheet/", "title"),
        ("topic/", "title"),
        ("entry/", "value"),
        ("line/", "title"),
        ("frame/", "title"),
    ];
    // Deleted, and then undone.
    let [mut ann] = people(&document);
    let before = ann.document().clone();
    let names = kinds.map(|(kind, field)| fields(&ann, kind, field));
    let deletion = ann.change(|document| {
        let sheet = &mut document.sheets[0];
        sheet.relationships.clear();
        for topic in sheet.all() {
            let topic = sheet.topic_mut(topic).unwrap();
            topic.boundaries.clear();
            topic.content.labels.clear();
            topic.content.callouts.clear();
            topic.content.rows.clear();
            topic.content.markers.stickers.clear();
        }
        document.sheets.remove(1);
    });
    deletion.unwrap();
    for name in names.iter().flatten() {
        let update = forge(&ann, &[(name.clone(), Some("7"))]);
        assert_refused(&mut ann, &update, name);
    }
    ann.undo().unwrap().unwrap();
    assert_eq!(ann.document(), &before);

    // Made, undone, and then redone.
    let [mut ann] = people(&map());
    let made = ann.change(|document| {
        let id = document.sheets[0].id;
        document.sheets[0] = Sheet {
            id,
            ..before.sheets[0].clone()
        };
        document.sheets.push(map().sheets.remove(0));
    });
    made.unwrap();
    let after = ann.document().clone();
    let names = kinds.map(|(kind, field)| fields(&ann, kind, field));
    ann.undo().unwrap().unwrap();
    for (names, (kind, _)) in names.iter().zip(kinds) {
        assert!(!names.is_empty(), "{kind}");
        for name in names {
            let update = forge(&ann, &[(name.clone(), Some("7"))]);
            assert_refused(&mut ann, &update, name);
        }
    }
    ann.redo().unwrap().unwrap();
    assert_eq!(ann.document(), &after);
}

#[test]
fn strange_shapes_become_valid_documents() {
    let [mut ann] = people(&Document::from_sheet(full_map()));
    let id = sheet(&ann).id;
    let ids: Vec<u64> = sheet(&ann).topics.keys().map(|id| id.0).collect();
    let mut random = Random::new(5);
    for _ in 0..200 {
        let mut one = || ids[random.number() as usize % ids.len()];
        let mut fields = Vec::new();
        for _ in 0..8 {
            let spot = match one() % 5 {
                0 => "\"root\"".to_owned(),
                1 => "\"floating\"".to_owned(),
                2 => format!("{{\"summary\":{}}}", one()),
                3 => format!("{{\"child\":{}}}", one() + 1_000_000),
                _ => format!("{{\"child\":{}}}", one()),
            };
            let moved = [0, u64::MAX, 7][one() as usize % 3];
            let place = format!("{{\"spot\":{spot},\"order\":\"V\",\"moved\":{moved}}}");
            fields.push((format!("topic/{id}/{}:place", one()), place));
            fields.push((
                format!("topic/{id}/{}:covers", one()),
                format!("[{},{}]", one(), one()),
            ));
            fields.push((format!("line/{id}/{}:from", one()), one().to_string()));
        }
        fields.push((format!("sheet/{id}:root"), one().to_string()));
        if one() % 3 == 0 {
            fields.push((format!("sheet/{id}:diagram.kind"), "\"state\"".to_owned()));
        }
        let fields: Vec<_> = fields
            .iter()
            .map(|(name, v)| (name.clone(), Some(&v[..])))
            .collect();
        let update = forge(&ann, &fields);
        ann.receive(&update).unwrap();
        ann.document().sheets[0].validate().unwrap();
        // The next change writes down what everyone sees.
        let (_, meant) = {
            let title = |sheet: &mut Sheet| {
                sheet.title.push('x');
                sheet.clone()
            };
            let (meant, update) = edit(&mut ann, title);
            (update, meant)
        };
        assert_eq!(sheet(&ann).topics, meant.topics);
    }
    // Even without a root topic there is a map.
    let update = forge(&ann, &[(format!("sheet/{id}:root"), Some("123456789"))]);
    ann.receive(&update).unwrap();
    assert_works(&mut ann);
}

#[test]
fn strange_steps_become_sound_sequences() {
    let [mut ann, mut bob] = people(&Document::from_sheet(full_diagram(Kind::Sequence)));
    let id = sheet(&ann).id;
    let ids: Vec<u64> = sheet(&ann).topics.keys().map(|id| id.0).collect();
    let mut random = Random::new(6);
    let sorts = [
        "message",
        "note",
        "activate",
        "deactivate",
        "fragment",
        "branch",
    ];
    for _ in 0..500 {
        let mut below = |count: usize| random.number() as usize % count;
        let mut fields = Vec::new();
        for _ in 0..6 {
            let mut one = || ids[below(ids.len())];
            let (to, parent, end) = (one(), one(), one());
            let step = format!("topic/{id}/{to}");
            let place = format!("{{\"spot\":{{\"child\":{parent}}},\"order\":\"V\"}}");
            // Some then lack a field, or have one of another sort.
            let field = ["from", "to", "who"][below(3)];
            let kind = ["\"call\"", "\"loop\"", "\"alternative\""][below(3)];
            let sort = format!("\"{}\"", sorts[below(sorts.len())]);
            fields.extend([
                (format!("{step}:place"), Some(place)),
                (format!("{step}:part.is"), (below(4) > 0).then_some(sort)),
                (format!("{step}:part.{field}"), Some(end.to_string())),
                (format!("{step}:part.kind"), Some(kind.to_owned())),
            ]);
        }
        let fields: Vec<_> = fields
            .iter()
            .map(|(name, value)| (name.clone(), value.as_deref()))
            .collect();
        let update = forge(&ann, &fields);
        ann.receive(&update).unwrap();
        bob.receive(&update).unwrap();
        assert_eq!(ann.document(), bob.document());
        sheet(&ann).validate().unwrap();
        // The next change writes down what everyone sees, and it can be undone.
        let before = ann.document().clone();
        let who = sheet(&ann).participants().first().copied();
        let (meant, update) = edit(&mut ann, |sheet| {
            let who = who.unwrap_or_else(|| sheet.append(sheet.root, TopicTree::new("one")));
            sheet.insert_at(sheet.last_slot(), step("", Part::Activate { who }));
            sheet.clone()
        });
        assert_eq!(sheet(&ann).topics, meant.topics);
        bob.receive(&update).unwrap();
        bob.receive(&ann.undo().unwrap().unwrap()).unwrap();
        assert_eq!(ann.document(), &before);
        assert_eq!(bob.document(), &before);
    }
}

/// Steps that make no sense are repaired in every copy for every update.
#[test]
fn many_senseless_steps_are_repaired_quickly() {
    let [mut ann] = people(&Document::from_sheet(full_diagram(Kind::Sequence)));
    let id = sheet(&ann).id;
    let a = find(sheet(&ann), "A").0;
    let steps = (0..20_000).flat_map(|number| {
        let step = format!("topic/{id}/{}", 1_000 + number);
        let part = ["\"deactivate\"", "\"message\"", "\"branch\""][number % 3];
        let place = r#"{"spot":{"child":PARENT},"order":"V"}"#;
        [
            (format!("{step}:made"), "true".to_owned()),
            (
                format!("{step}:place"),
                place.replace("PARENT", &a.to_string()),
            ),
            (format!("{step}:part.is"), part.to_owned()),
            (format!("{step}:part.who"), a.to_string()),
        ]
    });
    let steps: Vec<_> = steps.collect();
    let fields: Vec<_> = steps
        .iter()
        .map(|(name, value)| (name.clone(), Some(&value[..])))
        .collect();
    let topics = sheet(&ann).topics.len();
    let update = forge(&ann, &fields);
    let start = std::time::Instant::now();
    ann.receive(&update).unwrap();
    let time = start.elapsed();
    assert_eq!(sheet(&ann).topics.len(), topics);
    assert!(time.as_secs() < 20, "{time:?}");
}

#[test]
fn other_kinds_of_content_are_refused() {
    let [mut ann] = people(&map());
    let (id, a) = (sheet(&ann).id, find(sheet(&ann), "a").0);
    let title = format!("topic/{id}/{a}:title");
    let note = format!("topic/{id}/{a}:note");
    type Forgery<'a> = (&'a str, Box<dyn Fn(&Doc) + 'a>);
    let forged: Vec<Forgery> = vec![
        (
            "a number",
            Box::new(|doc| {
                doc.get_or_insert_map("items")
                    .insert(&mut doc.transact_mut(), &title[..], 5);
            }),
        ),
        (
            "bytes",
            Box::new(|doc| {
                let bytes = Any::Buffer(vec![0; 9].into());
                doc.get_or_insert_map("items")
                    .insert(&mut doc.transact_mut(), &title[..], bytes);
            }),
        ),
        (
            "a map",
            Box::new(|doc| {
                let map = yrs::MapPrelim::from([("a", "b")]);
                doc.get_or_insert_map("items")
                    .insert(&mut doc.transact_mut(), &title[..], map);
            }),
        ),
        (
            "a document",
            Box::new(|doc| {
                doc.get_or_insert_map("items").insert(
                    &mut doc.transact_mut(),
                    &title[..],
                    Doc::new(),
                );
            }),
        ),
        (
            "a text as title",
            Box::new(|doc| {
                let text = yrs::TextPrelim::new("x");
                doc.get_or_insert_map("items")
                    .insert(&mut doc.transact_mut(), &title[..], text);
            }),
        ),
        (
            "a title as note",
            Box::new(|doc| {
                doc.get_or_insert_map("items")
                    .insert(&mut doc.transact_mut(), &note[..], "x");
            }),
        ),
        (
            "another root",
            Box::new(|doc| {
                doc.get_or_insert_map("other")
                    .insert(&mut doc.transact_mut(), "a", "x");
            }),
        ),
        (
            "a list",
            Box::new(|doc| {
                doc.get_or_insert_array("list")
                    .push_back(&mut doc.transact_mut(), "x");
            }),
        ),
        (
            "a formatted note",
            Box::new(|doc| {
                let map = doc.get_or_insert_map("items");
                let mut txn = doc.transact_mut();
                let Some(yrs::Out::YText(text)) = map.get(&txn, &note) else {
                    panic!()
                };
                let bold = yrs::types::Attrs::from([("b".into(), true.into())]);
                text.insert_with_attributes(&mut txn, 0, "x", bold);
            }),
        ),
    ];
    for (what, change) in &forged {
        let copy = copy(&ann);
        change(&copy.0);
        assert_refused(&mut ann, &update_of(&copy), what);
    }
    assert_works(&mut ann);
}

#[test]
fn an_update_in_the_name_of_someone_else_is_refused() {
    let [mut ann, mut bob] = people(&map());
    let b = find(sheet(&bob), "b");
    // Bob's app was copied together with its state.
    let mut twin = Shared::open_with(&ann.state(), Box::new(Store::default()), 101).unwrap();
    let (_, update) = edit(&mut twin, |sheet| {
        sheet.edit(b, |c| c.title = "twin".into())
    });
    assert_refused(&mut bob, &update, "someone else with the same id");
    ann.receive(&update).unwrap();
}

#[test]
fn promises_without_bytes_cost_nothing() {
    let [mut ann] = people(&map());
    let huge = [0xff, 0xff, 0xff, 0xff, 0x0f];
    let around = |start: &[u8], end: &[u8]| [start, &huge[..], end].concat();
    let cases = [
        vec![],
        vec![0],
        vec![0, 0, 0],
        around(&[], &[]),
        around(&[1], &[1, 0]),
        // A client with an endless clock, and one that skips.
        around(&[1, 1, 1], &[0, 1, 0]),
        vec![1, 1, 1, 0, 10, 5, 0],
        // Many values, deletions and an endless number.
        around(
            &[
                1, 1, 1, 0, 0x28, 1, 5, b'i', b't', b'e', b'm', b's', 1, b'a', 8,
            ],
            &[0],
        ),
        around(&[0, 1, 1], &[]),
        around(&[0, 1, 1, 1], &huge),
        vec![0xff; 40],
    ];
    for case in &cases {
        assert_refused(&mut ann, case, &format!("{case:?}"));
        assert!(Shared::open(case, Box::new(Store::default())).is_err());
        if !case.is_empty() && case != &[0] {
            assert!(ann.changes_since(case).is_err(), "{case:?}");
        }
    }
    let large = vec![0; cybermind_sync::MAX_UPDATE + 1];
    assert_refused(&mut ann, &large, "large");
    assert!(Shared::open(&[0, 0], Box::new(Store::default())).is_err());
    assert_eq!(ann.receive(&[0, 0]).unwrap(), Received::Merged);
}

#[test]
fn waiting_updates_have_limits_and_bad_ones_are_dropped() {
    let [mut ann, mut bob] = people(&map());
    let a = find(sheet(&ann), "a");
    let id = sheet(&ann).id;
    let (_, first) = edit(&mut bob, |sheet| sheet.edit(a, |c| c.title = "bob".into()));
    // Damage that waits for something else, and arrives before it.
    let bad = forge(&bob, &[(format!("topic/{id}/{}:title", a.0), Some("7"))]);
    assert_eq!(ann.receive(&bad).unwrap(), Received::Waiting);
    assert_eq!(ann.receive(&first).unwrap(), Received::Merged);
    assert!(!ann.is_waiting());
    assert_eq!(ann.document(), bob.document());

    edit(&mut bob, |sheet| {
        sheet.edit(a, |c| c.title = "missing".into())
    });
    let mut refused = 0;
    for number in 0..1100 {
        let title = number.to_string();
        let (_, update) = edit(&mut bob, |sheet| sheet.edit(a, |c| c.title = title));
        refused += usize::from(ann.receive(&update).is_err());
    }
    assert_eq!(refused, 100);
    ann.receive(&bob.state()).unwrap();
    assert!(!ann.is_waiting());
    assert_eq!(ann.document(), bob.document());
}

/// What waits is not tried again and again, or a few bytes would make every
/// other update slow.
#[test]
fn updates_that_wait_for_nothing_real_do_not_slow_others_down() {
    let topics = (0..1000).map(|number| TopicTree::new(number.to_string()));
    let sheet = Sheet::from_tree("Large", TopicTree::new("root").with(topics));
    let [mut ann, mut bob] = people(&Document::from_sheet(sheet));
    let root = ann.document().sheets[0].root;
    let mut time = |title: &str| {
        let (_, update) = edit(&mut bob, |s| s.edit(root, |c| c.title = title.into()));
        let start = std::time::Instant::now();
        assert_eq!(ann.receive(&update).unwrap(), Received::Merged);
        let time = start.elapsed();
        for client in 0..250_u8 {
            // Deletes change 5 of a client that nobody knows. The second
            // number of each pair says how many follow.
            let deletion = [0, 1, 0x80 | client & 0x7f, 1 + (client >> 7), 1, 5, 1];
            assert_eq!(ann.receive(&deletion).unwrap(), Received::Waiting);
        }
        time
    };
    let alone = time("one");
    let together = time("two").min(time("three"));
    assert!(together < alone * 10, "{alone:?} {together:?}");
}

#[test]
fn documents_with_too_many_parts_are_refused() {
    let [mut ann] = people(&map());
    let state = ann.state();
    let id = find(sheet(&ann), "a");
    let labels = vec![String::new(); 100_000];
    let change = |document: &mut Document| {
        let sheet = &mut document.sheets[0];
        sheet.edit(id, |content| content.labels = labels.clone());
        sheet.edit(sheet.root, |content| content.labels = labels.clone());
    };
    assert!(ann.change(change).is_err());
    assert_eq!(ann.state(), state);
    let id = sheet(&ann).id;
    let marks = (0..200_000).map(|key| (format!("line/{id}/{key}:gone-1"), Some("true")));
    let update = forge(&ann, &marks.collect::<Vec<_>>());
    assert_refused(&mut ann, &update, "too many lines");
    assert_works(&mut ann);
}

/// Changes, removes and repeats bytes of real updates.
#[test]
fn damaged_updates_never_break_the_document() {
    let mut document = full_document();
    document.sheets.truncate(3);
    let files = Store::default();
    let mut bob = Shared::new_with(&document, Box::new(files.clone()), 1).unwrap();
    let mut ann = Shared::open_with(&bob.state(), Box::new(files.clone()), 2).unwrap();
    let mut updates = Vec::new();
    let [a, b] = ["a", "b"].map(|title| find(sheet(&bob), title));
    for step in 0..6 {
        let (_, update) = edit(&mut bob, |sheet| match step {
            0 => _ = sheet.move_to(a, b, 0),
            1 => sheet.edit(a, |c| c.note = "some text".into()),
            2 => sheet.edit(a, |c| c.note = "more text".into()),
            3 => _ = sheet.append(a, TopicTree::new("new")),
            4 => sheet.edit(a, |c| c.labels.push("label".into())),
            _ => _ = sheet.remove(b),
        });
        updates.push(update);
        updates.extend(bob.undo().unwrap());
        updates.extend(bob.redo().unwrap());
    }
    let count = std::env::var("CYBERMIND_SYNC_DAMAGED").ok();
    let count = count.and_then(|count| count.parse().ok()).unwrap_or(600);
    let mut random = Random::new(9);
    let mut below = |count: usize| (random.number() % count.max(1) as u64) as usize;
    let (mut merged, mut refused) = (0, 0);
    for round in 0..count {
        let mut update = updates[below(updates.len())].clone();
        for _ in 0..=below(3) {
            let at = below(update.len());
            match below(5) {
                0 => update[at] = below(256) as u8,
                1 => update[at] ^= 1 << below(8),
                2 => _ = update.remove(at),
                3 => update.insert(at, below(256) as u8),
                _ => {
                    let other = &updates[below(updates.len())];
                    let end = other.len().min(at + below(20));
                    let part = other[at.min(end)..end].to_vec();
                    update.splice(at..at, part);
                }
            }
        }
        match ann.receive(&update) {
            Ok(_) => merged += 1,
            Err(_) => refused += 1,
        }
        for sheet in &ann.document().sheets {
            sheet.validate().unwrap();
        }
        // What waits may take up all the room.
        if round % 50 == 49 {
            let state = ann.state();
            let seed = 100 + round as u64;
            let same = Shared::open_with(&state, Box::new(files.clone()), seed).unwrap();
            assert_eq!(same.document(), ann.document());
            ann = same;
        }
    }
    assert!(
        merged > count / 50 && refused > count / 4,
        "{merged} {refused}"
    );
    assert_works(&mut ann);
}
