//! The tools AI assistants use.

use cybermind_core::{Document, Sheet, TopicId, TopicTree, tools};
use serde_json::{Value, json};

fn map() -> Document {
    let tree = TopicTree::new("Root").with([
        TopicTree::new("A").with([TopicTree::new("A1"), TopicTree::new("A2")]),
        TopicTree::new("B"),
        TopicTree::new("C"),
    ]);
    Document::from_sheet(Sheet::from_tree("S", tree))
}

fn call(document: &mut Document, name: &str, args: Value) -> String {
    let answer = tools::call(document, 0, name, args).unwrap_or_else(|e| panic!("{name}: {e:#}"));
    document.sheets[0].validate().unwrap();
    answer
}

fn text(document: &Document) -> String {
    let sheet = &document.sheets[0];
    cybermind_core::export::plain_text(sheet, sheet.root)
}

fn id(document: &Document, title: &str) -> u64 {
    let sheet = &document.sheets[0];
    let found = sheet.all().into_iter();
    let mut found = found.filter(|id| sheet.content(*id).title == title);
    found.next().unwrap().0
}

#[test]
fn an_outline_becomes_topics() {
    let mut map = map();
    let b = id(&map, "B");
    let outline = "- [ ] Buy $x^2$ (P2) `shop`\n  > two notes\n  - [Site](https://a.b)\n- Second";
    let answer = call(
        &mut map,
        "add_topics",
        json!({ "parent": b, "outline": outline }),
    );
    assert!(
        answer.contains("{todo; priority 2; labels: shop}"),
        "{answer}"
    );
    assert!(answer.contains("> two notes") && answer.contains("link: https://a.b"));
    assert!(text(&map).contains("\tB\n\t\tBuy $x^2$\n\t\t\tSite\n\t\tSecond\n"));
    let bad = json!({ "parent": b, "outline": "- $\\frac{a}$", "position": 0 });
    let answer = call(&mut map, "add_topics", bad);
    assert!(answer.contains("cannot be shown"), "{answer}");
    let first = map.sheets[0].topic(TopicId(b)).children[0];
    assert_eq!(map.sheets[0].content(first).title, "$\\frac{a}$");
}

#[test]
fn topics_are_updated_moved_and_deleted() {
    let mut map = map();
    let [a, a1, a2, b, c] = ["A", "A1", "A2", "B", "C"].map(|title| id(&map, title));
    let updates = json!({ "updates": [
        { "topic": a, "title": "Alpha", "note": "n", "task": "done", "progress": 50 },
        { "topic": b, "labels": ["x", ""], "priority": 1 },
    ] });
    let answer = call(&mut map, "update_topics", updates);
    assert!(answer.contains("Alpha  {done; 50% done}") && answer.contains("priority 1; labels: x"));
    let clear = json!({ "updates": [{ "topic": a, "note": "", "task": "none", "title": "A" }] });
    call(&mut map, "update_topics", clear);
    assert_eq!(map.sheets[0].content(TopicId(a)).note, "");

    let root = map.sheets[0].root.0;
    let args = json!({ "topics": [c, a1], "parent": root, "position": 1 });
    call(&mut map, "move_topics", args);
    assert_eq!(text(&map), "Root\n\tA\n\t\tA2\n\tC\n\tA1\n\tB\n");
    call(
        &mut map,
        "move_topics",
        json!({ "topics": [a2], "parent": root }),
    );
    call(&mut map, "delete_topics", json!({ "topics": [c, a] }));
    assert_eq!(text(&map), "Root\n\tA1\n\tB\n\tA2\n");
}

#[test]
fn lines_frames_and_sheets() {
    let mut map = map();
    let [a, b, a1] = ["A", "B", "A1"].map(|title| id(&map, title));
    call(
        &mut map,
        "connect_topics",
        json!({ "from": a1, "to": b, "title": "why" }),
    );
    call(
        &mut map,
        "group_topics",
        json!({ "topics": [a, b], "kind": "frame", "title": "F" }),
    );
    call(
        &mut map,
        "group_topics",
        json!({ "topics": [a, b], "kind": "summary", "title": "Sum" }),
    );
    call(
        &mut map,
        "set_sheet",
        json!({ "structure": "timeline", "theme": "ocean" }),
    );
    let shown = call(&mut map, "read_map", json!({}));
    for part in [
        "why",
        "Frame around",
        ": F",
        "Sum",
        "structure timeline, theme ocean",
    ] {
        assert!(shown.contains(part), "{part} in {shown}");
    }
    call(
        &mut map,
        "add_sheet",
        json!({ "title": "Two", "outline": "- X\n  - Y" }),
    );
    let second = call(&mut map, "read_map", json!({ "sheet": 2, "depth": 0 }));
    assert!(second.contains("Sheet 2: Two") && second.contains("… 1 more"));
    let found = call(&mut map, "search_topics", json!({ "text": "a1" }));
    assert!(found.starts_with("Root > A > ["), "{found}");
}

#[test]
fn mistakes_change_nothing() {
    let mut map = map();
    let before = map.clone();
    let (root, a, a1, b) = (
        id(&map, "Root"),
        id(&map, "A"),
        id(&map, "A1"),
        id(&map, "B"),
    );
    for (name, args) in [
        ("add_topics", json!({ "parent": 99, "outline": "- x" })),
        ("add_topics", json!({ "parent": a, "outline": " \n" })),
        (
            "add_topics",
            json!({ "parent": a, "outline": "- x", "extra": 1 }),
        ),
        (
            "update_topics",
            json!({ "updates": [{ "topic": a, "title": "Z" }, { "topic": 99 }] }),
        ),
        (
            "update_topics",
            json!({ "updates": [{ "topic": a, "priority": 9 }] }),
        ),
        ("move_topics", json!({ "topics": [b, a], "parent": a1 })),
        ("delete_topics", json!({ "topics": [a, root] })),
        ("connect_topics", json!({ "from": a, "to": a })),
        (
            "group_topics",
            json!({ "topics": [a1, b], "kind": "frame", "title": "" }),
        ),
        ("set_sheet", json!({ "title": "T", "theme": "nope" })),
        ("read_map", json!({ "sheet": 0 })),
        ("read_map", json!({ "sheet": 7 })),
        ("format_disk", json!({})),
    ] {
        assert!(
            tools::call(&mut map, 0, name, args.clone()).is_err(),
            "{name} {args}"
        );
        assert_eq!(map, before, "{name} {args}");
    }
}
