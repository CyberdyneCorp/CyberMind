//! Drives the editor on diagram sheets.

use cybermind_core::diagram::{Align, Kind};
use cybermind_core::{Shape, Sheet, Target, TopicId, import, mermaid};
use gpui::{ClipboardItem, Entity, Modifiers, MouseButton, Pixels, TestAppContext};
use gpui::{VisualTestContext, point, px};

use super::dialogs::Dialog;
use super::tests::{click, find, open_sheet, run, run_every_command, screen, settle};
use super::{Editor, Selection};
use crate::commands::Command;

const FLOW: &str =
    "flowchart TD\n  A[Order] --> B{Paid?}\n  B -->|yes| C[Ship]\n  B -->|no| D[Remind]\n";
const GROUPED: &str =
    "flowchart TD\n  A[One] --> B[Two]\n  subgraph G [Team]\n    C[Three]\n  end\n  B --> C\n";

fn open<'a>(text: &str, cx: &'a mut TestAppContext) -> (Entity<Editor>, &'a mut VisualTestContext) {
    let (sheet, skipped) = import::diagram(text, "Test").unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    open_sheet(sheet, cx)
}

fn sheet(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Sheet {
    editor.read_with(cx, |editor, _| editor.current().clone())
}

/// Connectors as "from > to".
fn lines(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Vec<String> {
    let sheet = sheet(editor, cx);
    let title = |id: TopicId| sheet.content(id).title.clone();
    let lines = sheet.relationships.iter();
    let lines = lines.map(|line| format!("{} > {}", title(line.from), title(line.to)));
    lines.collect()
}

fn drag(from: gpui::Point<Pixels>, to: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
    let (left, none) = (MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from, None, none);
    cx.simulate_mouse_down(from, left, none);
    cx.simulate_mouse_move(from + (to - from) * 0.5, left, none);
    cx.simulate_mouse_move(to, left, none);
    cx.simulate_mouse_up(to, left, none);
}

fn undo_steps(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> usize {
    editor.update(cx, |editor, _| {
        let steps = std::iter::from_fn(|| editor.history.undo().then_some(())).count();
        for _ in 0..steps {
            editor.history.redo();
        }
        steps
    })
}

#[gpui::test]
fn a_flowchart_is_typed_with_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open("flowchart TD\n  A[Start]\n", cx);
    click(&editor, "Start", cx);
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Check");
    cx.simulate_keystrokes("enter tab");
    cx.simulate_input("Good");
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("Bad");
    cx.simulate_keystrokes("enter");
    let expected = ["Start > Check", "Check > Good", "Check > Bad"];
    assert_eq!(lines(&editor, cx), expected);
    assert_eq!(undo_steps(&editor, cx), 3);
    // One that is left empty goes away together with its connector.
    cx.simulate_keystrokes("tab escape");
    assert_eq!(lines(&editor, cx), expected);
}

#[gpui::test]
fn dragging_places_a_shape_and_tidying_up_forgets_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let ship = find(&editor, "Ship", cx);
    let from = screen(&editor, "Ship", cx);
    let to = from + point(px(-170.), px(70.));
    drag(from, to, cx);
    settle(&editor, cx);
    let now = screen(&editor, "Ship", cx);
    let off = now - to;
    assert!(
        f32::from(off.x).abs() < 7. && f32::from(off.y).abs() < 7.,
        "{off:?}"
    );
    assert!(sheet(&editor, cx).topic(ship).position.is_some());
    assert_eq!(undo_steps(&editor, cx), 1);
    // A next shape stays near one that was placed by hand.
    click(&editor, "Ship", cx);
    cx.simulate_keystrokes("tab");
    cx.simulate_input("Done");
    cx.simulate_keystrokes("enter");
    let done = find(&editor, "Done", cx);
    assert!(sheet(&editor, cx).topic(done).position.is_some());
    run(&editor, Command::TidyUp, cx);
    let sheet = sheet(&editor, cx);
    assert!(sheet.topics.values().all(|topic| topic.position.is_none()));
}

#[gpui::test]
fn shapes_are_dragged_into_and_out_of_groups(cx: &mut TestAppContext) {
    let (editor, cx) = open(GROUPED, cx);
    let (one, team) = (find(&editor, "One", cx), find(&editor, "Team", cx));
    let at = screen(&editor, "Three", cx) + point(px(12.), px(4.));
    drag(screen(&editor, "One", cx), at, cx);
    settle(&editor, cx);
    assert_eq!(sheet(&editor, cx).topic(one).parent, Some(team));
    let out = screen(&editor, "Two", cx) + point(px(-240.), px(0.));
    drag(screen(&editor, "One", cx), out, cx);
    settle(&editor, cx);
    let sheet = sheet(&editor, cx);
    assert_eq!(sheet.topic(one).parent, Some(sheet.root));
    sheet.validate().unwrap();
}

#[gpui::test]
fn connectors_are_drawn_from_the_dots(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let dot = |title: &str, side: usize, cx: &mut VisualTestContext| {
        let id = find(&editor, title, cx);
        editor.read_with(cx, |editor, _| {
            editor
                .camera
                .to_screen(editor.dots(id)[side], editor.viewport.get())
        })
    };
    let over = screen(&editor, "Ship", cx);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    let (from, to) = (dot("Ship", 2, cx), screen(&editor, "Remind", cx));
    drag(from, to, cx);
    assert_eq!(lines(&editor, cx).last().unwrap(), "Ship > Remind");
    // On empty space, a shape is added there.
    run(&editor, Command::Cancel, cx);
    let over = screen(&editor, "Remind", cx);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    let from = dot("Remind", 2, cx);
    drag(from, from + point(px(0.), px(110.)), cx);
    cx.simulate_input("Wait");
    cx.simulate_keystrokes("enter");
    assert_eq!(lines(&editor, cx).last().unwrap(), "Remind > Wait");
}

#[gpui::test]
fn double_clicks_add_shapes_and_label_connectors(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let empty = screen(&editor, "Order", cx) + point(px(-220.), px(0.));
    let double = |at, cx: &mut VisualTestContext| {
        for click_count in [1, 2] {
            cx.simulate_event(gpui::MouseDownEvent {
                position: at,
                button: MouseButton::Left,
                click_count,
                ..Default::default()
            });
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        }
    };
    double(empty, cx);
    cx.simulate_input("Note");
    cx.simulate_keystrokes("enter");
    let note = find(&editor, "Note", cx);
    assert!(sheet(&editor, cx).topic(note).position.is_some());
    settle(&editor, cx);
    // Halfway between two shapes above each other is their connector.
    let (a, b) = (screen(&editor, "Order", cx), screen(&editor, "Paid?", cx));
    double(a + (b - a) * 0.45, cx);
    cx.simulate_input("next");
    cx.simulate_keystrokes("enter");
    assert_eq!(sheet(&editor, cx).relationships[0].title, "next");
}

#[gpui::test]
fn the_corner_changes_the_size(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    click(&editor, "Order", cx);
    let id = find(&editor, "Order", cx);
    let corner = editor.read_with(cx, |editor, _| {
        let (_, corner) = editor.corner().unwrap();
        editor.camera.to_screen(corner, editor.viewport.get())
    });
    let before = editor.read_with(cx, |editor, _| editor.layout.nodes[&id].rect);
    drag(corner, corner + point(px(40.), px(20.)), cx);
    settle(&editor, cx);
    let after = editor.read_with(cx, |editor, _| editor.layout.nodes[&id].rect);
    assert!(after.w > before.w + 30. && after.h > before.h + 15.);
    assert_eq!(undo_steps(&editor, cx), 1);
}

#[gpui::test]
fn groups_and_lanes_are_made_and_taken_apart(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let ids = vec![find(&editor, "Ship", cx), find(&editor, "Remind", cx)];
    let select = |ids: &[TopicId], cx: &mut VisualTestContext| {
        let ids = ids.to_vec();
        editor.update(cx, |editor, cx| editor.select(Selection::Topics(ids), cx));
    };
    select(&ids, cx);
    run(&editor, Command::Boundary, cx);
    cx.simulate_keystrokes("enter");
    let group = sheet(&editor, cx).topic(ids[0]).parent.unwrap();
    assert_eq!(sheet(&editor, cx).topic(group).children, ids);
    select(&[group], cx);
    run(&editor, Command::DeleteSingle, cx);
    let now = sheet(&editor, cx);
    assert!(now.get(group).is_none());
    assert_eq!(now.topic(ids[0]).parent, Some(now.root));
    assert_eq!(now.relationships.len(), 3);
    select(&ids, cx);
    run(&editor, Command::AddLane, cx);
    cx.simulate_keystrokes("enter");
    let now = sheet(&editor, cx);
    let lane = now.topic(ids[0]).parent.unwrap();
    assert_eq!(now.content(lane).style.shape, Some(Shape::Lane));
}

#[gpui::test]
fn shapes_are_aligned(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let ids = vec![find(&editor, "Order", cx), find(&editor, "Remind", cx)];
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Topics(ids.clone()), cx)
    });
    run(&editor, Command::Align(Align::Left), cx);
    let edges = editor.read_with(cx, |editor, _| {
        [ids[0], ids[1]].map(|id| editor.layout.nodes[&id].rect.x)
    });
    assert!((edges[0] - edges[1]).abs() < 0.5, "{edges:?}");
}

#[gpui::test]
fn copies_keep_their_connectors_and_other_programs_get_mermaid(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    run(&editor, Command::SelectAll, cx);
    run(&editor, Command::Copy, cx);
    let text = cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(mermaid::is_flowchart(&text), "{text}");
    run(&editor, Command::Paste, cx);
    let now = sheet(&editor, cx);
    assert_eq!((now.shapes().len(), now.relationships.len()), (8, 6));
    run(&editor, Command::Duplicate, cx);
    let now = sheet(&editor, cx);
    assert_eq!((now.shapes().len(), now.relationships.len()), (12, 9));
    now.validate().unwrap();
}

#[gpui::test]
fn pasted_mermaid_text_becomes_a_sheet(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    let text = format!("{GROUPED}  click A callback\n");
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    run(&editor, Command::Paste, cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(
            (editor.sheet, editor.history.document().sheets.len()),
            (1, 2)
        );
        let Some(Dialog::Report(report)) = &editor.dialog else {
            panic!("the line that was left out is not shown");
        };
        assert_eq!(report.skipped.len(), 1);
    });
}

#[gpui::test]
fn new_sheets_and_links_between_them(cx: &mut TestAppContext) {
    let (editor, cx) = open(FLOW, cx);
    run(&editor, Command::AddConceptMap, cx);
    let kind = sheet(&editor, cx).diagram.unwrap().kind;
    assert_eq!(kind, Kind::ConceptMap);
    run(&editor, Command::AddSheet, cx);
    assert!(!sheet(&editor, cx).is_diagram());
    run(&editor, Command::TurnIntoFlowchart, cx);
    assert!(sheet(&editor, cx).is_diagram());
    editor.update_in(cx, |editor, _, cx| editor.show_sheet(0, cx));
    click(&editor, "Ship", cx);
    editor.update_in(cx, |editor, _, cx| editor.link_to_sheet(1, cx));
    let ship = find(&editor, "Ship", cx);
    let link = sheet(&editor, cx).content(ship).link.clone();
    assert!(matches!(link, Some(Target::Sheet { .. })));
    run(&editor, Command::OpenLink, cx);
    assert_eq!(editor.read_with(cx, |editor, _| editor.sheet), 1);
}

#[gpui::test]
fn a_new_line_in_a_concept_map_waits_for_its_label(cx: &mut TestAppContext) {
    let mut map = Sheet::new_diagram("Test", Kind::ConceptMap);
    for title in ["Rain", "Floods"] {
        map.append(map.root, cybermind_core::TopicTree::new(title));
    }
    let (editor, cx) = open_sheet(map, cx);
    let ids = vec![find(&editor, "Rain", cx), find(&editor, "Floods", cx)];
    editor.update(cx, |editor, cx| editor.select(Selection::Topics(ids), cx));
    run(&editor, Command::Relationship, cx);
    cx.simulate_input("causes");
    cx.simulate_keystrokes("enter");
    assert_eq!(sheet(&editor, cx).relationships[0].title, "causes");
}

#[gpui::test]
fn no_command_breaks_a_diagram(cx: &mut TestAppContext) {
    let (editor, cx) = open(GROUPED, cx);
    run_every_command(
        &editor,
        &[None, Some("One"), Some("Three"), Some("Team")],
        cx,
    );
}
