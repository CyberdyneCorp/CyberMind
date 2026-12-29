//! Sequence diagrams: editing, layout, Mermaid and files.

use cybermind_core::diagram::{Fragment, Kind, Message, Part, Side, Slot, step};
use cybermind_core::export::{Format, export};
use cybermind_core::mermaid::{Chart, is_diagram_text, text, text_of};
use cybermind_core::templates::TEMPLATES;
use cybermind_core::{
    Document, History, Layout, Primitive, Rect, Scene, Shape, Sheet, TopicId, TopicTree, tools,
};
use serde_json::json;

const SHOP: &str = "sequenceDiagram
  autonumber
  actor A as Ana
  participant S as Shop
  participant B as Bank
  A->>+S: Order
  S->>S: Check stock
  loop Every card
    alt Valid
      S->>B: Charge
      activate B
      B-->>S: Paid
      deactivate B
    else Expired
      S--xA: Refused
    end
  end
  Note over A,B: All is said
  Note right of B: Quiet
  S-)-A: Later
  break Too late
    A-xS: Hello?
  end
";

fn chart(text: &str) -> Chart {
    Chart::read(text).unwrap_or_else(|error| panic!("{error:#}\n{text}"))
}

fn read(text: &str) -> Sheet {
    let sheet = chart(text).into_sheet("Test");
    sheet.validate().expect("sound");
    sheet
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut all = sheet.shapes().into_iter();
    let found = all.find(|id| sheet.content(*id).title == title);
    found.unwrap_or_else(|| panic!("no {title} in\n{}", outline(sheet)))
}

/// Everything about a sequence but the numbers of its topics.
fn outline(sheet: &Sheet) -> String {
    let title = |id: TopicId| sheet.content(id).title.clone();
    let mut out = String::new();
    for id in sheet.participants() {
        out += &format!("{:?} {:?}\n", sheet.shape_of(id), title(id));
    }
    for id in sheet.steps() {
        let depth = sheet.ancestors(id).len();
        let part = sheet.part(id).unwrap();
        let ends = part.ends().map(|(a, b)| (title(a), title(b)));
        let part = part.with(|_| Some(())).unwrap();
        out += &format!("{:depth$}{part:?} {ends:?} {:?}\n", "", title(id));
    }
    out
}

fn titles(sheet: &Sheet) -> Vec<String> {
    let steps = sheet.steps().into_iter();
    let titles = steps.map(|id| sheet.content(id).title.clone());
    titles.filter(|title| !title.is_empty()).collect()
}

fn check_round_trip(sheet: &Sheet) -> String {
    let written = text(sheet);
    let chart = chart(&written);
    assert!(chart.skipped.is_empty(), "{:?}\n{written}", chart.skipped);
    let again = chart.into_sheet("Test");
    assert_eq!(outline(sheet), outline(&again), "{written}");
    assert_eq!(sheet.diagram, again.diagram);
    written
}

fn layout(sheet: &Sheet) -> Layout {
    Layout::compute(sheet, sheet.look(), None)
}

/// Steps are below each other in their order, nothing covers anything it
/// should not, and frames are around their steps.
fn check_layout(sheet: &Sheet) {
    let layout = layout(sheet);
    let rect = |id: TopicId| layout.nodes[&id].rect;
    let is_bar = |id: TopicId| sheet.shape_of(id) == Shape::Bar;
    let shapes: Vec<TopicId> = sheet
        .shapes()
        .into_iter()
        .filter(|id| !is_bar(*id))
        .collect();
    for (n, a) in shapes.iter().enumerate() {
        for b in &shapes[n + 1..] {
            let (one, two) = (rect(*a), rect(*b));
            if sheet.is_ancestor(*a, *b) {
                let inside = one.inflate(0.5, 0.5);
                let corners = [(two.x, two.y), (two.right(), two.bottom())];
                let holds =
                    corners.map(|(x, y)| inside.contains(cybermind_core::geometry::pt(x, y)));
                assert_eq!(
                    holds,
                    [true, true],
                    "{two:?} not in {one:?}\n{}",
                    text(sheet)
                );
            } else {
                let apart = !one.inflate(-0.5, -0.5).intersects(&two.inflate(-0.5, -0.5));
                assert!(apart, "{one:?} on {two:?}\n{}", text(sheet));
            }
            let both_steps = sheet.part(*a).is_some() && sheet.part(*b).is_some();
            assert!(!both_steps || one.y < two.y, "{one:?} before {two:?}");
        }
    }
    let lines = layout.lifelines(sheet);
    assert!(lines.windows(2).all(|pair| pair[0].x + 60. < pair[1].x));
    for id in shapes {
        if let Some(Part::Note {
            side: Side::Over,
            from,
            to,
        }) = sheet.part(id)
        {
            let note = rect(id);
            for end in [from, to] {
                let x = rect(end).center().x;
                assert!(note.x < x && x < note.right());
            }
        }
    }
    let scene = Scene::build(sheet, sheet.look(), &layout);
    assert!(scene.bounds().w.is_finite());
}

fn part_of(title: &str, part: Part) -> TopicTree {
    step(title, part)
}

fn call(from: TopicId, to: TopicId) -> Part {
    let kind = Message::Call;
    Part::Message { kind, from, to }
}

#[test]
fn a_sequence_is_read_and_written() {
    let sheet = read(SHOP);
    assert_eq!(sheet.diagram.unwrap().kind, Kind::Sequence);
    assert!(sheet.diagram.unwrap().numbered);
    assert_eq!(sheet.shape_of(find(&sheet, "Ana")), Shape::Actor);
    let charge = find(&sheet, "Charge");
    let alt = sheet.topic(charge).parent.unwrap();
    assert_eq!(sheet.fragment(alt), Some(Fragment::Alternative));
    assert_eq!(sheet.content(alt).title, "Valid");
    let around = sheet.topic(alt).parent.unwrap();
    assert_eq!(sheet.fragment(around), Some(Fragment::Loop));
    assert_eq!(sheet.activations().len(), 2);
    check_round_trip(&sheet);
    check_layout(&sheet);
}

#[test]
fn hostile_titles_survive() {
    for title in [
        "a; b # c #59; d",
        "end",
        "wrap: \"quoted\" 'single' `ticks`",
        "-->> <b>&amp;</b> {x} [y] : z",
        "two\nlines",
        "$x^2 < 3$ and 5$",
        "%% no comment",
        "",
        "note over A: b",
        "as x as y",
        "\\ back",
    ] {
        let mut sheet = Sheet::new_diagram("Test", Kind::Sequence);
        let root = sheet.root;
        let a = sheet.append(root, TopicTree::new(title));
        let b = sheet.append(root, TopicTree::new(title));
        sheet.append(root, part_of(title, call(a, b)));
        let kind = Fragment::Alternative;
        let alt = sheet.append(root, part_of(title, Part::Fragment { kind }));
        sheet.append(alt, part_of(title, Part::Branch));
        let side = Side::Over;
        sheet.append(
            alt,
            part_of(
                title,
                Part::Note {
                    side,
                    from: b,
                    to: a,
                },
            ),
        );
        sheet.validate().unwrap();
        check_round_trip(&sheet);
        check_layout(&sheet);
    }
}

#[test]
fn every_way_to_write_things_is_read() {
    let sheet = read(
        "sequenceDiagram;
  %% a comment
  # another one
  PARTICIPANT web app
  Actor Zoë as Z # not this
  web app->>Zoë: a;Zoë-->>web app: b
  loop
  NOTE LEFT OF Zoë: x
  END
  par one
  and two
  end
  opt maybe
  end
  A->>B:
",
    );
    let expected = "Rectangle \"web app\"
Actor \"Z\"
Rectangle \"A\"
Rectangle \"B\"
";
    let outline = outline(&sheet);
    assert!(outline.starts_with(expected), "{outline}");
    assert_eq!(titles(&sheet), ["a", "b", "x", "one", "two", "maybe"]);
    check_round_trip(&sheet);
    let fenced = format!("```mermaid\n{SHOP}```\n");
    assert!(is_diagram_text(&fenced));
    assert_eq!(titles(&read(&fenced)), titles(&read(SHOP)));
}

#[test]
fn what_is_not_understood_is_listed() {
    let chart = chart(
        "sequenceDiagram
  title: Shop
  accDescr {
    many ->> words: x
  }
  autonumber 10 5
  box Aqua Inside
    participant A@{ \"type\": \"database\" } as Base
    participant B
  end
  A<<->>B: both
  A->>()B: central
  create participant C
  B->>C: new
  destroy C
  C-xB: gone
  rect rgb(0, 0, 0)
    critical Must
      A->>B: x
    option Else
      A->>B: y
    end
  end
  par_over All
    A->>B: z
  end
  deactivate B
  links A: {\"x\": \"y\"}
  what is this
",
    );
    let lines: Vec<&str> = chart
        .skipped
        .iter()
        .filter_map(|line| line.strip_prefix("Line ")?.split(':').next())
        .collect();
    let expected = [
        "2", "3", "6", "7", "8", "11", "12", "13", "15", "17", "18", "20", "24", "27", "28", "29",
    ];
    assert_eq!(lines, expected, "{:#?}", chart.skipped);
    let sheet = chart.into_sheet("Test");
    sheet.validate().unwrap();
    assert_eq!(
        titles(&sheet),
        ["both", "central", "new", "gone", "x", "y", "All", "z"]
    );
    assert_eq!(sheet.content(sheet.participants()[0]).title, "Base");
}

#[test]
fn wrong_text_is_refused_with_its_line() {
    let deep = format!("sequenceDiagram\n{}", "loop x\n".repeat(200));
    for (text, line) in [
        ("sequenceDiagram\nloop x\nA->>B: x", "line 2"),
        ("sequenceDiagram\nend", "line 2"),
        ("sequenceDiagram\nloop x\nelse y\nend", "line 3"),
        ("sequenceDiagram\nalt x\nand y\nend", "line 3"),
        ("sequenceDiagram\nnote over A,B,C: x", "line 2"),
        ("sequenceDiagram\nnote over : x", "line 2"),
        (deep.as_str(), "line 102"),
    ] {
        let error = Chart::read(text).expect_err(text);
        assert!(error.to_string().contains(line), "{error:#}");
    }
    let long = format!("sequenceDiagram\n{}", "A->>B: x\n".repeat(30_000));
    Chart::read(&long).expect_err("too large");
    for text in [
        "sequenceDiagram\n->>:",
        "sequenceDiagram\n#",
        "sequenceDiagram\nactivate\nparticipant\nnote\nactor as",
        "sequenceDiagram\nA->>B->>C: x",
        "sequenceDiagram\nparticipant A@{",
        "sequenceDiagram\nétude-->>#é;x",
    ] {
        if let Ok(chart) = Chart::read(text) {
            chart.into_sheet("Test").validate().unwrap();
        }
    }
}

#[test]
fn deleting_a_participant_deletes_its_messages_as_one_step() {
    let mut history = History::new(Document::from_sheet(read(SHOP)));
    let before = history.document().clone();
    let bank = find(&before.sheets[0], "Bank");
    history.change(|document| document.sheets[0].remove(bank));
    let sheet = &history.document().sheets[0];
    sheet.validate().unwrap();
    assert_eq!(
        titles(sheet),
        [
            "Order",
            "Check stock",
            "Every card",
            "Valid",
            "Expired",
            "Refused",
            "All is said",
            "Later",
            "Too late",
            "Hello?"
        ]
    );
    // The note is left at the other participant.
    let ana = find(sheet, "Ana");
    let note = sheet.part(find(sheet, "All is said")).unwrap();
    assert_eq!(note.ends(), Some((ana, ana)));
    check_layout(sheet);
    history.undo();
    assert_eq!(*history.document(), before);
}

#[test]
fn steps_move_through_fragments() {
    let mut sheet =
        read("sequenceDiagram\nA->>B: 1\nalt x\nA->>B: 2\nelse y\nA->>B: 3\nend\nA->>B: 4");
    let one = find(&sheet, "1");
    let order = |sheet: &Sheet| titles(sheet).join(" ");
    let expected = [
        "x 1 2 y 3 4",
        "x 2 1 y 3 4",
        "x 2 y 1 3 4",
        "x 2 y 3 1 4",
        "x 2 y 3 1 4",
        "x 2 y 3 4 1",
    ];
    for expected in expected {
        assert!(sheet.nudge_steps(&[one], true));
        sheet.validate().unwrap();
        assert_eq!(order(&sheet), expected);
        check_layout(&sheet);
    }
    assert!(!sheet.nudge_steps(&[one], true));
    for expected in expected.iter().rev().skip(1) {
        assert!(sheet.nudge_steps(&[one], false));
        assert_eq!(order(&sheet), *expected);
    }
    // Branches stay in their fragment.
    let branch = find(&sheet, "y");
    while sheet.nudge_steps(&[branch], true) {}
    sheet.validate().unwrap();
    let parent = sheet.topic(branch).parent.unwrap();
    assert_eq!(sheet.topic(parent).children.last(), Some(&branch));
    let slot = Slot {
        parent,
        before: None,
    };
    assert!(!sheet.move_into(&[parent], slot), "into itself");
}

#[test]
fn participants_move_and_messages_turn_to_others() {
    let mut sheet = read("sequenceDiagram\nA->>B: x\nB->>C: y\nactivate C\ndeactivate C");
    let [a, b, c] = sheet.participants()[..] else {
        panic!()
    };
    assert!(sheet.nudge_aside(a, true));
    assert_eq!(sheet.participants(), [b, a, c]);
    assert!(!sheet.nudge_aside(b, false));
    let y = find(&sheet, "y");
    assert!(sheet.nudge_aside(y, false));
    assert_eq!(sheet.part(y), Some(call(b, a)));
    let (start, end) = sheet.activations()[0];
    assert!(sheet.nudge_aside(end, false));
    assert_eq!(sheet.part(start), Some(Part::Activate { who: a }));
    assert_eq!(sheet.other_end(start), Some(end));
    assert!(sheet.remove(start));
    assert!(sheet.get(end).is_none());
    check_layout(&sheet);
}

#[test]
fn fragments_are_made_changed_and_taken_apart() {
    let mut sheet = read("sequenceDiagram\nA->>B: 1\nA->>B: 2\nA->>B: 3\nA->>B: 4");
    let before = sheet.clone();
    let [one, three] = ["1", "3"].map(|title| find(&sheet, title));
    let alt = sheet.enclose(&[three, one], Fragment::Alternative).unwrap();
    assert_eq!(sheet.topic(alt).children.len(), 3);
    let branch = sheet.add_branch(one).unwrap();
    assert_eq!(sheet.index_in_parent(branch), Some(1));
    assert!(sheet.enclose(&[one, three], Fragment::Loop).is_err());
    let inner = sheet.enclose(&[three], Fragment::Option).unwrap();
    assert!(sheet.add_branch(inner).is_some());
    sheet.validate().unwrap();
    check_layout(&sheet);
    check_round_trip(&sheet);
    // Without branches, their lines go and the steps stay.
    let kind = Fragment::Loop;
    assert!(sheet.set_part(alt, Part::Fragment { kind }));
    assert!(sheet.get(branch).is_none());
    assert_eq!(sheet.add_branch(one), None);
    assert!(sheet.remove_single(inner) && sheet.remove_single(alt));
    sheet.validate().unwrap();
    assert_eq!(outline(&sheet), outline(&before));
}

#[test]
fn branches_do_not_move_into_the_fragment_around() {
    let mut sheet = read("sequenceDiagram\nalt a\nalt b\nA->>B: 1\nelse c\nA->>B: 2\nend\nend");
    let inner = find(&sheet, "b");
    sheet.remove_single(inner);
    assert_eq!(titles(&sheet), ["a", "1", "2"]);
}

#[test]
fn copies_have_their_own_participants() {
    let mut sheet = read(SHOP);
    let copied = |sheet: &Sheet, titles: &[&str]| -> Vec<TopicTree> {
        titles
            .iter()
            .map(|title| sheet.tree(find(sheet, title)))
            .collect()
    };
    let count = sheet.steps().len();
    // Steps alone stay with the participants there are.
    let trees = copied(&sheet, &["Every card"]);
    let added = sheet.paste(sheet.root, trees, &[]);
    assert_eq!(sheet.participants().len(), 3);
    assert_eq!(
        sheet.subtree(added[0]).len(),
        sheet.subtree(find(&sheet, "Every card")).len()
    );
    sheet.remove(added[0]);
    assert_eq!(sheet.steps().len(), count);
    let trees = copied(&sheet, &["Ana", "Shop", "Order"]);
    let added = sheet.paste(sheet.root, trees, &[]);
    assert_eq!(sheet.part(added[2]), Some(call(added[0], added[1])));
    sheet.validate().unwrap();
    // On other sheets, those with the same names stand for them.
    let mut other = Sheet::new_diagram("Other", Kind::Sequence);
    let bank = other.append(other.root, TopicTree::new("Bank"));
    let ids = [find(&sheet, "Charge"), find(&sheet, "Paid")];
    let trees = copied(&sheet, &["Charge", "Paid"]);
    let others = sheet.others_needed(&ids);
    let added = other.paste_steps(trees, others, Some(bank)).unwrap();
    other.validate().unwrap();
    assert_eq!(titles(&other), ["Charge", "Paid"]);
    assert_eq!(other.participants(), [bank, find(&other, "Shop")]);
    let trees = copied(&sheet, &["Order"]);
    let others = sheet.others_needed(&[find(&sheet, "Order")]);
    let beside = Some(added[0]);
    other.paste_steps(trees, others, beside).unwrap();
    assert_eq!(titles(&other), ["Charge", "Order", "Paid"]);
    // A step alone means nothing.
    let trees = copied(&sheet, &["Hello?"]);
    let mut empty = Sheet::new_diagram("Empty", Kind::Sequence);
    assert_eq!(empty.paste(empty.root, trees, &[]), []);
    let mut maps = Sheet::new_diagram("From a map", Kind::Sequence);
    let map = TopicTree::new("One").with([TopicTree::new("Two")]);
    assert_eq!(maps.add_outlines(maps.root, &[map]).len(), 2);
    assert_eq!(maps.participants().len(), 2);
    maps.validate().unwrap();
    let mut chart = Sheet::new_diagram("Chart", Kind::Flowchart);
    let trees = copied(&sheet, &["Order"]);
    let added = chart.paste(chart.root, trees, &[]);
    assert_eq!(chart.part(added[0]), None);
}

#[test]
fn a_part_can_be_copied() {
    let sheet = read(SHOP);
    let part = read(&text_of(&sheet, &[find(&sheet, "Valid")]));
    assert_eq!(part.participants().len(), 3);
    assert_eq!(
        titles(&part),
        ["Valid", "Charge", "Paid", "Expired", "Refused"]
    );
    let part = read(&text_of(
        &sheet,
        &[find(&sheet, "Paid"), find(&sheet, "Expired")],
    ));
    assert_eq!(titles(&part), ["Paid"]);
    let end = sheet.activations()[0].1;
    assert_eq!(read(&text_of(&sheet, &[end])).steps().len(), 0);
}

#[test]
fn assistants_change_one_part_and_keep_the_rest() {
    let mut document = Document::from_sheet(read(SHOP));
    let sheet = &mut document.sheets[0];
    let [paid, order] = ["Paid", "Order"].map(|title| find(sheet, title));
    for id in [paid, order] {
        sheet.edit(id, |content| content.note = "Kept".into());
    }
    let written = tools::call(&mut document, 0, "read_diagram", json!({})).unwrap();
    assert!(written.contains("sequenceDiagram") && written.contains("> Kept"));
    let bank = find(&document.sheets[0], "Bank");
    let changed = text(&document.sheets[0])
        .replace("Order", "Order now")
        .replace(
            &format!("participant n{} as Bank", bank.0),
            "participant n999 as Bank",
        );
    let changed = changed.replace(&format!("n{}", bank.0), "n999");
    let args = json!({ "mermaid": changed });
    tools::call(&mut document, 0, "write_diagram", args).unwrap();
    let sheet = &document.sheets[0];
    sheet.validate().unwrap();
    assert_eq!(sheet.content(order).title, "Order now");
    assert_eq!(sheet.content(order).note, "Kept");
    // Its sender is another one now.
    assert!(sheet.get(paid).is_none() && sheet.get(bank).is_none());
    let same = json!({ "mermaid": text(sheet) });
    let before = document.clone();
    tools::call(&mut document, 0, "write_diagram", same).unwrap();
    assert_eq!(document, before);
    let new = json!({ "title": "New", "outline": SHOP });
    tools::call(&mut document, 0, "add_sheet", new).unwrap();
    assert!(document.sheets[1].is_sequence());
    // Another kind of diagram has no steps.
    let args = json!({ "mermaid": "flowchart TD\nn1 --> n2" });
    tools::call(&mut document, 0, "write_diagram", args).unwrap();
    assert!(document.sheets[0].steps().is_empty());
    document.sheets[0].validate().unwrap();
}

#[test]
fn files_keep_sequences_and_refuse_broken_ones() {
    let document = Document::from_sheet(read(SHOP));
    let stored = document.to_json().unwrap();
    let again = Document::from_json(&stored).unwrap();
    assert_eq!(document.sheets[0].topics, again.sheets[0].topics);
    let file: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(file["version"], 5);
    let topics = file["sheets"][0]["topics"].as_array().unwrap();
    let at = |is: &str| {
        let is_it = |topic: &serde_json::Value| topic["part"]["is"] == is;
        topics.iter().position(is_it).unwrap()
    };
    let [message, fragment, branch] = ["message", "fragment", "branch"].map(at);
    let id = topics[message]["id"].clone();
    for (index, part) in [
        (
            message,
            json!({ "is": "message", "kind": "call", "from": 999, "to": 999 }),
        ),
        (
            message,
            json!({ "is": "message", "kind": "call", "from": id, "to": id }),
        ),
        (message, json!({ "is": "branch" })),
        (message, json!({ "is": "nothing" })),
        (fragment, json!({ "is": "activate", "who": 2 })),
        (branch, serde_json::Value::Null),
    ] {
        let mut broken = file.clone();
        broken["sheets"][0]["topics"][index]["part"] = part.clone();
        Document::from_json(&broken.to_string()).expect_err(&part.to_string());
    }
}

#[test]
fn numbers_follow_the_order() {
    let texts = |sheet: &Sheet| -> Vec<String> {
        let scene = Scene::build(sheet, sheet.look(), &layout(sheet));
        let texts = scene.items.into_iter().filter_map(|item| match item {
            Primitive::Text(run) => Some(run.text),
            _ => None,
        });
        texts.filter(|text| text.len() == 1).collect()
    };
    let mut sheet = read("sequenceDiagram\nautonumber\nX1->>Y1: a\nX1->>Y1: b");
    assert_eq!(texts(&sheet), ["a", "1", "b", "2"]);
    let b = find(&sheet, "b");
    sheet.nudge_steps(&[b], false);
    assert_eq!(texts(&sheet), ["b", "1", "a", "2"]);
    sheet.diagram.as_mut().unwrap().numbered = false;
    assert_eq!(texts(&sheet), ["b", "a"]);
}

#[test]
fn slots_are_between_the_steps() {
    let sheet = read(SHOP);
    let layout = layout(&sheet);
    let slots = sheet.slots(&[]);
    let heights = slots.iter().map(|slot| layout.slot_height(&sheet, *slot));
    let heights: Vec<f32> = heights.collect();
    assert!(
        heights.windows(2).all(|pair| pair[0] <= pair[1] + 20.),
        "{heights:?}"
    );
    let ids = [find(&sheet, "Valid")];
    assert!(sheet.slots(&ids).len() < slots.len());
}

#[test]
fn every_export_has_the_picture() {
    let mut document = Document::from_sheet(read(SHOP));
    let step = find(&document.sheets[0], "Check stock");
    // The task board needs a task.
    document.sheets[0].edit(step, |content| content.markers.task = Some(false));
    let sheet = &document.sheets[0];
    let of_tasks = [
        Format::Timeline,
        Format::BoardPng,
        Format::BoardPdf,
        Format::MermaidKanban,
    ];
    for format in Format::ALL {
        if format.fits(sheet) && !of_tasks.contains(&format) {
            let bytes = export(&document, 0, None, format).unwrap();
            assert!(bytes.len() > 40, "{}", format.name());
        }
    }
    let svg = export(&document, 0, None, Format::Svg).unwrap();
    let svg = String::from_utf8(svg).unwrap();
    for shown in [
        "Check stock",
        "alt",
        "loop",
        "Expired",
        "Quiet",
        "stroke-dasharray",
    ] {
        assert!(svg.contains(shown), "{shown}");
    }
}

#[test]
fn many_sequences_are_laid_out() {
    for template in &TEMPLATES {
        let document = template.document();
        if document.sheets[0].is_sequence() {
            check_layout(&document.sheets[0]);
            check_round_trip(&document.sheets[0]);
        }
    }
    let long = "a rather long text that says a lot about this step and more";
    let cases = [
        "".to_owned(),
        "loop x\nend".to_owned(),
        "participant A".to_owned(),
        "A->>A: x\nactivate A\nA->>A: y\nactivate A\nA->>A: z\ndeactivate A".to_owned(),
        format!("A->>C: {long}\nparticipant B\nC->>B: {long}\nB->>B: {long}\nA->>B: x"),
        format!("A->>B: x\nnote left of A: {long}\nnote right of A: {long}\nnote over B: {long}"),
        format!("alt {long}\nA->>B: x\nelse {long} {long}\nend\nB->>C: x"),
        "par a\nand b\nloop c\nopt d\nnote left of A: x\nend\nend\nend".to_owned(),
        "activate A\nA->>B: x\nactivate B\nB->>C: x\ndeactivate B\ndeactivate A".to_owned(),
    ];
    for case in cases {
        check_layout(&read(&format!("sequenceDiagram\n{case}")));
    }
    let many: String = (0..1000)
        .map(|n| format!("P{}->>P{}: Step {n}\n", n % 17, (n * 7) % 13))
        .collect();
    let sheet = read(&format!("sequenceDiagram\n{many}"));
    let begin = std::time::Instant::now();
    let area = layout(&sheet)
        .nodes
        .values()
        .map(|node| node.rect)
        .reduce(|a: Rect, b| a.union(&b));
    println!("1,000 messages: {:?}, {area:?}", begin.elapsed());
}

/// Every step in one line, with a name for those without a title.
fn in_short(sheet: &Sheet) -> String {
    sheet.validate().expect("sound");
    let is_end = |id: &TopicId| matches!(sheet.part(*id), Some(Part::Deactivate { .. }));
    for end in sheet.steps().iter().filter(|id| is_end(id)) {
        assert!(sheet.other_end(*end).is_some(), "an end without a start");
    }
    let name = |id: TopicId| match sheet.part(id).unwrap() {
        Part::Activate { .. } => "[".to_owned(),
        Part::Deactivate { .. } => "]".to_owned(),
        _ => sheet.content(id).title.clone(),
    };
    let names: Vec<String> = sheet.steps().into_iter().map(name).collect();
    names.join(" ")
}

#[test]
fn branches_of_two_fragments_do_not_move_together() {
    let mut sheet = read(
        "sequenceDiagram\nalt a\nA->>B: 1\nelse b\nA->>B: 2\nend\nalt c\nA->>B: 3\nelse d\nend",
    );
    let before = sheet.clone();
    let [b, c, d] = ["b", "c", "d"].map(|title| find(&sheet, title));
    assert_eq!(sheet.slots(&[b, d]), []);
    let into_c = Slot {
        parent: c,
        before: None,
    };
    for slot in [sheet.last_slot(), into_c] {
        assert!(!sheet.move_into(&[b, d], slot));
    }
    let into_message = Slot {
        parent: find(&sheet, "3"),
        before: None,
    };
    assert!(!sheet.move_into(&[find(&sheet, "1")], into_message));
    assert!(!sheet.move_into(&[sheet.participants()[0]], into_c));
    assert!(!sheet.nudge_steps(&[b, d], true) && !sheet.nudge_steps(&[b, d], false));
    assert_eq!(sheet, before);
    // A branch that goes along with its fragment is no obstacle.
    assert!(sheet.nudge_steps(&[c, d], false));
    assert_eq!(in_short(&sheet), "a 1 b 2 c 3 d");
    assert!(sheet.move_into(&[b, find(&sheet, "3")], sheet.slot_after(b)));
    assert_eq!(in_short(&sheet), "a 1 b 3 2 c d");
}

#[test]
fn ends_of_activations_change_places_when_they_cross() {
    let mut sheet = read("sequenceDiagram\nA->>B: 1\nactivate B\nB->>C: 2\ndeactivate B\nA->>B: 3");
    let (start, end) = sheet.activations()[0];
    sheet.edit(start, |content| content.note = "Kept".into());
    let first = Slot {
        parent: sheet.root,
        before: Some(find(&sheet, "1")),
    };
    assert!(sheet.move_into(&[end], first));
    assert_eq!(in_short(&sheet), "[ 1 ] 2 3");
    assert_eq!(sheet.activations(), [(end, start)]);
    assert_eq!(sheet.content(end).note, "Kept");
    check_round_trip(&sheet);
    assert!(sheet.move_into(&[end], sheet.last_slot()));
    assert_eq!(in_short(&sheet), "1 [ 2 3 ]");
    check_round_trip(&sheet);
    // Also in a fragment, and past another activation of the same participant.
    let mut sheet = read(
        "sequenceDiagram\nloop l\nA->>B: 1\nactivate B\nend\nactivate B\nB->>C: 2\ndeactivate B\ndeactivate B",
    );
    let l = find(&sheet, "l");
    assert!(sheet.move_into(&[l], sheet.last_slot()));
    assert_eq!(in_short(&sheet), "[ 2 ] [ l 1 ]");
    assert_eq!(sheet.activations().len(), 2);
    check_round_trip(&sheet);
    while sheet.nudge_steps(&[l], false) {
        assert_eq!(sheet.activations().len(), 2, "{}", in_short(&sheet));
        check_round_trip(&sheet);
    }
}

#[test]
fn both_ends_of_an_activation_are_deleted() {
    let text = "sequenceDiagram\nloop l\nA->>B: 1\nactivate B\nend\nB-->>A: 2\ndeactivate B\nA->>B: 3\nactivate A";
    let mut sheet = read(text);
    let l = find(&sheet, "l");
    assert!(sheet.remove(l));
    // One that never had an end stays.
    assert_eq!(in_short(&sheet), "2 3 [");
    check_round_trip(&sheet);
    let mut sheet = read(text);
    let gone = [find(&sheet, "l"), find(&sheet, "3")];
    assert!(sheet.remove_all(&gone));
    assert_eq!(in_short(&sheet), "2 [");
    assert!(!sheet.remove_all(&gone) && !sheet.remove_all(&[sheet.root]));
}

#[test]
fn copies_have_whole_activations() {
    let sheet = read(
        "sequenceDiagram\nloop l\nA->>B: 1\nactivate B\nend\nA->>B: 2\ndeactivate B\nactivate A",
    );
    let l = find(&sheet, "l");
    let (start, end) = sheet.activations()[0];
    let pasted = |ids: &[TopicId]| {
        let whole = sheet.without_halves(ids);
        let trees = ids.iter().map(|id| whole.tree(*id)).collect();
        let mut other = Sheet::new_diagram("Other", Kind::Sequence);
        let others = whole.others_needed(ids);
        other.paste_steps(trees, others, None).unwrap();
        in_short(&other)
    };
    assert_eq!(pasted(&[l]), "l 1");
    assert_eq!(pasted(&[l, end]), "l 1 [ ]");
    assert!(sheet.without_halves(&[start]).get(start).is_none());
}

/// Random edits, always the same ones.
#[test]
fn no_edit_breaks_a_sequence() {
    let mut seed = 7_u64;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % below.max(1)
    };
    let mut sheet = read(SHOP);
    for round in 0..3_000 {
        if sheet.steps().len() < 6 {
            sheet = read(SHOP);
        }
        let steps = sheet.steps();
        let ids = [steps[random(steps.len())], steps[random(steps.len())]];
        let people = sheet.participants();
        let who = people[random(people.len())];
        match random(8) {
            0 => {
                let slots = sheet.slots(&ids);
                if !slots.is_empty() {
                    let slot = slots[random(slots.len())];
                    assert!(sheet.move_into(&ids, slot), "{slot:?}");
                }
            }
            1 => drop(sheet.nudge_steps(&ids[..1], random(2) == 0)),
            2 => drop(sheet.remove_all(&ids[..1])),
            3 => drop(sheet.remove_single(ids[0])),
            4 => drop(sheet.enclose(&ids, Fragment::ALL[random(5)])),
            5 => drop(sheet.add_branch(ids[0])),
            6 => {
                let part = sheet.part(ids[0]).unwrap();
                sheet.set_part(ids[0], part.with(|_| Some(who)).unwrap());
            }
            _ if steps.len() < 60 => {
                let whole = sheet.without_halves(&ids);
                let mut copied = whole.topmost(&ids);
                copied.retain(|id| whole.part(*id) != Some(Part::Branch));
                let trees = copied.iter().map(|id| whole.tree(*id)).collect();
                sheet.paste_steps(trees, vec![], Some(ids[1])).unwrap();
            }
            _ => {}
        }
        in_short(&sheet);
        if round % 20 == 0 {
            check_round_trip(&sheet);
        }
    }
}

#[test]
fn files_with_a_lone_end_of_an_activation_are_repaired() {
    let text = "sequenceDiagram\nA->>B: 1\nactivate B\nA->>B: 2\ndeactivate B";
    let file = Document::from_sheet(read(text)).to_json().unwrap();
    // An end above its start, and one without any.
    let turned = file
        .replace("\"activate\"", "\"x\"")
        .replace("\"deactivate\"", "\"activate\"")
        .replace("\"x\"", "\"deactivate\"");
    let lone = file.replace("\"activate\"", "\"deactivate\"");
    for (file, expected) in [(turned, "1 [ 2 ]"), (lone, "1 2")] {
        let document = Document::from_json(&file).unwrap();
        assert_eq!(in_short(&document.sheets[0]), expected);
        check_round_trip(&document.sheets[0]);
    }
}

/// A message in as many loops as asked for, called 1, 2 and so on.
fn nested(count: usize) -> Sheet {
    let begin: String = (1..=count).map(|n| format!("loop {n}\n")).collect();
    let end = "end\n".repeat(count);
    read(&format!("sequenceDiagram\n{begin}A->>B: x\n{end}A->>B: y"))
}

#[test]
fn fragments_are_not_nested_too_deeply() {
    let mut sheet = nested(100);
    check_round_trip(&sheet);
    let before = sheet.clone();
    let [x, y, top] = ["x", "y", "1"].map(|title| find(&sheet, title));
    for id in [x, top] {
        let error = sheet.enclose(&[id], Fragment::Loop).unwrap_err();
        assert!(error.to_string().contains("100"), "{error}");
    }
    let trees = |sheet: &Sheet, id| vec![sheet.tree(id)];
    let copies = trees(&sheet, top);
    sheet.paste_steps(copies, vec![], Some(x)).unwrap_err();
    assert_eq!(sheet, before);
    // Steps have no depth of their own.
    let copies = trees(&sheet, y);
    sheet.paste_steps(copies, vec![], Some(x)).unwrap();
    let outer = sheet.enclose(&[y], Fragment::Loop).unwrap();
    sheet.validate().unwrap();
    // It goes past what is too deep for it.
    assert!(!sheet.move_into(&[outer], sheet.slot_after(x)));
    let mut count = 0;
    while sheet.nudge_steps(&[outer], false) {
        sheet.validate().unwrap();
        count += 1;
    }
    assert_eq!(count, 199);
    assert_eq!(sheet.steps()[0], outer);
    check_round_trip(&sheet);
    let mut half = nested(60);
    let copies = trees(&half, find(&half, "1"));
    let inner = Some(find(&half, "x"));
    half.paste_steps(copies, vec![], inner).unwrap_err();
    let file = Document::from_sheet(sheet).to_json().unwrap();
    Document::from_json(&file).unwrap();
}

#[test]
fn participants_with_the_same_name_stay_apart() {
    let sheet = read("sequenceDiagram\nparticipant A as X\nparticipant B as X\nA->>B: hi");
    let hi = find(&sheet, "hi");
    let copied = || (vec![sheet.tree(hi)], sheet.others_needed(&[hi]));
    let mut empty = Sheet::new_diagram("Empty", Kind::Sequence);
    for _ in 0..2 {
        let (trees, others) = copied();
        let added = empty.paste_steps(trees, others, None).unwrap();
        let [a, b] = empty.participants()[..] else {
            panic!("{}", outline(&empty))
        };
        assert_eq!(empty.part(added[0]), Some(call(a, b)));
    }
    let mut same = sheet.clone();
    let (trees, others) = copied();
    let added = same.paste_steps(trees, others, None).unwrap();
    assert_eq!(same.part(added[0]), sheet.part(hi));
}

#[test]
fn a_step_only_changes_to_one_of_its_sort() {
    let mut sheet = read("sequenceDiagram\nA->>B: 1");
    let one = find(&sheet, "1");
    let a = sheet.participants()[0];
    for part in [Part::Branch, call(a, one), call(a, TopicId(99))] {
        assert!(!sheet.set_part(one, part), "{part:?}");
    }
    assert!(sheet.set_part(one, call(a, a)));
    sheet.validate().unwrap();
}

#[test]
fn many_steps_change_and_go_at_once() {
    let messages = "A->>B: x\n".repeat(9_500);
    let mut sheet = read(&format!("sequenceDiagram\n{messages}"));
    let [a, b] = sheet.participants()[..] else {
        panic!()
    };
    let steps = sheet.steps();
    let begin = std::time::Instant::now();
    for id in &steps[..2_000] {
        assert!(sheet.set_part(*id, call(b, a)));
    }
    println!("2,000 of 9,500 changed: {:?}", begin.elapsed());
    let begin = std::time::Instant::now();
    assert!(sheet.remove_all(&steps[..2_000]));
    println!("and removed: {:?}", begin.elapsed());
    assert_eq!(sheet.steps().len(), 7_500);
    sheet.validate().unwrap();
}

/// Whatever several people make of a sequence together, all of it becomes sound.
#[test]
fn anything_can_be_mended() {
    let mut seed = 3_u64;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % below.max(1)
    };
    for round in 0..500 {
        let mut sheet = Sheet::new_diagram("Any", Kind::Sequence);
        let mut ids = vec![sheet.root];
        // Now and then a long chain.
        let far = if round % 5 == 0 { 3 } else { 1_000 };
        for _ in 0..random(300) {
            let near = ids.len().saturating_sub(far);
            let parent = ids[near + random(ids.len() - near)];
            ids.push(sheet.append(parent, TopicTree::new("")));
        }
        for id in ids.iter().skip(1) {
            let mut one = || ids[random(ids.len())];
            let (from, to, who) = (one(), one(), one());
            let part = match random(9) {
                0..3 => None,
                3 => Some(call(from, to)),
                4 => Some(Part::Note {
                    side: Side::Over,
                    from,
                    to,
                }),
                5 => Some(Part::Activate { who }),
                6 => Some(Part::Deactivate { who }),
                7 => Some(Part::Fragment {
                    kind: Fragment::ALL[random(5)],
                }),
                _ => Some(Part::Branch),
            };
            sheet.edit(*id, |content| content.part = part);
        }
        let before = sheet.clone();
        sheet.mend();
        in_short(&sheet);
        // Nothing that makes sense goes.
        let kept = |id: &&TopicId| {
            let part = before.part(**id);
            part.is_none() || matches!(part, Some(Part::Fragment { .. } | Part::Activate { .. }))
        };
        for id in ids.iter().filter(kept) {
            let ends = before.part(*id).and_then(|part| part.ends());
            let is_there =
                ends.is_none_or(|(who, _)| who != before.root && before.part(who).is_none());
            assert_eq!(sheet.get(*id).is_some(), is_there);
        }
        let once = sheet.clone();
        sheet.mend();
        assert_eq!(sheet, once);
    }
}

/// Someone may do this on purpose.
#[test]
fn mending_takes_linear_time() {
    let mut sheet = Sheet::new_diagram("Large", Kind::Sequence);
    let fragment = step(
        "",
        Part::Fragment {
            kind: Fragment::Loop,
        },
    );
    let inside = (0..100_000).map(|number| match number % 3 {
        0 => TopicTree::new("participant"),
        1 => step("", call(TopicId(99_999_999), TopicId(2))),
        _ => step("", Part::Deactivate { who: TopicId(3) }),
    });
    sheet.append(sheet.root, fragment.with(inside));
    let begin = std::time::Instant::now();
    sheet.mend();
    let time = begin.elapsed();
    assert_eq!(sheet.participants().len(), 33_334);
    assert_eq!(sheet.steps().len(), 1);
    assert!(time.as_secs() < 5, "{time:?}");
}
