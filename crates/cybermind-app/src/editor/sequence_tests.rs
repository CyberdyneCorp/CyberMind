//! Drives the editor on sequence diagrams.

use cybermind_core::diagram::{Fragment, Kind, Message, Part, Side};
use cybermind_core::{Document, Sheet, Target, TopicId, import, mermaid};
use gpui::{ClipboardItem, Entity, Modifiers, MouseButton, Pixels, TestAppContext};
use gpui::{VisualTestContext, point, px};

use super::diagram_tests::{drag, sheet, undo_steps};
use super::panels::how_many;
use super::tests::{click, find, open_sheet, run, run_every_command, screen, settle};
use super::{Editor, Selection};
use crate::commands::Command;

const SHOP: &str = "sequenceDiagram
  participant A as Ana
  participant S as Shop
  participant B as Bank
  A->>S: Order
  activate S
  alt Valid
    S->>B: Charge
    B-->>S: Paid
  else Expired
    S-->>A: Refused
  end
  deactivate S
  note over A,B: Done
";

fn open<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<Editor>, &'a mut VisualTestContext) {
    let (sheet, skipped) = import::diagram(text, "Test").unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    open_sheet(sheet, cx)
}

/// Every step in its order, messages as "from > to: title".
fn steps(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Vec<String> {
    let sheet = sheet(editor, cx);
    sheet.validate().unwrap();
    let title = |id: TopicId| sheet.content(id).title.clone();
    let step = |id| match sheet.part(id).unwrap() {
        Part::Message { from, to, .. } => {
            format!("{} > {}: {}", title(from), title(to), title(id))
        }
        part => format!("{}: {}", part.name(), title(id)),
    };
    sheet.steps().into_iter().map(step).collect()
}

fn participants(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Vec<String> {
    let sheet = sheet(editor, cx);
    let all = sheet.participants().into_iter();
    all.map(|id| sheet.content(id).title.clone()).collect()
}

/// Clicks the title of a fragment, at the top left of its frame.
fn click_frame(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) {
    let id = find(editor, title, cx);
    let center = screen(editor, title, cx);
    let corner = editor.read_with(cx, |editor, _| {
        let rect = editor.layout.nodes[&id].rect;
        let zoom = editor.camera.zoom;
        let (dx, dy) = (rect.w / 2. - 12., rect.h / 2. - 10.);
        center - point(px(dx * zoom), px(dy * zoom))
    });
    cx.simulate_click(corner, Modifiers::none());
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(id)));
}

/// On the lifeline of a participant, at the height of a step.
fn on_line(
    editor: &Entity<Editor>,
    participant: &str,
    step: &str,
    cx: &mut VisualTestContext,
) -> gpui::Point<Pixels> {
    let (head, step) = (screen(editor, participant, cx), screen(editor, step, cx));
    point(head.x, step.y)
}

#[gpui::test]
fn a_sequence_is_typed_with_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open("sequenceDiagram\n  participant A as Ana\n", cx);
    click(&editor, "Ana", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Shop");
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("Bank");
    cx.simulate_keystrokes("enter");
    assert_eq!(participants(&editor, cx), ["Ana", "Shop", "Bank"]);
    click(&editor, "Ana", cx);
    // Tab after a title goes on right away.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Order");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Thanks");
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("Bye");
    cx.simulate_keystrokes("enter tab");
    cx.simulate_input("More");
    cx.simulate_keystrokes("enter");
    let expected = [
        "Ana > Shop: Order",
        "Shop > Ana: Thanks",
        "Shop > Ana: Bye",
        "Ana > Shop: More",
    ];
    assert_eq!(steps(&editor, cx), expected);
    let kind = |title: &str, cx: &mut VisualTestContext| {
        let id = find(&editor, title, cx);
        match sheet(&editor, cx).part(id) {
            Some(Part::Message { kind, .. }) => kind,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(kind("Thanks", cx), Message::Reply);
    assert_eq!(kind("More", cx), Message::Call);
    assert_eq!(undo_steps(&editor, cx), 6);
    // One that is left empty goes away again.
    cx.simulate_keystrokes("enter escape");
    assert_eq!(steps(&editor, cx), expected);
    let more = find(&editor, "More", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(more)));
    cx.simulate_keystrokes("alt-up alt-right");
    assert_eq!(
        steps(&editor, cx)[2..],
        ["Ana > Bank: More", "Shop > Ana: Bye"]
    );
}

#[gpui::test]
fn arrow_keys_walk_through_the_steps(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    click(&editor, "Ana", cx);
    for (key, expected) in [
        ("right", "Shop"),
        ("right", "Bank"),
        ("down", "Charge"),
        ("down", "Paid"),
        ("down", "Expired"),
        ("up", "Paid"),
        ("left", "Shop"),
        ("down", "Order"),
        ("up", "Ana"),
    ] {
        cx.simulate_keystrokes(key);
        let id = find(&editor, expected, cx);
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.primary(), Some(id), "{key} should reach {expected}");
        });
    }
}

#[gpui::test]
fn dragging_a_step_changes_the_order(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  A->>B: 1\n  A->>B: 2\n  loop x\n  A->>B: 3\n  end\n",
        cx,
    );
    let up = screen(&editor, "1", cx) - point(px(0.), px(14.));
    drag(screen(&editor, "2", cx), up, cx);
    settle(&editor, cx);
    assert_eq!(
        steps(&editor, cx),
        ["A > B: 2", "A > B: 1", "Loop: x", "A > B: 3"]
    );
    assert_eq!(undo_steps(&editor, cx), 1);
    let into = screen(&editor, "3", cx) + point(px(0.), px(16.));
    drag(screen(&editor, "1", cx), into, cx);
    settle(&editor, cx);
    assert_eq!(
        steps(&editor, cx),
        ["A > B: 2", "Loop: x", "A > B: 3", "A > B: 1"]
    );
    let one = find(&editor, "1", cx);
    let around = find(&editor, "x", cx);
    assert_eq!(sheet(&editor, cx).topic(one).parent, Some(around));
    // Participants change places from side to side.
    let right = screen(&editor, "B", cx) + point(px(30.), px(0.));
    drag(screen(&editor, "A", cx), right, cx);
    assert_eq!(participants(&editor, cx), ["B", "A"]);
}

#[gpui::test]
fn messages_are_drawn_from_lifeline_to_lifeline(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    let from = on_line(&editor, "Bank", "Order", cx);
    let to = on_line(&editor, "Ana", "Done", cx) - point(px(0.), px(24.));
    drag(from, to, cx);
    cx.simulate_input("New");
    cx.simulate_keystrokes("enter");
    let all = steps(&editor, cx);
    assert_eq!(all[all.len() - 2], "Bank > Ana: New", "{all:?}");
    assert_eq!(undo_steps(&editor, cx), 1);
    settle(&editor, cx);
    // Pulled out of the line and let go, it goes back to its sender.
    let from = on_line(&editor, "Bank", "Order", cx);
    drag(from, from + point(px(30.), px(4.)), cx);
    cx.simulate_input("Self");
    cx.simulate_keystrokes("enter");
    assert!(steps(&editor, cx).contains(&"Bank > Bank: Self".to_owned()));
    // Where there is nobody, somebody new gets it.
    settle(&editor, cx);
    let from = on_line(&editor, "Bank", "Order", cx);
    drag(from, from + point(px(160.), px(0.)), cx);
    cx.simulate_input("Clerk");
    cx.simulate_keystrokes("enter");
    assert_eq!(participants(&editor, cx).last().unwrap(), "Clerk");
    assert!(steps(&editor, cx).contains(&"Bank > Clerk: ".to_owned()));
    // A click alone does nothing, and commands end at lifelines too.
    settle(&editor, cx);
    let count = steps(&editor, cx).len();
    let line = on_line(&editor, "Bank", "Order", cx);
    cx.simulate_click(line, Modifiers::none());
    assert_eq!(steps(&editor, cx).len(), count);
    cx.simulate_mouse_move(line + point(px(1.), px(0.)), None, Modifiers::none());
    let dot = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.lifeline_dot());
    assert!(dot(cx).is_some());
    run(&editor, Command::AddDiagram(Kind::Flowchart), cx);
    assert_eq!(dot(cx), None);
    editor.update(cx, |editor, cx| editor.show_sheet(0, cx));
    settle(&editor, cx);
    click(&editor, "Ana", cx);
    run(&editor, Command::Relationship, cx);
    let line = on_line(&editor, "Bank", "Order", cx);
    cx.simulate_click(line, Modifiers::none());
    cx.simulate_input("Hello");
    cx.simulate_keystrokes("enter");
    assert_eq!(steps(&editor, cx).last().unwrap(), "Ana > Bank: Hello");
}

fn double_click(at: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
}

#[gpui::test]
fn double_clicking_adds_what_fits_there(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    let line = on_line(&editor, "Bank", "Order", cx);
    let between = point((line.x + screen(&editor, "Shop", cx).x) * 0.5, line.y);
    double_click(between, cx);
    cx.simulate_input("Ask");
    cx.simulate_keystrokes("enter");
    assert!(steps(&editor, cx).contains(&"Shop > Bank: Ask".to_owned()));
    settle(&editor, cx);
    let above = screen(&editor, "Shop", cx) + point(px(60.), px(-50.));
    double_click(above, cx);
    cx.simulate_input("Clerk");
    cx.simulate_keystrokes("enter");
    assert_eq!(participants(&editor, cx), ["Ana", "Shop", "Clerk", "Bank"]);
}

#[gpui::test]
fn deleting_a_participant_is_one_step(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    let before = sheet(&editor, cx);
    click(&editor, "Shop", cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        steps(&editor, cx),
        ["Alternative: Valid", "Branch: Expired", "Note: Done"]
    );
    let bank = find(&editor, "Bank", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(bank)));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(sheet(&editor, cx), before);
}

#[gpui::test]
fn fragments_notes_and_activations_are_added(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  A->>B: 1\n  B->>C: 2\n  B-->>A: 3\n  A->>B: 4\n",
        cx,
    );
    click(&editor, "1", cx);
    run(&editor, Command::AddActivation, cx);
    let expected = [
        "A > B: 1",
        "Start of Activation: ",
        "B > C: 2",
        "B > A: 3",
        "End of Activation: ",
        "A > B: 4",
    ];
    // Until it answers its caller, not only until it asks somebody else.
    assert_eq!(steps(&editor, cx), expected);
    // One end does not stay without the other.
    cx.simulate_keystrokes("delete");
    assert_eq!(steps(&editor, cx).len(), 4);
    let ids = ["2", "3"].map(|title| find(&editor, title, cx));
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Topics(ids.to_vec()), cx);
    });
    cx.simulate_keystrokes("alt-b");
    cx.simulate_input("Again");
    cx.simulate_keystrokes("enter");
    assert_eq!(steps(&editor, cx)[1], "Loop: Again");
    // Loops have no branches.
    cx.simulate_keystrokes("alt-e");
    assert_eq!(steps(&editor, cx).len(), 5);
    let id = find(&editor, "Again", cx);
    editor.update(cx, |editor, cx| {
        let kind = Fragment::Alternative;
        editor.edit(cx, |sheet| sheet.set_part(id, Part::Fragment { kind }));
    });
    click(&editor, "2", cx);
    cx.simulate_keystrokes("alt-e");
    cx.simulate_input("Else");
    cx.simulate_keystrokes("enter alt-o");
    cx.simulate_input("Look");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        steps(&editor, cx),
        [
            "A > B: 1",
            "Alternative: Again",
            "B > C: 2",
            "Branch: Else",
            "Note: Look",
            "B > A: 3",
            "A > B: 4"
        ]
    );
    settle(&editor, cx);
    click_frame(&editor, "Again", cx);
    run(&editor, Command::DeleteSingle, cx);
    assert_eq!(
        steps(&editor, cx),
        ["A > B: 1", "B > C: 2", "Note: Look", "B > A: 3", "A > B: 4"]
    );
    let ids = ["A", "C"].map(|title| find(&editor, title, cx));
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Topics(ids.to_vec()), cx);
    });
    cx.simulate_keystrokes("alt-o");
    cx.simulate_input("All");
    cx.simulate_keystrokes("enter");
    let all = find(&editor, "All", cx);
    let (from, to) = (ids[0], ids[1]);
    let side = Side::Over;
    assert_eq!(
        sheet(&editor, cx).part(all),
        Some(Part::Note { side, from, to })
    );
}

#[gpui::test]
fn copies_go_after_the_original_and_to_other_sheets(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    click(&editor, "Charge", cx);
    cx.simulate_keystrokes("secondary-d");
    let all = steps(&editor, cx);
    assert_eq!(all[3..5], ["Shop > Bank: Charge", "Shop > Bank: Charge"]);
    cx.simulate_keystrokes("secondary-c");
    run(&editor, Command::AddDiagram(Kind::Sequence), cx);
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    assert_eq!(
        steps(&editor, cx),
        ["Client > Server: Request", "Shop > Bank: Charge"]
    );
    let expected = ["Client", "Server", "Shop", "Bank"];
    assert_eq!(participants(&editor, cx), expected);
}

#[gpui::test]
fn mermaid_text_becomes_the_same_sequence(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  alt a\n  loop b\n  A->>B: 1\n  end\n  else c\n  B->>A: 2\n  end\n",
        cx,
    );
    let before = steps(&editor, cx);
    run(&editor, Command::CopyMermaid, cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    cx.write_to_clipboard(ClipboardItem::new_string(copied.unwrap()));
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    settle(&editor, cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.history.document().sheets.len(), 2);
        assert_eq!(editor.sheet, 1);
        assert!(editor.dialog.is_none());
    });
    assert_eq!(steps(&editor, cx), before);
}

#[gpui::test]
fn the_format_panel_changes_steps(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    settle(&editor, cx);
    click_frame(&editor, "Valid", cx);
    settle(&editor, cx);
    for title in ["Ana", "Expired", "Done", "Order"] {
        click(&editor, title, cx);
        settle(&editor, cx);
    }
    // Every selected step changes, and those of other kinds stay.
    cx.simulate_keystrokes("secondary-a");
    editor.update(cx, |editor, cx| {
        editor.edit_parts(cx, |part| match part {
            Part::Message { from, to, .. } => {
                let kind = Message::Lost;
                Part::Message { kind, from, to }
            }
            other => other,
        });
    });
    let after = sheet(&editor, cx);
    let is_lost =
        |id| matches!(after.part(id), Some(Part::Message { kind, .. }) if kind == Message::Lost);
    let lost = after.steps().into_iter().filter(|id| is_lost(*id));
    assert_eq!(lost.count(), 4);
    assert_eq!(undo_steps(&editor, cx), 1);
    let sheet = sheet(&editor, cx);
    let bar = sheet.activations()[0].0;
    editor.update(cx, |editor, cx| editor.select_topic(bar, cx));
    settle(&editor, cx);
    editor.update_in(cx, |editor, _, cx| {
        editor.tab = super::Tab::Map;
        cx.notify();
    });
    settle(&editor, cx);
}

#[gpui::test]
fn no_command_breaks_a_sequence(cx: &mut TestAppContext) {
    let (editor, cx) = open(SHOP, cx);
    let titles = ["Ana", "Order", "Valid", "Paid", "Expired", "Done", ""];
    let titles: Vec<Option<&str>> = std::iter::once(None).chain(titles.map(Some)).collect();
    run_every_command(&editor, &titles, cx);
    let empty = Sheet::new_diagram("Empty", Kind::Sequence);
    editor.update(cx, |editor, cx| {
        editor.history = cybermind_core::History::new(Document::from_sheet(empty));
        editor.show_sheet(0, cx);
    });
    run_every_command(&editor, &[None], cx);
}

#[gpui::test]
fn shapes_and_topics_are_pasted_into_a_sequence(cx: &mut TestAppContext) {
    let (editor, cx) = open("flowchart TD\n  A[One] --> B[Two]\n", cx);
    let one = find(&editor, "One", cx);
    editor.update(cx, |editor, cx| {
        let sheet = editor.current().root;
        editor.edit(cx, |s| {
            s.edit(one, |content| {
                content.link = Some(Target::Address("x".into()))
            });
            s.get(sheet).is_some()
        });
    });
    cx.simulate_keystrokes("secondary-a secondary-c");
    run(&editor, Command::AddDiagram(Kind::Sequence), cx);
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    let now = sheet(&editor, cx);
    now.validate().unwrap();
    assert_eq!(participants(&editor, cx).len(), 4);
    assert!(mermaid::text(&now).contains("as Two"));
}

fn message(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Option<String> {
    editor.read_with(cx, |editor, _| editor.message.clone())
}

fn select(editor: &Entity<Editor>, titles: &[&str], cx: &mut VisualTestContext) {
    let ids = titles.iter().map(|title| find(editor, title, cx)).collect();
    editor.update(cx, |editor, cx| editor.select(Selection::Topics(ids), cx));
}

#[gpui::test]
fn branches_of_two_fragments_are_not_dragged_away(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  alt first\n  A->>B: 1\n  else second\n  A->>B: 2\n  end\n  alt third\n  A->>B: 3\n  else fourth\n  A->>B: 4\n  end\n",
        cx,
    );
    let before = sheet(&editor, cx);
    click(&editor, "second", cx);
    let fourth = screen(&editor, "fourth", cx);
    cx.simulate_click(fourth, Modifiers::shift());
    editor.read_with(cx, |editor, _| assert_eq!(editor.topics().len(), 2));
    drag(fourth, fourth + point(px(0.), px(26.)), cx);
    settle(&editor, cx);
    assert_eq!(sheet(&editor, cx), before);
    cx.simulate_keystrokes("alt-down alt-up");
    assert_eq!(sheet(&editor, cx), before);
    // One alone goes past the steps of its own fragment.
    click(&editor, "first", cx);
    drag(
        screen(&editor, "second", cx),
        screen(&editor, "4", cx) + point(px(0.), px(40.)),
        cx,
    );
    let all = steps(&editor, cx);
    assert_eq!(
        all[..4],
        [
            "Alternative: first",
            "A > B: 1",
            "A > B: 2",
            "Branch: second"
        ]
    );
}

#[gpui::test]
fn activations_keep_both_ends(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  A->>B: 1\n  activate B\n  B->>C: 2\n  deactivate B\n  A->>B: 3\n",
        cx,
    );
    let (_, end) = sheet(&editor, cx).activations()[0];
    editor.update(cx, |editor, cx| editor.select_topic(end, cx));
    cx.simulate_keystrokes("alt-up alt-up alt-up");
    let expected = [
        "Start of Activation: ",
        "A > B: 1",
        "End of Activation: ",
        "B > C: 2",
        "A > B: 3",
    ];
    assert_eq!(steps(&editor, cx), expected);
    let (editor, cx) = open(
        "sequenceDiagram\n  loop l\n  A->>B: 1\n  activate B\n  end\n  B-->>A: 2\n  deactivate B\n  A->>B: 3\n",
        cx,
    );
    let before = sheet(&editor, cx);
    click_frame(&editor, "l", cx);
    cx.simulate_keystrokes("secondary-c");
    cx.simulate_keystrokes("delete");
    assert_eq!(steps(&editor, cx), ["B > A: 2", "A > B: 3"]);
    assert_eq!(undo_steps(&editor, cx), 1);
    // The copy has not got one end alone either.
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    assert_eq!(sheet(&editor, cx).activations(), []);
    let all = steps(&editor, cx);
    assert!(
        !all.iter().any(|step| step.contains("Activation")),
        "{all:?}"
    );
    cx.simulate_keystrokes("secondary-z secondary-z");
    assert_eq!(sheet(&editor, cx), before);
}

#[gpui::test]
fn activations_end_in_their_branch(cx: &mut TestAppContext) {
    let (editor, cx) = open(
        "sequenceDiagram\n  A->>B: 1\n  loop l\n  A->>B: 2\n  A->>B: 3\n  end\n  A->>B: 4\n  A->>B: 5\n",
        cx,
    );
    // The last selected step is in a loop: until the end of the loop.
    select(&editor, &["1", "3"], cx);
    cx.simulate_keystrokes("alt-a");
    let all = steps(&editor, cx);
    assert_eq!(all[1], "Start of Activation: ");
    assert_eq!(all[5..7], ["End of Activation: ", "A > B: 4"]);
    let (editor, cx) = open(
        "sequenceDiagram\n  alt a\n  A->>B: one\n  A->>B: more\n  else b\n  B-->>A: two\n  end\n",
        cx,
    );
    let expected = [
        "Alternative: a",
        "A > B: one",
        "Start of Activation: ",
        "A > B: more",
        "End of Activation: ",
        "Branch: b",
        "B > A: two",
    ];
    // Neither the answer nor the selection in the other branch counts.
    for titles in [&["one"][..], &["one", "two"]] {
        select(&editor, titles, cx);
        cx.simulate_keystrokes("alt-a");
        assert_eq!(steps(&editor, cx), expected);
        cx.simulate_keystrokes("secondary-z");
    }
}

#[gpui::test]
fn too_many_nested_fragments_are_refused_with_a_message(cx: &mut TestAppContext) {
    let (begin, end) = ("loop l\n".repeat(100), "end\n".repeat(100));
    let text = format!("sequenceDiagram\n{begin}A->>B: x\n{end}opt o\nA->>B: y\nend\n");
    let (editor, cx) = open(&text, cx);
    let before = sheet(&editor, cx);
    select(&editor, &["x"], cx);
    cx.simulate_keystrokes("alt-b");
    let refused = Some("Fragments cannot be nested more than 100 deep".to_owned());
    assert_eq!(message(&editor, cx), refused);
    editor.update(cx, |editor, _| editor.message = None);
    select(&editor, &["o"], cx);
    cx.simulate_keystrokes("secondary-c");
    select(&editor, &["x"], cx);
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    assert_eq!(message(&editor, cx), refused);
    assert_eq!(sheet(&editor, cx), before);
}

#[test]
fn the_status_bar_counts_messages() {
    let sheet = |text: &str| {
        let text = format!("sequenceDiagram\n{text}");
        import::diagram(&text, "Test").unwrap().0
    };
    let one = sheet("alt a\nA->>B: 1\nactivate B\nelse b\ndeactivate B\nend\nnote over A: n");
    assert_eq!(how_many(&one), "1 message");
    assert_eq!(how_many(&sheet("A->>B: 1\nA->>B: 2")), "2 messages");
    let map = Document::default();
    assert_eq!(how_many(&map.sheets[0]), "1 topic");
}
