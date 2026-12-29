//! Several people change a document in every way the editor can, while updates
//! arrive late, in any order and more than once. In the end all must have the
//! same valid document.
//!
//! The rounds are the same in every run. A failure names its seed:
//! - `CYBERMIND_SYNC_SEED=17` runs only that one.
//! - `CYBERMIND_SYNC_SECONDS=600` goes on with new seeds for ten minutes.

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use common::*;
use cybermind_core::diagram::{
    Align, Fragment, Kind, Message, Part, Row, Side, Slot, step as sequence_step,
};
use cybermind_core::ids::Random;
use cybermind_core::*;
use cybermind_sync::{Files, Shared};

const ROUNDS: u64 = 30;
const STEPS: usize = 60;

struct Dice(Random);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        (self.0.number() % count.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> Option<T> {
        all.get(self.below(all.len())).copied()
    }

    fn text(&mut self) -> String {
        let words = [
            "one", "two", "ä", "🚀", "", " ", "\n", "\"", "x/y:z", "$x^2$",
        ];
        let count = self.below(4);
        (0..count).map(|_| words[self.below(words.len())]).collect()
    }

    fn position(&mut self) -> (f32, f32) {
        (self.below(1000) as f32 / 3., self.below(1000) as f32 * -0.1)
    }

    fn tree(&mut self, depth: usize) -> TopicTree {
        let mut tree = TopicTree::new(self.text());
        if depth > 0 {
            tree.children = (0..self.below(4)).map(|_| self.tree(depth - 1)).collect();
        }
        tree
    }
}

/// One thing that someone does in the editor.
fn change_document(document: &mut Document, dice: &mut Dice) {
    let index = dice.below(document.sheets.len());
    match dice.below(60) {
        0 => {
            let kind = dice.pick(&Kind::ALL).unwrap();
            document.sheets.insert(index, full_diagram(kind));
        }
        1 => document.sheets.push(Sheet::from_tree("New", dice.tree(2))),
        2 if document.sheets.len() > 1 => {
            document.sheets.remove(index);
        }
        3 => {
            let other = dice.below(document.sheets.len());
            document.sheets.swap(index, other);
        }
        4 => {
            // The same sheet once more.
            let copy = document.sheets[index].clone();
            document.sheets.push(copy);
        }
        5 if document.sheets.len() < 6 && !document.sheets[index].is_sequence() => {
            let topics = document.sheets[index].all();
            document.turn_into_flowchart(index, dice.pick(&topics).unwrap());
        }
        6 => {
            let id = document.sheet_id(index);
            let sheet = &mut document.sheets[dice.below(index + 1)];
            let topic = dice.pick(&sheet.all()).unwrap();
            sheet.edit(topic, |content| {
                content.link = Some(Target::Sheet { sheet: id })
            });
        }
        7 => {
            // As the assistant or Mermaid text do.
            let sheet = &mut document.sheets[index];
            let mut new = Sheet::from_tree("Replaced", dice.tree(3));
            new.id = sheet.id;
            *sheet = new;
        }
        8 => document.original = original("document").filter(|_| dice.chance(50)),
        _ => change_sheet(&mut document.sheets[index], dice),
    }
}

fn change_sheet(sheet: &mut Sheet, dice: &mut Dice) {
    if sheet.is_diagram() && dice.chance(5) {
        return write_diagram(sheet, dice);
    }
    if sheet.is_sequence() && dice.chance(80) {
        return change_sequence(sheet, dice);
    }
    let all = sheet.all();
    let (one, two) = (dice.pick(&all).unwrap(), dice.pick(&all).unwrap());
    let some: Vec<TopicId> = (0..=dice.below(4))
        .filter_map(|_| dice.pick(&all))
        .collect();
    let index = dice.below(sheet.topic(two).children.len() + 1);
    let not_root: Vec<TopicId> = all.iter().copied().filter(|id| *id != sheet.root).collect();
    let action = match sheet.is_sequence() {
        // Its topics are changed elsewhere.
        true => 20 + dice.below(4),
        false => dice.below(24),
    };
    match action {
        0..3 => {
            sheet.insert(two, index, dice.tree(2));
        }
        3..9 => {
            sheet.move_to(one, two, index);
        }
        9 => {
            sheet.remove(one);
        }
        10 => {
            sheet.remove_single(one);
        }
        11 => {
            let content = Content::titled(dice.text());
            sheet.insert_parent(one, content);
        }
        12 => sheet.sort_children(one),
        13 => sheet.collapse_to_level(Some(dice.below(3))),
        14 => {
            let trees = sheet.topmost(&some).into_iter().map(|id| sheet.tree(id));
            let trees: Vec<_> = trees.filter(|tree| tree.count() < 30).collect();
            let mut lines = sheet.relationships.clone();
            lines.truncate(10);
            sheet.paste(two, trees, &lines);
        }
        15 => {
            sheet.link_topics(one, two);
        }
        16 => change_line(sheet, dice),
        17 | 18 if sheet.is_diagram() => change_shapes(sheet, &not_root, dice),
        17 => {
            sheet.move_floating(one, dice.position());
        }
        18 | 19 if !sheet.is_diagram() => change_ranges(sheet, &some, one, dice),
        20 => change_look(sheet, dice),
        _ => {
            let linked = two;
            sheet.edit(one, |content| {
                let part = content.part;
                change_content(content, linked, dice);
                content.part = part;
            });
        }
    }
}

/// As the assistant does: some shapes stay, and the kind may be another one.
fn write_diagram(sheet: &mut Sheet, dice: &mut Dice) {
    let mut shapes = sheet.all();
    shapes.retain(|id| *id != sheet.root && sheet.part(*id).is_none());
    let mut name = || dice.pick(&shapes).map_or(1, |id| id.0);
    let [a, b, c] = [name(), name(), name()];
    let text = match dice.below(3) {
        0 => mermaid::text(sheet),
        1 => format!("flowchart TD\nsubgraph n{a}\nn{b}\nend\nn{b} --> n{c}"),
        _ => format!(
            "sequenceDiagram\nparticipant n{a}\nactor n{b}\nn{a}->>+n{b}: hi\nloop again\n\
             n{b}-->>-n{a}: ho\nend\nNote over n{a},n{c}: all"
        ),
    };
    // Not every title can be written and read again.
    if let Ok(chart) = mermaid::Chart::read(&text) {
        chart.apply(sheet);
    }
}

fn change_sequence(sheet: &mut Sheet, dice: &mut Dice) {
    let (steps, people) = (sheet.steps(), sheet.participants());
    let slot = dice.pick(&sheet.slots(&[])).unwrap();
    let (Some(from), Some(to)) = (dice.pick(&people), dice.pick(&people)) else {
        sheet.append(sheet.root, TopicTree::new("someone"));
        return;
    };
    let some: Vec<TopicId> = (0..=dice.below(3))
        .filter_map(|_| dice.pick(&steps))
        .collect();
    let one = some.first().copied().unwrap_or(from);
    let forward = dice.chance(50);
    match dice.below(20) {
        0 => {
            let slot = Slot {
                parent: sheet.root,
                before: forward.then_some(to),
            };
            match dice.chance(50) {
                true => _ = sheet.insert_at(slot, TopicTree::new(dice.text())),
                false => _ = sheet.move_into(&[from], slot),
            }
        }
        1 => _ = sheet.remove(from),
        2 => _ = sheet.remove_all(&some),
        3 => _ = sheet.remove_single(one),
        4..8 => {
            if let Some(slot) = dice.pick(&sheet.slots(&some)) {
                sheet.move_into(&some, slot);
            }
        }
        8 => _ = sheet.nudge_steps(&some, forward),
        9 => _ = sheet.nudge_aside(one, forward),
        10 => _ = sheet.enclose(&some, dice.pick(&Fragment::ALL).unwrap()),
        11 => _ = sheet.add_branch(one),
        12 | 13 => {
            if let Some(part) = sheet.part(one) {
                sheet.set_part(one, other_part(part, from, to, dice));
            }
        }
        14 | 15 => {
            let kind = Message::Call;
            let part = Part::Message { kind, from, to };
            sheet.insert_at(slot, sequence_step(&dice.text(), part));
        }
        16 => {
            let side = Side::Over;
            let part = Part::Note { side, from, to };
            sheet.insert_at(slot, sequence_step(&dice.text(), part));
        }
        17 => {
            let who = from;
            let start = sheet.insert_at(slot, sequence_step("", Part::Activate { who }));
            if forward {
                let end = sequence_step("", Part::Deactivate { who });
                sheet.insert_at(sheet.slot_after(start), end);
            }
        }
        18 => {
            let whole = sheet.without_halves(&some);
            let mut copied = whole.topmost(&some);
            copied.retain(|id| whole.part(*id) != Some(Part::Branch));
            let trees = copied.iter().map(|id| whole.tree(*id)).collect();
            _ = sheet.paste_steps(trees, whole.others_needed(&copied), Some(one));
        }
        _ => {
            // Two of these are too deep.
            let kind = Fragment::Loop;
            let nest =
                |inner: TopicTree, _| sequence_step("nest", Part::Fragment { kind }).with([inner]);
            let inner = sequence_step("nest", Part::Fragment { kind });
            _ = sheet.paste_steps(vec![(0..60).fold(inner, nest)], vec![], Some(one));
        }
    }
}

/// Another step of the same sort.
fn other_part(part: Part, from: TopicId, to: TopicId, dice: &mut Dice) -> Part {
    match part {
        Part::Message { from, .. } if dice.chance(30) => Part::Message {
            kind: dice.pick(&Message::ALL).unwrap(),
            from,
            to,
        },
        Part::Message { kind, .. } => Part::Message { kind, from, to },
        Part::Note { .. } => Part::Note {
            side: dice.pick(&Side::ALL).unwrap(),
            from,
            to,
        },
        Part::Fragment { .. } => Part::Fragment {
            kind: dice.pick(&Fragment::ALL).unwrap(),
        },
        part => part.with(|_| Some(from)).unwrap(),
    }
}

fn change_line(sheet: &mut Sheet, dice: &mut Dice) {
    let mut shapes = sheet.all();
    shapes.retain(|id| !sheet.is_diagram() || *id != sheet.root);
    let (Some(from), Some(to)) = (dice.pick(&shapes), dice.pick(&shapes)) else {
        return;
    };
    let index = dice.below(sheet.relationships.len());
    let Some(line) = sheet
        .relationships
        .get_mut(index)
        .filter(|_| dice.chance(70))
    else {
        match sheet.is_diagram() {
            true => _ = sheet.connect(from, to),
            false => _ = sheet.relate(from, to),
        }
        return;
    };
    match dice.below(7) {
        0 => line.title = dice.text(),
        1 => line.style.line = LineKind::Dashed,
        2 => line.style = Connector::default(),
        3 => line.start = dice.text(),
        4 => (line.from, line.to) = (line.to, line.from),
        5 => line.from = from,
        _ => _ = sheet.relationships.remove(index),
    }
}

fn change_shapes(sheet: &mut Sheet, shapes: &[TopicId], dice: &mut Dice) {
    let some: Vec<TopicId> = (0..3).filter_map(|_| dice.pick(shapes)).collect();
    let layout = Layout::compute(sheet, sheet.look(), None);
    match dice.below(4) {
        0 => _ = sheet.group(&some, Shape::Lane),
        1 => sheet.shift(&some, dice.position(), &layout),
        2 => sheet.align(&some, Align::Across, &layout),
        _ => sheet.tidy(),
    }
}

fn change_ranges(sheet: &mut Sheet, some: &[TopicId], one: TopicId, dice: &mut Dice) {
    let topic = sheet.topic_mut(one).unwrap();
    match dice.below(4) {
        0 if !topic.boundaries.is_empty() => {
            let index = dice.below(topic.boundaries.len());
            topic.boundaries.remove(index);
        }
        1 if !topic.boundaries.is_empty() => topic.boundaries[0].title = dice.text(),
        2 => _ = sheet.add_summary(some, &dice.text()),
        3 => {
            let children = sheet.topic(one).children.clone();
            let ends = [dice.pick(&children), dice.pick(&children)];
            let ends: Vec<TopicId> = ends.into_iter().flatten().collect();
            sheet.add_boundary(&ends);
            sheet.add_summary(&ends[..ends.len().min(1)], "sum");
        }
        _ => _ = sheet.add_boundary(some),
    }
}

fn change_look(sheet: &mut Sheet, dice: &mut Dice) {
    match dice.below(6) {
        0 => sheet.title = dice.text(),
        1 => sheet.theme = "ocean".to_owned(),
        2 => sheet.own_theme = Some(std::sync::Arc::new(sheet.look().customized())),
        3 => sheet.own_theme = None,
        4 => sheet.structure = dice.pick(&Structure::ALL).unwrap(),
        _ => {
            if let Some(diagram) = &mut sheet.diagram {
                // Sequences are made of other things.
                let kind = dice.pick(&Kind::ALL).unwrap();
                if diagram.kind != Kind::Sequence && kind != Kind::Sequence {
                    diagram.kind = kind;
                }
                diagram.numbered = dice.chance(50);
                diagram.direction = dice.pick(&Direction::ALL).unwrap();
            }
        }
    }
}

fn change_content(content: &mut Content, linked: TopicId, dice: &mut Dice) {
    let on = dice.chance(60);
    let text = dice.text();
    match dice.below(16) {
        0 | 1 => content.title = text,
        2 | 3 => {
            let ends = content.note.char_indices().map(|(at, _)| at);
            let ends: Vec<usize> = ends.collect();
            let at = dice.pick(&ends).unwrap_or(0);
            match on {
                true => content.note.insert_str(at, &text),
                false => content.note.truncate(at),
            }
        }
        4 => content
            .labels
            .insert(dice.below(content.labels.len() + 1), text),
        5 if !content.labels.is_empty() => _ = content.labels.pop(),
        6 => content.markers.stickers.push("🎉".to_owned()),
        7 => content.callouts.push(Callout {
            title: text,
            original: original("callout").filter(|_| on),
        }),
        8 => content.rows.push(Row::parse(Kind::Entity, "int id PK")),
        9 if !content.rows.is_empty() => {
            let count = content.rows.len();
            content.rows.swap(dice.below(count), dice.below(count));
            content.rows[0].comment = text;
        }
        10 => content.set_due(
            on.then(|| Date::new(2026, 5, 1 + dice.below(20) as u32))
                .flatten(),
        ),
        11 => content.image = on.then(|| picture(dice.below(4) as u8)),
        12 => content.markers.task = on.then_some(false),
        13 => content.style.fill = on.then(|| Color::hex(dice.below(1 << 24) as u32)),
        14 => *content = full_content(linked),
        _ => *content = Content::titled(text),
    }
}

/// Someone's copy, and the updates that they have not received.
struct Person {
    shared: Shared,
    mail: Vec<Vec<u8>>,
    /// What they have of the pictures and files.
    files: Store,
}

impl Person {
    fn join(state: &[u8], seed: u64) -> Person {
        let files = Store::default();
        let shared = Shared::open_with(state, Box::new(files.clone()), seed).unwrap();
        Person {
            shared,
            mail: Vec::new(),
            files,
        }
    }
}

/// Someone gets the files that they miss. Everyone together has them all.
fn fetch_files(people: &mut [Person], who: usize) {
    let missing = people[who].shared.missing_files().clone();
    for digest in missing {
        let found = people.iter().find_map(|person| person.files.get(digest));
        let found = found.expect("nobody has a file");
        people[who].files.0.borrow_mut().insert(digest, found);
    }
    people[who].shared.refresh_files().unwrap();
    assert!(people[who].shared.missing_files().is_empty());
}

fn step(people: &mut [Person], dice: &mut Dice) {
    let who = dice.below(people.len());
    if dice.chance(5) {
        fetch_files(people, who);
    }
    let person = &mut people[who];
    let sent = match dice.below(20) {
        0..9 => {
            // A file that is put in again is there everywhere.
            let has_files = person.shared.missing_files().is_empty();
            let mut meant = None;
            let changed = person.shared.change(|document| {
                change_document(document, dice);
                meant = Some(document.clone());
            });
            let update = changed.unwrap().1;
            check_meant(&meant.unwrap(), person.shared.document(), has_files);
            update
        }
        9 => {
            let edit = |document: &mut Document| {
                let sheet = &mut document.sheets[0];
                sheet.edit(sheet.root, |content| content.title.push('x'));
            };
            person.shared.change_merged("title", edit).unwrap().1
        }
        10 | 11 => person.shared.undo().unwrap(),
        12 => person.shared.redo().unwrap(),
        13 if dice.chance(20) && !person.shared.is_waiting() => {
            // The app was closed and opened again.
            let state = person.shared.state();
            let seed = dice.0.number();
            let files = Box::new(person.files.clone());
            person.shared = Shared::open_with(&state, files, seed).unwrap();
            None
        }
        _ => {
            if !person.mail.is_empty() {
                let index = dice.below(person.mail.len());
                let update = person.mail[index].clone();
                // Sometimes it arrives again later.
                if dice.chance(80) {
                    person.mail.swap_remove(index);
                }
                person.shared.receive(&update).unwrap();
            }
            None
        }
    };
    if let Some(update) = sent {
        for (index, person) in people.iter_mut().enumerate() {
            if index != who {
                person.mail.push(update.clone());
            }
        }
    }
}

/// The author sees what they did. Only something that was hidden because of
/// the changes of others may appear with it.
fn check_meant(meant: &Document, shown: &Document, has_files: bool) {
    assert_eq!(meant.sheets.len(), shown.sheets.len());
    for (meant, shown) in meant.sheets.iter().zip(&shown.sheets) {
        assert_eq!((meant.root, &meant.floating), (shown.root, &shown.floating));
        let ids = |sheet: &Sheet| sheet.topics.keys().copied().collect::<BTreeSet<_>>();
        let different: Vec<_> = ids(meant)
            .symmetric_difference(&ids(shown))
            .copied()
            .collect();
        assert!(different.is_empty(), "{different:?} are only on one side");
        for (meant, shown) in meant.topics.values().zip(shown.topics.values()) {
            assert_eq!(meant.children, shown.children);
            let covers = |topic: &Topic| -> Vec<_> {
                let all = topic.summaries.iter();
                all.map(|s| (s.first, s.last, s.topic)).collect()
            };
            assert_eq!(covers(meant), covers(shown));
            assert!(!has_files || meant.summaries == shown.summaries);
            assert!(!has_files || meant.content == shown.content);
            assert_eq!(meant.position, shown.position);
        }
        assert!(
            !has_files
                || meant
                    .relationships
                    .iter()
                    .all(|line| shown.relationships.contains(line))
        );
    }
}

fn round(seed: u64) {
    println!("CYBERMIND_SYNC_SEED={seed}");
    let mut dice = Dice(Random::new(seed));
    let document = match dice.below(6) {
        0 => full_document(),
        1 => Document::from_sheet(full_diagram(dice.pick(&Kind::ALL).unwrap())),
        2 => Document::from_sheet(full_map()),
        3 | 4 => Document::from_sheet(full_diagram(Kind::Sequence)),
        _ => map(),
    };
    let files = Store::default();
    let first = Shared::new_with(&document, Box::new(files.clone()), dice.0.number()).unwrap();
    let state = first.state();
    let mut people = vec![Person {
        shared: first,
        mail: Vec::new(),
        files,
    }];
    for _ in 0..1 + dice.below(4) {
        people.push(Person::join(&state, dice.0.number()));
    }
    for _ in 0..STEPS {
        step(&mut people, &mut dice);
    }
    meet_all(&mut people, &mut dice);
    let state = people[0].shared.state();
    people.push(Person::join(&state, dice.0.number()));
    check_undo(&mut people, &mut dice);
    meet_all(&mut people, &mut dice);
}

/// Everyone gets everything, and has the same valid document.
fn meet_all(people: &mut [Person], dice: &mut Dice) {
    for who in 0..people.len() {
        let person = &mut people[who];
        while !person.mail.is_empty() {
            let index = dice.below(person.mail.len());
            let update = person.mail.swap_remove(index);
            person.shared.receive(&update).unwrap();
        }
        assert!(!person.shared.is_waiting());
        fetch_files(people, who);
    }
    let same = people[0].shared.document();
    same.sheets
        .iter()
        .for_each(|sheet| sheet.validate().unwrap());
    for person in &people[1..] {
        assert_eq!(person.shared.document(), same);
    }
}

/// The last person renames a topic. Whatever others do after that, undoing it
/// changes nothing but this title.
fn check_undo(people: &mut [Person], dice: &mut Dice) {
    let last = people.len() - 1;
    for _ in 0..3 {
        let edit = |document: &mut Document| change_document(document, dice);
        let update = people[last].shared.change(edit).unwrap().1;
        for person in people.iter_mut() {
            person.mail.extend(update.clone());
        }
    }
    let topics = people[last].shared.document().sheets[0].all();
    let topic = dice.pick(&topics).unwrap();
    let title = |document: &Document, sheet: u64| {
        let sheet = &document.sheets[document.sheet_with_id(sheet)?];
        Some(sheet.get(topic)?.content.title.clone())
    };
    let sheet = people[last].shared.document().sheets[0].id;
    let old = title(people[last].shared.document(), sheet).unwrap();
    let rename = |document: &mut Document| {
        document.sheets[0].edit(topic, |content| content.title = "renamed".into());
    };
    let update = people[last].shared.change(rename).unwrap().1.unwrap();
    people.iter_mut().for_each(|p| p.mail.push(update.clone()));
    // Nobody else may have the files that the last one added.
    let files = people[last].files.0.borrow().clone();
    people[0].files.0.borrow_mut().extend(files);
    for _ in 0..STEPS / 4 {
        step(&mut people[..last], dice);
    }
    // They all know everything, so the last one can learn it from anyone.
    meet_all(&mut people[..last], dice);
    let state = people[0].shared.state();
    let person = &mut people[last];
    person.shared.receive(&state).unwrap();
    let mut expected = person.shared.document().clone();
    if title(&expected, sheet).as_deref() != Some("renamed") {
        return;
    }
    let update = person.shared.undo().unwrap();
    let index = expected.sheet_with_id(sheet).unwrap();
    expected.sheets[index].edit(topic, |content| content.title = old);
    assert_eq!(person.shared.document(), &expected);
    person.mail.clear();
    for person in people.iter_mut() {
        person.mail.extend(update.clone());
    }
}

fn setting(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn everyone_ends_up_with_the_same_valid_document() {
    if let Some(seed) = setting("CYBERMIND_SYNC_SEED") {
        return round(seed);
    }
    (0..ROUNDS).for_each(round);
    let more = Duration::from_secs(setting("CYBERMIND_SYNC_SECONDS").unwrap_or(0));
    let start = Instant::now();
    let mut seed = ROUNDS;
    while start.elapsed() < more {
        round(seed);
        seed += 1;
    }
    eprintln!("{seed} rounds");
}

/// Moves alone never make a topic disappear, however they cross.
#[test]
fn topics_survive_all_moves() {
    for seed in 0..60 {
        let mut dice = Dice(Random::new(seed));
        let mut people = people::<4>(&map());
        let mut made = sheet(&people[0]).topics.len();
        for step in 0..40 {
            let person = &mut people[dice.below(4)];
            let all = sheet(person).all();
            let (one, two) = (dice.pick(&all).unwrap(), dice.pick(&all).unwrap());
            let position = dice.position();
            let action = dice.below(8);
            made += usize::from(action == 0);
            let changed = person.change(|document| match action {
                0 => _ = document.sheets[0].append(one, TopicTree::new("new")),
                1 => _ = document.sheets[0].move_floating(one, position),
                index => _ = document.sheets[0].move_to(one, two, index),
            });
            changed.unwrap();
            if step % 13 == 12 {
                meet(&mut people);
            }
        }
        meet(&mut people);
        assert_eq!(sheet(&people[0]).topics.len(), made, "seed {seed}");
    }
}
