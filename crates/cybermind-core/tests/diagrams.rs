use cybermind_core::diagram::{Align, Direction, Kind, LineKind, Mark, Route};
use cybermind_core::export::{Format, export};
use cybermind_core::mermaid::{Chart, is_diagram_text, text, text_of};
use cybermind_core::scene::Segment;
use cybermind_core::templates::TEMPLATES;
use cybermind_core::{Document, Layout, Point, Rect, Shape, Sheet, Target, TopicId, TopicTree};
use cybermind_core::{import, tools, xmind};
use serde_json::json;

fn read(text: &str) -> Sheet {
    let sheet = Chart::read(text).expect(text).into_sheet("Test");
    sheet.validate().expect("sound");
    sheet
}

fn layout(sheet: &Sheet) -> Layout {
    Layout::compute(sheet, sheet.look(), None)
}

fn find(sheet: &Sheet, title: &str) -> TopicId {
    let mut shapes = sheet.shapes().into_iter();
    let found = shapes.find(|id| sheet.content(*id).title == title);
    found.unwrap_or_else(|| panic!("no shape {title}"))
}

/// What Mermaid can say about a diagram, without numbers.
fn facts(sheet: &Sheet) -> Vec<String> {
    let name = |id: TopicId| sheet.content(id).title.clone();
    let shapes = sheet.shapes().into_iter().map(|id| {
        let style = &sheet.content(id).style;
        let parent = sheet.topic(id).parent.filter(|p| *p != sheet.root);
        format!(
            "{:?} {:?} in {:?} {:?} {:?} {:?}",
            name(id),
            sheet.shape_of(id),
            parent.map(name),
            style.fill,
            style.text,
            style.branch
        )
    });
    let lines = sheet.relationships.iter().map(|line| {
        let style = line.style;
        let ends = (style.line, style.start, style.end);
        format!(
            "{:?} -> {:?} {:?} {ends:?}",
            name(line.from),
            name(line.to),
            line.title
        )
    });
    shapes.chain(lines).collect()
}

fn overlaps(sheet: &Sheet, layout: &Layout) -> Vec<String> {
    let shapes: Vec<TopicId> = sheet.shapes();
    let mut found = Vec::new();
    for (n, a) in shapes.iter().enumerate() {
        for b in &shapes[n + 1..] {
            let nested = sheet.is_ancestor(*a, *b) || sheet.is_ancestor(*b, *a);
            let (one, two) = (layout.nodes[a].rect, layout.nodes[b].rect);
            if !nested && one.inflate(-0.5, -0.5).intersects(&two.inflate(-0.5, -0.5)) {
                found.push(format!("{a:?} {one:?} on {b:?} {two:?}"));
            }
        }
    }
    found
}

/// Every group is around its members.
fn is_inside(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x + 0.1
        && outer.y <= inner.y + 0.1
        && outer.right() >= inner.right() - 0.1
        && outer.bottom() >= inner.bottom() - 0.1
}

fn check_layout(sheet: &Sheet) {
    let placed = layout(sheet);
    assert_eq!(overlaps(sheet, &placed), Vec::<String>::new());
    for id in sheet.shapes() {
        if let Some(parent) = sheet.topic(id).parent.filter(|p| *p != sheet.root) {
            let (outer, inner) = (placed.nodes[&parent].rect, placed.nodes[&id].rect);
            assert!(is_inside(outer, inner), "{outer:?} around {inner:?}");
        }
    }
    let again = layout(sheet);
    for (id, node) in &placed.nodes {
        assert_eq!(node.rect, again.nodes[id].rect);
    }
    for index in 0..sheet.relationships.len() {
        let drawn = placed.connector(sheet, index).expect("a line");
        let line = &sheet.relationships[index];
        for (id, tip) in [(line.from, drawn.start.0), (line.to, drawn.end.0)] {
            let near = placed.nodes[&id].rect.inflate(1., 1.);
            assert!(near.contains(tip), "{tip:?} not at {near:?}");
        }
    }
}

const SAMPLE: &str = r##"---
title: Order
---
%% A comment
flowchart LR
  start([Start]) --> check{"In stock?"}
  check -- yes --> pack[Pack it] & bill[[Bill]]
  check -->|no| order[/Order/]
  order -.-> check
  pack ==> done(((Done)))
  bill x--x done
  subgraph s1 [Storage]
    pack
    subgraph s2 [Inner]
      db[(Stock)] o--o doc@{ shape: doc, label: "Slip" }
    end
  end
  done --- done
  s1 --> bill
  classDef hot fill:#f96,stroke:#333,color:white
  class check hot
  order:::hot
  click pack "https://example.com"
"##;

#[test]
fn mermaid_flowchart_is_read() {
    let chart = Chart::read(SAMPLE).unwrap();
    assert_eq!(chart.skipped.len(), 1, "{:?}", chart.skipped);
    assert!(
        chart.skipped[0].starts_with("Line 23: click"),
        "{:?}",
        chart.skipped
    );
    let sheet = chart.into_sheet("Other");
    assert_eq!(sheet.title, "Order");
    assert_eq!(sheet.diagram.unwrap().direction, Direction::Right);
    assert_eq!(sheet.shapes().len(), 10);
    assert_eq!(sheet.relationships.len(), 10);
    let line = |n: usize| {
        (
            sheet.relationships[n].title.as_str(),
            sheet.relationships[n].style,
        )
    };
    assert_eq!(line(1).0, "yes");
    assert_eq!(line(2).0, "yes");
    assert_eq!(line(3).0, "no");
    assert_eq!(line(4).1.line, LineKind::Dashed);
    assert_eq!(line(5).1.line, LineKind::Thick);
    assert_eq!((line(6).1.start, line(6).1.end), (Mark::Cross, Mark::Cross));
    assert_eq!(
        (line(7).1.start, line(7).1.end),
        (Mark::Circle, Mark::Circle)
    );
    assert_eq!(line(8).1.end, Mark::None);
    let storage = find(&sheet, "Storage");
    assert_eq!(sheet.topic(find(&sheet, "Pack it")).parent, Some(storage));
    assert_eq!(sheet.topic(find(&sheet, "Inner")).parent, Some(storage));
    assert_eq!(sheet.shape_of(find(&sheet, "Slip")), Shape::Document);
    for hot in ["In stock?", "Order"] {
        let style = &sheet.content(find(&sheet, hot)).style;
        assert_eq!(style.fill.unwrap().to_string(), "#ff9966");
        assert_eq!(style.text.unwrap().to_string(), "#ffffff");
    }
    check_layout(&sheet);
}

#[test]
fn unusual_mermaid_is_read() {
    let cases = [
        ("graph TD; A-->B; B-->C;", 3, 2),
        ("flowchart\nA--text with - dash-->B", 2, 1),
        ("flowchart TB\n  A-->|\"a; b\"|B;C", 3, 1),
        ("flowchart TB\n  a-b --- c.d\n  a-b-->c.d", 2, 2),
        ("flowchart LR\n  A e1@--> B\n  A <--> B\n  A ----> B", 2, 3),
        ("flowchart LR\n  A[\"two\nlines\"] --> B[a(b)c]", 2, 1),
        ("flowchart LR\n  A ~~~ B", 2, 0),
        (
            "flowchart LR\n  subgraph Some title\n    a\n  end\n  b --> a",
            3,
            1,
        ),
        ("flowchart LR\n  a --> end1\n  style a fill:red", 2, 1),
        ("```mermaid\nflowchart LR\nA --> B\n```", 2, 1),
        ("flowchart LR\n  A -. maybe .-> B\n  A == sure ==> B", 2, 2),
        (
            "flowchart LR\n  one --> two --> three & four --> five",
            5,
            5,
        ),
        ("flowchart LR\r\n  A --> B\r\n", 2, 1),
        (
            "flowchart LR\n  A[#quot;x#quot;] --> B{{\"y\"}}; B --> C>z]",
            3,
            2,
        ),
    ];
    for (text, shapes, lines) in cases {
        assert!(is_diagram_text(text), "{text}");
        let sheet = read(text);
        assert_eq!(sheet.shapes().len(), shapes, "{text} {:?}", facts(&sheet));
        assert_eq!(
            sheet.relationships.len(),
            lines,
            "{text} {:?}",
            facts(&sheet)
        );
    }
    for text in ["graph theory", "Flowchart ideas", "mindmap\n  root", ""] {
        assert!(!is_diagram_text(text), "{text}");
    }
}

#[test]
fn mistakes_name_their_line() {
    let cases = [
        ("flowchart LR\n  A --> B\n  A[open --> B", "line 3"),
        ("flowchart LR\n  A --> ", "line 2"),
        ("flowchart LR\n\n  A B", "line 3"),
        ("flowchart LR\n  subgraph x\n  A", "line 2"),
        ("flowchart LR\n  A\n  end", "line 3"),
        ("flowchart LR\n  A -- never ends", "line 2"),
    ];
    for (text, line) in cases {
        let error = Chart::read(text).expect_err(text).to_string();
        assert!(error.contains(line), "{text}: {error}");
    }
    // Groups cannot be inside of each other.
    let cyclic = "flowchart LR\nsubgraph a\nsubgraph b\na\nend\nend\nb --> a";
    read(cyclic);
}

/// Everything Mermaid can hold comes back the same.
#[test]
fn mermaid_round_trip() {
    let mut texts = vec![SAMPLE.to_owned()];
    for (kind, direction) in [("TD", "a"), ("BT", "b"), ("RL", "c")] {
        texts.push(format!(
            "flowchart {kind}\n {direction} --> x\n x --> {direction}"
        ));
    }
    let mut sheets: Vec<Sheet> = texts.iter().map(|text| read(text)).collect();
    sheets.extend(
        TEMPLATES
            .iter()
            .map(|template| template.document().sheets.remove(0))
            .filter(|sheet| sheet.is_diagram() && !sheet.is_sequence()),
    );
    let titles = [
        "quotes \" and 'single'",
        "[brackets] (round) {curly} <angle> |pipe|",
        "two\nlines",
        "a # sharp #35; and & amp; &lt; <br> ; semi",
        "costs $5 and $6",
        "`code` **bold** \\ back",
        "Is $x > 0$ or $a < b$?",
        "end",
        "--> x --- o",
        "emoji 🎉 ção",
        "%% no comment",
    ];
    let mut special = Sheet::new_diagram("Special", Kind::Flowchart);
    let group = special.append(special.root, TopicTree::new("Group \"1\"").with(vec![]));
    special.edit(group, |c| c.style.shape = Some(Shape::Lane));
    for (n, title) in titles.iter().enumerate() {
        let parent = if n % 2 == 0 { group } else { special.root };
        let id = special.append(parent, TopicTree::new(*title));
        let shape = Shape::STEPS[n % Shape::STEPS.len()];
        special.edit(id, |c| c.style.shape = Some(shape));
        let line = special.connect(group, id).unwrap();
        special.relationships[line].title = (*title).to_owned();
    }
    for shape in Shape::STEPS {
        let id = special.append(special.root, TopicTree::new(shape.step_name()));
        special.edit(id, |c| c.style.shape = Some(shape));
    }
    for line in LineKind::ALL {
        for start in Kind::Flowchart.marks().iter().copied() {
            for end in Kind::Flowchart.marks().iter().copied() {
                let index = special.connect(group, group).unwrap();
                let style = &mut special.relationships[index].style;
                (style.line, style.start, style.end) = (line, start, end);
            }
        }
    }
    sheets.push(special);
    for sheet in sheets {
        let written = text(&sheet);
        let again = read(&written);
        let mut expected = facts(&sheet);
        let mut found = facts(&again);
        expected.sort();
        found.sort();
        pretty_assert(&expected, &found, &written);
        assert_eq!(text(&again).lines().count(), written.lines().count());
        check_layout(&sheet);
    }
}

fn pretty_assert(expected: &[String], found: &[String], text: &str) {
    for (a, b) in expected.iter().zip(found) {
        assert_eq!(a, b, "{text}");
    }
    assert_eq!(expected.len(), found.len(), "{text}");
}

#[test]
fn applying_text_keeps_what_mermaid_cannot_say() {
    let mut sheet = read("flowchart LR\nA[One] --> B[Two]\nsubgraph g\nB\nend");
    let one = find(&sheet, "One");
    sheet.edit(one, |c| c.note = "Keep me".into());
    sheet.topic_mut(one).unwrap().position = Some((500., 100.));
    sheet.relationships[0].style.route = Route::Elbow;
    let before = sheet.clone();
    // Reading back what was written changes nothing.
    let text = text(&sheet);
    Chart::read(&text).unwrap().apply(&mut sheet);
    assert_eq!(facts(&before), facts(&sheet));
    assert_eq!(sheet.content(one), before.content(one));

    let text = text + &format!("  n{} --> extra[Three]\n", one.0);
    Chart::read(&text).unwrap().apply(&mut sheet);
    assert_eq!(sheet.content(one).note, "Keep me");
    assert_eq!(sheet.topic(one).position, Some((500., 100.)));
    assert_eq!(sheet.relationships[0].style.route, Route::Elbow);
    assert_eq!(sheet.shapes().len(), before.shapes().len() + 1);
    // What the text leaves out is deleted, with its lines.
    Chart::read(&format!("flowchart LR\nn{}", one.0))
        .unwrap()
        .apply(&mut sheet);
    assert_eq!(sheet.shapes(), [one]);
    assert!(sheet.relationships.is_empty());
    sheet.validate().unwrap();
}

#[test]
fn copying_some_shapes_as_mermaid() {
    let sheet = read("flowchart LR\nA --> B --> C\nA --> C");
    let some = [find(&sheet, "A"), find(&sheet, "B")];
    let part = read(&text_of(&sheet, &some));
    assert_eq!(part.shapes().len(), 2);
    assert_eq!(part.relationships.len(), 1);
}

#[test]
fn layout_follows_the_direction() {
    for (code, sign, horizontal) in [
        ("TD", 1., false),
        ("BT", -1., false),
        ("LR", 1., true),
        ("RL", -1., true),
    ] {
        let sheet = read(&format!("flowchart {code}\nA --> B --> C\nC --> A"));
        let placed = layout(&sheet);
        let at = |title: &str| {
            let center = placed.nodes[&find(&sheet, title)].rect.center();
            sign * if horizontal { center.x } else { center.y }
        };
        assert!(at("A") < at("B") && at("B") < at("C"), "{code}");
        check_layout(&sheet);
    }
}

#[test]
fn shapes_placed_by_hand_stay() {
    let mut sheet = read("flowchart TD\nA --> B --> C\nsubgraph g\nB\nD\nend");
    let b = find(&sheet, "B");
    let placed = layout(&sheet);
    let old = placed.nodes[&b].rect.center();
    sheet.shift(&[b], (300., 40.), &placed);
    sheet.append(sheet.root, TopicTree::new("New"));
    let now = layout(&sheet);
    let center = now.nodes[&b].rect.center();
    assert!(center.distance(old.offset(300., 40.)) < 0.1);
    check_layout(&sheet);
    // Put on another shape, which makes room.
    let a = now.nodes[&find(&sheet, "A")].rect.center();
    sheet.topic_mut(b).unwrap().position = Some((a.x, a.y));
    let on_a = layout(&sheet);
    assert!(on_a.nodes[&b].rect.center().distance(a) < 0.1);
    let shapes = sheet.shapes().into_iter();
    let leaves: Vec<TopicId> = shapes.filter(|id| !sheet.is_group(*id)).collect();
    for (n, one) in leaves.iter().enumerate() {
        for two in &leaves[n + 1..] {
            assert!(!on_a.nodes[one].rect.intersects(&on_a.nodes[two].rect));
        }
    }
    sheet.tidy();
    assert!(sheet.topics.values().all(|topic| topic.position.is_none()));
}

#[test]
fn lanes_are_side_by_side() {
    for code in ["TD", "LR", "BT", "RL"] {
        let swimlanes = TEMPLATES.iter().find(|t| t.name == "Swimlanes").unwrap();
        let mut sheet = swimlanes.document().sheets.remove(0);
        let text = text(&sheet).replace("flowchart TD", &format!("flowchart {code}"));
        Chart::read(&text).unwrap().apply(&mut sheet);
        let placed = layout(&sheet);
        let lanes: Vec<Rect> = sheet
            .topic(sheet.root)
            .children
            .iter()
            .map(|id| placed.nodes[id].rect)
            .collect();
        assert_eq!(lanes.len(), 3);
        for pair in lanes.windows(2) {
            if matches!(code, "TD" | "BT") {
                assert!((pair[0].right() - pair[1].x).abs() < 0.1, "{code} {pair:?}");
                assert_eq!((pair[0].y, pair[0].h), (pair[1].y, pair[1].h));
            } else {
                assert!(
                    (pair[0].bottom() - pair[1].y).abs() < 0.1,
                    "{code} {pair:?}"
                );
                assert_eq!((pair[0].x, pair[0].w), (pair[1].x, pair[1].w));
            }
        }
        check_layout(&sheet);
    }
}

#[test]
fn groups_can_be_made_and_aligned() {
    let mut sheet = read("flowchart TD\nA --> B\nA --> C");
    let ids = ["A", "B", "C"].map(|title| find(&sheet, title));
    let group = sheet.group(&ids[1..], Shape::Frame).unwrap();
    assert_eq!(sheet.topic(group).children, ids[1..]);
    let outer = sheet.group(&[group], Shape::Frame).unwrap();
    assert!(!sheet.move_to(outer, group, 0), "a group is not in itself");
    check_layout(&sheet);
    let placed = layout(&sheet);
    sheet.align(&ids, Align::Left, &placed);
    let now = layout(&sheet);
    let lefts = ids.map(|id| now.nodes[&id].rect.x);
    assert!((lefts[0] - lefts[1]).abs() < 0.1 && (lefts[1] - lefts[2]).abs() < 0.1);
}

#[test]
fn branches_become_diagrams() {
    let map = Sheet::from_tree("Map", import::plain_text("Root\n\tA\n\t\tB\n\tC", "Map"));
    let mut document = Document::from_sheet(map);
    let (b, c) = {
        let sheet = &mut document.sheets[0];
        let named = |sheet: &Sheet, title: &str| {
            let mut all = sheet.all().into_iter();
            all.find(|id| sheet.content(*id).title == title).unwrap()
        };
        let (b, c) = (named(sheet, "B"), named(sheet, "C"));
        assert!(sheet.relate(b, c));
        sheet.relationships[0].title = "depends on".into();
        (b, c)
    };
    let concepts = document.sheets[0].concept_map();
    assert_eq!(concepts.shapes().len(), 4);
    let label = concepts.relationships.iter().find(|r| !r.title.is_empty());
    let label = label.unwrap();
    assert_eq!(label.title, "depends on");
    assert_eq!(
        concepts.content(label.from).title,
        document.sheets[0].content(b).title
    );
    assert_eq!(
        concepts.content(label.to).title,
        document.sheets[0].content(c).title
    );

    let root = document.sheets[0].root;
    let before = document.sheets[0].topics.len();
    let index = document.turn_into_flowchart(0, root);
    let chart = &document.sheets[index];
    assert_eq!((chart.shapes().len(), chart.relationships.len()), (4, 3));
    assert_eq!(document.sheets[0].topics.len(), before);
    let Some(Target::Sheet { sheet }) = document.sheets[0].content(root).link else {
        panic!("no link");
    };
    assert_eq!(document.sheet_with_id(sheet), Some(index));
    for sheet in &document.sheets {
        sheet.validate().unwrap();
    }

    // Links survive saving, and lead to the right sheet in XMind.
    let json = document.to_json().unwrap();
    assert_eq!(Document::from_json(&json).unwrap(), document);
    let xmind = xmind::write(&document).unwrap();
    let (read, _) = xmind::read(&xmind).unwrap();
    assert_eq!(read.sheets.len(), 2);
    assert!(read.sheets[1].content(read.sheets[1].root).image.is_some());
    assert!(
        read.sheets[0]
            .content(read.sheets[0].root)
            .address()
            .starts_with("xmind:#")
    );
}

#[test]
fn every_format_works_or_is_not_offered() {
    let mut sheet = read(SAMPLE);
    let done = find(&sheet, "Done");
    sheet.edit(done, |c| c.note = "Look at $x^2$".into());
    let document = Document::from_sheet(sheet);
    for format in Format::ALL {
        let result = export(&document, 0, None, format);
        match format {
            Format::Timeline => assert!(result.is_err()),
            _ if format.is_board() => assert!(result.is_err()),
            _ if format.fits(&document.sheets[0]) => {
                let bytes = result.unwrap_or_else(|e| panic!("{}: {e}", format.name()));
                assert!(!bytes.is_empty());
            }
            _ => assert!(result.is_err(), "{}", format.name()),
        }
    }
    let html = String::from_utf8(export(&document, 0, None, Format::Html).unwrap()).unwrap();
    assert!(html.contains("<figure><svg") && html.contains("Look at"));
    let text = String::from_utf8(export(&document, 0, None, Format::Markdown).unwrap()).unwrap();
    let again = import::open("x.md", text.as_bytes()).unwrap();
    assert_eq!(again.sheets.len(), 1);
    assert_eq!(again.sheets[0].title, "Order");
    assert_eq!(
        facts(&again.sheets[0]).len(),
        facts(&document.sheets[0]).len()
    );
}

#[test]
fn markdown_can_hold_maps_and_diagrams() {
    let text = "# Plan\n\n- One\n- Two\n\n## Flow\n\n```mermaid\nflowchart LR\nA --> B\nclick A x\n```\n\n```rust\nfn main() {}\n```\n";
    let (document, report) = import::open_with_report("plan.md", text.as_bytes()).unwrap();
    assert_eq!(document.sheets.len(), 2);
    assert!(!document.sheets[0].is_diagram());
    assert_eq!(document.sheets[1].title, "Flow");
    assert_eq!(report.skipped.len(), 1);
    let (document, _) = import::open_with_report("a.mmd", b"graph LR\nA-->B").unwrap();
    assert!(document.sheets[0].is_diagram());
    let error = import::open("a.mmd", b"flowchart LR\nA[").unwrap_err();
    assert!(error.to_string().contains("line 2"), "{error}");
}

#[test]
fn assistants_read_and_write_diagrams() {
    let mut document = Document::from_sheet(read("flowchart LR\nA[One] --> B[Two]"));
    let one = find(&document.sheets[0], "One");
    document.sheets[0].edit(one, |c| c.note = "A note".into());
    let text = tools::call(&mut document, 0, "read_diagram", json!({})).unwrap();
    assert!(
        text.contains("flowchart LR") && text.contains("> A note"),
        "{text}"
    );
    let map = tools::call(&mut document, 0, "read_map", json!({})).unwrap();
    assert!(map.contains("flowchart LR"));

    let before = document.clone();
    let broken = json!({ "mermaid": "flowchart LR\nA --> B\nB[" });
    let error = tools::call(&mut document, 0, "write_diagram", broken).unwrap_err();
    assert!(error.to_string().contains("line 3"), "{error}");
    for (tool, args) in [
        ("add_topics", json!({ "parent": one.0, "outline": "- x" })),
        ("move_topics", json!({ "topics": [one.0], "parent": 1 })),
        ("connect_topics", json!({ "from": one.0, "to": one.0 })),
        ("set_sheet", json!({ "structure": "tree" })),
        (
            "delete_topics",
            json!({ "topics": [before.sheets[0].root.0] }),
        ),
    ] {
        tools::call(&mut document, 0, tool, args).expect_err(tool);
    }
    assert_eq!(document, before);

    let more = json!({ "mermaid": format!("flowchart LR\nn{} --> c[Three]", one.0) });
    tools::call(&mut document, 0, "write_diagram", more).unwrap();
    assert_eq!(document.sheets[0].content(one).note, "A note");
    let new = json!({ "title": "New", "outline": "flowchart TD\nX --> Y" });
    tools::call(&mut document, 0, "add_sheet", new).unwrap();
    assert!(document.sheets[1].is_diagram());
    for sheet in &document.sheets {
        sheet.validate().unwrap();
    }
}

#[test]
fn stored_file_of_version_two_opens() {
    let text = include_str!("fixtures/version2.cybermind");
    let document = Document::from_json(text).unwrap();
    assert!(document.sheets.iter().all(|sheet| !sheet.is_diagram()));
    let sheet = &document.sheets[0];
    assert_eq!(sheet.relationships.len(), 1);
    assert_eq!(sheet.floating.len(), 1);
    let kept: serde_json::Value = serde_json::from_str(text).unwrap();
    let now: serde_json::Value = serde_json::from_str(&document.to_json().unwrap()).unwrap();
    assert_eq!(kept["sheets"], now["sheets"]);
}

#[test]
fn broken_diagrams_are_refused() {
    let document = Document::from_sheet(read("flowchart LR\nA --> B"));
    let good: serde_json::Value = serde_json::from_str(&document.to_json().unwrap()).unwrap();
    let root = good["sheets"][0]["root"].clone();
    let mut hidden = good.clone();
    hidden["sheets"][0]["relationships"][0]["from"] = root;
    Document::from_json(&hidden.to_string()).expect_err("line from the hidden root");
    let mut far = good;
    let topics = far["sheets"][0]["topics"].as_array_mut();
    match topics {
        Some(topics) => topics[1]["position"] = json!([1e30, 0.]),
        None => {
            let topics = far["sheets"][0]["topics"].as_object_mut().unwrap();
            topics.values_mut().last().unwrap()["position"] = json!([1e30, 0.]);
        }
    }
    Document::from_json(&far.to_string()).expect_err("position far away");
}

#[test]
fn large_diagrams_are_laid_out() {
    let mut text = String::from("flowchart TD\n");
    for n in 1..1000 {
        // A tree with some lines across and back.
        text += &format!("s{} --> s{n}\n", n / 3);
        if n % 7 == 0 {
            text += &format!("s{n} --> s{}\n", n / 5);
        }
    }
    let sheet = read(&text);
    check_layout(&sheet);
    let begin = std::time::Instant::now();
    layout(&sheet);
    println!("1,000 shapes: {:?}", begin.elapsed());
}

/// A line that enters a lane from above bends before the title.
#[test]
fn lines_bend_before_the_titles_of_lanes() {
    let mut sheet = read(
        "flowchart TD\n S[Start]-->D{Ready?}\n D-->|Yes|G[Go]\n D-.->|No|W[Wait]\n W-->D\n subgraph Delay\n W\n end\n",
    );
    let lane = find(&sheet, "Delay");
    sheet.edit(lane, |content| content.style.shape = Some(Shape::Lane));
    let layout = layout(&sheet);
    let top = layout.nodes[&lane].rect.y;
    let strip = layout.boxes[&lane].room(layout.nodes[&lane].rect);
    let wait = find(&sheet, "Wait");
    let into = sheet.relationships.iter().enumerate();
    let touching = into.filter(|(_, line)| line.from == wait || line.to == wait);
    for (index, _) in touching {
        let drawn = layout.connector(&sheet, index).unwrap();
        let mut at = Point::default();
        for segment in &drawn.segments {
            let to = match segment {
                Segment::Move(p) | Segment::Line(p) | Segment::Cubic(_, _, p) => *p,
                Segment::Close => at,
            };
            let is_first = matches!(segment, Segment::Move(_));
            let aside = (to.x - at.x).abs() > 1.;
            let in_title = at.y.max(to.y) > top + 1. && at.y.min(to.y) < strip.bottom();
            assert!(
                is_first || !(aside && in_title),
                "line {index} bends in the title"
            );
            at = to;
        }
        assert!(!strip.contains(drawn.label), "a label covers the title");
    }
}
