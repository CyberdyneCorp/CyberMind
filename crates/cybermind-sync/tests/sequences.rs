//! What becomes of a sequence diagram that several people change at the same
//! moment.

mod common;

use common::*;
use cybermind_core::diagram::{Fragment, Kind, Message, Part, Side, Slot, step};
use cybermind_core::ids::Random;
use cybermind_core::*;
use cybermind_sync::Shared;

fn read(text: &str) -> Document {
    let chart = mermaid::Chart::read(&format!("sequenceDiagram\n{text}")).unwrap();
    Document::from_sheet(chart.into_sheet("Sequence"))
}

/// Every step from top to bottom: `[` and `]` are the ends of activations, and
/// what is in a fragment is in brackets.
fn steps(sheet: &Sheet, parent: TopicId) -> String {
    let all = sheet.topic(parent).children.iter();
    let all = all.filter_map(|id| Some((*id, sheet.part(*id)?)));
    let name = |(id, part)| match part {
        Part::Activate { .. } => "[".to_owned(),
        Part::Deactivate { .. } => "]".to_owned(),
        Part::Fragment { .. } => format!("{}({})", sheet.content(id).title, steps(sheet, id)),
        _ => sheet.content(id).title.clone(),
    };
    all.map(name).collect::<Vec<_>>().join(" ")
}

fn shown(person: &Shared) -> String {
    steps(sheet(person), sheet(person).root)
}

/// Two people change the same sequence, and four have the result: those two,
/// and others who get the updates in both orders.
fn at_once(
    document: &Document,
    first: impl FnOnce(&mut Sheet),
    second: impl FnOnce(&mut Sheet),
) -> [Shared; 4] {
    let mut people = people::<4>(document);
    let (_, one) = edit(&mut people[0], first);
    let (_, two) = edit(&mut people[1], second);
    for (person, updates) in people.iter_mut().zip([
        vec![&two],
        vec![&one],
        vec![&one, &two],
        vec![&two, &one, &two],
    ]) {
        for update in updates {
            person.receive(update).unwrap();
        }
    }
    check(&people);
    people
}

/// Everyone has the same sound sequence.
fn check(people: &[Shared]) {
    for person in people {
        sheet(person).validate().unwrap();
        assert_eq!(person.document(), people[0].document());
    }
}

/// Sends an update of the first person to the others.
fn send(people: &mut [Shared], update: Option<Vec<u8>>) {
    let update = update.expect("nothing changed");
    for person in &mut people[1..] {
        person.receive(&update).unwrap();
    }
    check(people);
}

fn undo(people: &mut [Shared]) {
    let update = people[0].undo().unwrap();
    send(people, update);
}

fn before(sheet: &Sheet, title: &str) -> Slot {
    let next = find(sheet, title);
    Slot {
        parent: sheet.topic(next).parent.unwrap(),
        before: Some(next),
    }
}

/// The end of a fragment.
fn within(sheet: &Sheet, title: &str) -> Slot {
    Slot {
        parent: find(sheet, title),
        before: None,
    }
}

fn message(from: TopicId, to: TopicId) -> Part {
    let kind = Message::Call;
    Part::Message { kind, from, to }
}

fn move_step(sheet: &mut Sheet, id: TopicId, slot: Slot) {
    assert!(sheet.move_into(&[id], slot));
}

/// The first start of an activation and its end.
fn activation(document: &Document) -> (TopicId, TopicId) {
    document.sheets[0].activations()[0]
}

const CALLS: &str = "A->>B: 1\nactivate B\nA->>B: 2\ndeactivate B\nA->>B: 3";

#[test]
fn different_fields_of_one_message_are_both_kept() {
    let document = read("A->>B: 1\nA->>C: 2");
    let [a, c] = ["A", "C"].map(|title| find(&document.sheets[0], title));
    let one = find(&document.sheets[0], "1");
    let change = |sheet: &mut Sheet, change: &dyn Fn(&mut Message, &mut TopicId)| {
        let Some(Part::Message {
            mut kind,
            from,
            mut to,
        }) = sheet.part(one)
        else {
            panic!()
        };
        change(&mut kind, &mut to);
        assert!(sheet.set_part(one, Part::Message { kind, from, to }));
    };
    let people = at_once(
        &document,
        |sheet| change(sheet, &|kind, _| *kind = Message::Lost),
        |sheet| change(sheet, &|_, to| *to = c),
    );
    let (kind, from, to) = (Message::Lost, a, c);
    let expected = Part::Message { kind, from, to };
    assert_eq!(sheet(&people[0]).part(one), Some(expected));
}

#[test]
fn steps_of_a_deleted_participant_come_back_with_it() {
    let document = read("A->>B: 1\nA->>C: 2");
    let [a, b, c] = ["A", "B", "C"].map(|title| find(&document.sheets[0], title));
    let side = Side::Over;
    let note = |from, to| Part::Note { side, from, to };
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove(b)),
        |sheet| {
            for (title, part) in [
                ("call", message(c, b)),
                ("to b", note(b, b)),
                ("across", note(a, b)),
                ("activate", Part::Activate { who: b }),
            ] {
                sheet.insert_at(sheet.last_slot(), step(title, part));
            }
        },
    );
    assert_eq!(shown(&people[0]), "2 across");
    let across = find(sheet(&people[0]), "across");
    assert_eq!(sheet(&people[0]).part(across), Some(note(a, a)));

    // What others do meanwhile does not get lost either.
    let (_, update) = edit(&mut people[1], |sheet| {
        sheet.edit(across, |content| content.title = "note".into());
    });
    people[0].receive(&update).unwrap();
    undo(&mut people[..2]);
    assert_eq!(shown(&people[0]), "1 2 call to b note [");
    assert_eq!(sheet(&people[0]).part(across), Some(note(a, b)));
}

#[test]
fn an_activation_goes_with_the_end_that_is_deleted() {
    let document = read(CALLS);
    let (start, end) = activation(&document);
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove(start)),
        |sheet| move_step(sheet, end, sheet.last_slot()),
    );
    assert_eq!(shown(&people[0]), "1 2 3");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 [ 2 3 ]");
}

#[test]
fn an_activation_can_lose_an_end_with_a_fragment() {
    let document = read(&format!("{CALLS}\nloop l\nA->>B: 4\nend"));
    let (start, end) = activation(&document);
    let l = find(&document.sheets[0], "l");
    // The start alone goes on to the end of the sequence.
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove(l)),
        |sheet| move_step(sheet, end, within(sheet, "l")),
    );
    assert_eq!(shown(&people[0]), "1 [ 2 3");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 [ 2 3 l(4 ])");

    // The end alone is not shown.
    let document = read("loop l\nA->>B: 4\nend\nactivate B\nA->>B: 1\ndeactivate B\nA->>B: 2");
    let (start_of_other, _) = activation(&document);
    assert_ne!(start, start_of_other);
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove(find(sheet, "l"))),
        |sheet| move_step(sheet, start_of_other, before(sheet, "4")),
    );
    assert_eq!(shown(&people[0]), "1 2");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "l([ 4) 1 ] 2");
}

#[test]
fn ends_of_an_activation_that_cross_change_places() {
    let document = read("A->>B: 1\nactivate B\nA->>B: 2\nA->>B: 3\ndeactivate B\nA->>B: 4");
    let (start, end) = activation(&document);
    let mut people = at_once(
        &document,
        |sheet| {
            let slot = Slot {
                parent: sheet.root,
                before: Some(end),
            };
            move_step(sheet, start, slot);
        },
        |sheet| move_step(sheet, end, before(sheet, "2")),
    );
    assert_eq!(shown(&people[0]), "1 [ 2 3 ] 4");
    assert_eq!(sheet(&people[0]).activations(), [(end, start)]);
    let (first, last) = sheet(&people[0]).activations()[0];
    // An activation that crosses it does not turn it around for its author.
    let who = find(&document.sheets[0], "B");
    let update = edit(&mut people[0], |sheet| {
        let start = sheet.slot_after(end);
        sheet.insert_at(start, step("", Part::Activate { who }));
        sheet.insert_at(before(sheet, "4"), step("", Part::Deactivate { who }));
    });
    send(&mut people, Some(update.1));
    assert_eq!(shown(&people[0]), "1 [ [ 2 3 ] ] 4");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 [ 2 3 ] 4");
    // The next change does what its author sees.
    let update = edit(&mut people[0], |sheet| {
        move_step(sheet, first, sheet.last_slot());
    });
    send(&mut people, Some(update.1));
    assert_eq!(shown(&people[0]), "1 2 3 [ 4 ]");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 [ 2 3 ] 4");
    assert_eq!(sheet(&people[0]).activations(), [(first, last)]);
}

#[test]
fn a_hidden_end_does_not_end_what_someone_begins_later() {
    let document = read("loop l\nA->>B: 4\nend\nactivate B\nA->>B: 1\ndeactivate B\nA->>B: 2");
    let (start, _) = activation(&document);
    let b = find(&document.sheets[0], "B");
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove(find(sheet, "l"))),
        |sheet| move_step(sheet, start, before(sheet, "4")),
    );
    assert_eq!(shown(&people[0]), "1 2");
    let update = edit(&mut people[0], |sheet| {
        sheet.insert_at(before(sheet, "1"), step("", Part::Activate { who: b }));
    });
    send(&mut people, Some(update.1));
    assert_eq!(shown(&people[0]), "[ 1 2");
    // Both steps taken back, everything is as it was.
    undo(&mut people);
    undo(&mut people);
    assert_eq!(shown(&people[0]), "l([ 4) 1 ] 2");
}

#[test]
fn branches_need_an_alternative() {
    let document = read("alt a\nA->>B: 1\nelse b\nA->>B: 2\nend\nA->>B: 3");
    let [a, b] = ["a", "b"].map(|title| find(&document.sheets[0], title));
    let who = find(&document.sheets[0], "A");
    let kind = |kind| Part::Fragment { kind };
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.set_part(a, kind(Fragment::Loop))),
        |sheet| {
            let new = sheet.add_branch(a).unwrap();
            sheet.edit(new, |content| content.title = "c".into());
            sheet.insert_at(within(sheet, "a"), step("4", Part::Activate { who }));
        },
    );
    assert_eq!(shown(&people[0]), "a(1 2 [) 3");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "a(1 b 2 c [) 3");
    let update = people[0].redo().unwrap();
    send(&mut people, update);
    assert_eq!(shown(&people[0]), "a(1 2 [) 3");
    // Nobody sees the branch, so another kind does not bring it back.
    let update = edit(&mut people[0], |sheet| {
        assert!(sheet.set_part(a, kind(Fragment::Parallel)));
    });
    send(&mut people, Some(update.1));
    assert_eq!(shown(&people[0]), "a(1 2 [) 3");

    // Moved while the fragment goes or moves.
    let mut people = at_once(
        &document,
        |sheet| assert!(sheet.remove_single(a)),
        |sheet| move_step(sheet, b, before(sheet, "1")),
    );
    assert_eq!(shown(&people[0]), "1 2 3");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "a(b 1 2) 3");
    let people = at_once(
        &document,
        |sheet| move_step(sheet, a, sheet.last_slot()),
        |sheet| move_step(sheet, b, before(sheet, "1")),
    );
    assert_eq!(shown(&people[0]), "3 a(b 1 2)");
}

#[test]
fn fragments_that_are_nested_too_deeply_together_continue_at_the_top() {
    let nest = |name: &str| {
        let begin: String = (1..=60).map(|n| format!("loop {name}{n}\n")).collect();
        format!("{begin}A->>B: in {name}\n{}", "end\n".repeat(60))
    };
    let document = read(&format!(
        "{}{}{}A->>B: last",
        nest("x"),
        nest("y"),
        nest("z")
    ));
    let into = |what: &'static str, whose: &'static str| {
        move |sheet: &mut Sheet| {
            let slot = Slot {
                parent: find(sheet, whose),
                before: None,
            };
            move_step(sheet, find(sheet, what), slot);
        }
    };
    let mut people = at_once(&document, into("y1", "x40"), into("z1", "y40"));
    let merged = sheet(&people[0]);
    assert_eq!(merged.topics.len(), document.sheets[0].topics.len());
    // What is too deep comes right after what it was in.
    assert_eq!(merged.depth(find(merged, "z20")), 100);
    let titles = titles(merged, &merged.content(merged.root).title.clone());
    assert_eq!(titles, ["x1", "z21", "A", "B", "last"]);
    // The next change leaves it there, also when there is room again.
    let last = find(merged, "last");
    let update = edit(&mut people[0], |sheet| {
        sheet.edit(last, |content| content.title = "end".into());
    });
    send(&mut people, Some(update.1));
    undo(&mut people);
    undo(&mut people);
    let merged = sheet(&people[0]);
    assert_eq!(
        merged.topic(find(merged, "z21")).parent,
        Some(find(merged, "z20"))
    );
}

#[test]
fn numbers_are_a_detail_of_their_own() {
    let document = read("A->>B: 1");
    let numbered = |sheet: &mut Sheet| sheet.diagram.as_mut().unwrap().numbered = true;
    let mut people = at_once(&document, numbered, |sheet| sheet.title = "new".into());
    assert!(sheet(&people[0]).diagram.unwrap().numbered);
    assert_eq!(sheet(&people[0]).title, "new");
    undo(&mut people);
    assert!(!sheet(&people[0]).diagram.unwrap().numbered);

    // A sheet that is a map by now does not become a diagram again.
    let turn = |sheet: &mut Sheet| {
        sheet.diagram = None;
        for id in sheet.all() {
            sheet.edit(id, |content| content.part = None);
        }
    };
    let people = at_once(&document, turn, numbered);
    assert_eq!(sheet(&people[0]).diagram, None);
}

#[test]
fn a_new_step_is_no_shape_of_another_kind_of_diagram() {
    let document = read("A->>B: 1");
    let [a, b] = ["A", "B"].map(|title| find(&document.sheets[0], title));
    let flowchart = format!("flowchart TD\nn{} --> n{}", a.0, b.0);
    let mut people = at_once(
        &document,
        |sheet| mermaid::Chart::read(&flowchart).unwrap().apply(sheet),
        |sheet| _ = sheet.insert_at(sheet.last_slot(), step("2", message(a, b))),
    );
    let merged = sheet(&people[0]);
    assert_eq!(merged.diagram.unwrap().kind, Kind::Flowchart);
    // Its text is kept, but it is a shape like the others.
    assert!(
        merged
            .topics
            .values()
            .all(|topic| topic.content.part.is_none())
    );
    assert_eq!(merged.relationships.len(), 1);
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 2");
    assert!(sheet(&people[0]).relationships.is_empty());
}

#[test]
fn undo_takes_back_only_ones_own_steps() {
    let document = read(CALLS);
    let mut people = at_once(
        &document,
        |sheet| _ = sheet.enclose(&[find(sheet, "2")], Fragment::Loop).unwrap(),
        |sheet| {
            let slot = before(sheet, "3");
            let [a, b] = ["A", "B"].map(|title| find(sheet, title));
            sheet.insert_at(slot, step("new", message(a, b)));
        },
    );
    assert_eq!(shown(&people[0]), "1 [ (2) ] new 3");
    undo(&mut people);
    assert_eq!(shown(&people[0]), "1 [ 2 ] new 3");
    let update = people[0].redo().unwrap();
    send(&mut people, update);
    assert_eq!(shown(&people[0]), "1 [ (2) ] new 3");
}

/// Moves alone never make a step disappear, however they cross.
#[test]
fn steps_survive_all_moves() {
    let document = Document::from_sheet(full_diagram(Kind::Sequence));
    let made = document.sheets[0].topics.len();
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let mut below = |count: usize| (random.number() % count as u64) as usize;
        let mut people = people::<4>(&document);
        for round in 0..40 {
            let person = &mut people[below(4)];
            let steps = sheet(person).steps();
            let ids = [steps[below(steps.len())], steps[below(steps.len())]];
            let slots = sheet(person).slots(&ids);
            if !slots.is_empty() {
                let slot = slots[below(slots.len())];
                let change = |document: &mut Document| document.sheets[0].move_into(&ids, slot);
                assert!(person.change(change).unwrap().0);
            }
            if round % 13 == 12 {
                meet(&mut people);
            }
        }
        meet(&mut people);
        check(&people);
        assert_eq!(sheet(&people[0]).topics.len(), made, "seed {seed}");
    }
}
