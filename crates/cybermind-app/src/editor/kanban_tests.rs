//! The task board in the real editor: keys, mouse, undo and exports.

use std::rc::Rc;

use cybermind_core::export::Format;
use cybermind_core::kanban::Grouping;
use cybermind_core::{Date, Markers, Primitive, Sheet, TopicTree};
use gpui::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point, px,
};

use super::tests::{find, open_sheet, run, run_every_command, settle};
use super::{Editor, Selection};
use crate::commands::Command;

fn task(title: &str, done: bool, labels: &[&str]) -> TopicTree {
    let mut tree = TopicTree::new(title);
    tree.content.markers.task = Some(done);
    tree.content.labels = labels.iter().map(|label| label.to_string()).collect();
    tree
}

fn open(cx: &mut TestAppContext) -> (Entity<Editor>, &mut VisualTestContext) {
    let mut closed = TopicTree::new("Closed").with([task("Hidden", true, &["@Ben"])]);
    closed.content.collapsed = true;
    let tree = TopicTree::new("Root").with([
        task("Shared", false, &["@Ana", "text", "@Ben"]),
        task("Free", false, &[]),
        closed,
        TopicTree::new("Contact"),
    ]);
    let mut sheet = Sheet::from_tree("Test", tree);
    let contact = *sheet.topic(sheet.root).children.last().unwrap();
    sheet.edit(contact, |content| content.labels = vec!["@Cleo".into()]);
    open_sheet(sheet, cx)
}

/// Titles of the cards with their columns, such as `Ana: Shared`.
fn cards(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> Vec<String> {
    let cards = editor.read_with(cx, |editor, _| editor.cards_on_screen());
    let named = cards
        .iter()
        .map(|(column, title, _)| format!("{column}: {title}"));
    named.collect()
}

fn card(
    editor: &Entity<Editor>,
    column: &str,
    title: &str,
    cx: &mut VisualTestContext,
) -> Bounds<Pixels> {
    let cards = editor.read_with(cx, |editor, _| editor.cards_on_screen());
    let mut cards = cards.into_iter();
    let found = cards.find(|(c, t, _)| c == column && t == title);
    found
        .unwrap_or_else(|| panic!("no card {title} in {column}"))
        .2
}

fn drag(cx: &mut VisualTestContext, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    for part in [0.3, 0.7, 1.] {
        let at = from + point((to.x - from.x) * part, (to.y - from.y) * part);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
}

fn labels(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) -> Vec<String> {
    let id = find(editor, title, cx);
    editor.read_with(cx, |editor, _| editor.current().content(id).labels.clone())
}

fn markers(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) -> Markers {
    let id = find(editor, title, cx);
    editor.read_with(cx, |editor, _| editor.current().content(id).markers.clone())
}

#[gpui::test]
fn dragging_a_card_to_done_finishes_the_task(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    cx.simulate_keystrokes("f3");
    assert_eq!(
        cards(&editor, cx),
        ["To do: Shared", "To do: Free", "Done: Hidden"]
    );
    let from = card(&editor, "To do", "Shared", cx).center();
    let to = card(&editor, "Done", "Hidden", cx).center();
    drag(cx, from, to);
    assert_eq!(
        cards(&editor, cx),
        ["To do: Free", "Done: Shared", "Done: Hidden"]
    );
    let after = markers(&editor, "Shared", cx);
    assert_eq!((after.task, after.progress), (Some(true), Some(8)));
    // All of a drag is one step.
    run(&editor, Command::Undo, cx);
    assert_eq!(markers(&editor, "Shared", cx).task, Some(false));
    assert_eq!(markers(&editor, "Shared", cx).progress, None);
    assert!(!editor.read_with(cx, |editor, _| editor.history.can_undo()));
}

#[gpui::test]
fn a_drag_that_goes_nowhere_changes_nothing(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Board, cx);
    let from = card(&editor, "To do", "Shared", cx).center();
    // To another card of the same column, out of the board, and only a click.
    let free = card(&editor, "To do", "Free", cx).center();
    for to in [free, point(from.x, px(5.)), from] {
        drag(cx, from, to);
    }
    // Escape gives up a drag, and does not close the board.
    let done = card(&editor, "Done", "Hidden", cx).center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(done, MouseButton::Left, Modifiers::none());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(done, MouseButton::Left, Modifiers::none());
    editor.read_with(cx, |editor, _| {
        assert!(editor.board.is_some() && !editor.history.can_undo());
    });
    run(&editor, Command::Cancel, cx);
    assert!(editor.read_with(cx, |editor, _| editor.board.is_none()));
}

#[gpui::test]
fn a_task_is_given_to_someone_else(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::GroupCards(Grouping::Person), cx);
    assert_eq!(
        cards(&editor, cx),
        ["Ana: Shared", "Ben: Shared", "Ben: Hidden", "Nobody: Free"]
    );
    // Cleo has no task yet; her column is between Ben's and the last one.
    let from = card(&editor, "Ana", "Shared", cx).center();
    let step = card(&editor, "Ben", "Shared", cx).center().x - from.x;
    drag(cx, from, point(from.x + step * 2., from.y));
    assert_eq!(labels(&editor, "Shared", cx), ["@Cleo", "text", "@Ben"]);
}

#[gpui::test]
fn cards_are_chosen_and_moved_with_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::GroupCards(Grouping::Person), cx);
    editor.update(cx, |editor, cx| editor.select(Selection::None, cx));
    let shared = find(&editor, "Shared", cx);
    cx.simulate_keystrokes("down");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.primary()),
        Some(shared)
    );
    // Her column stays, so that the card can go back.
    cx.simulate_keystrokes("alt-right alt-right");
    assert_eq!(labels(&editor, "Shared", cx), ["text", "@Cleo"]);
    cx.simulate_keystrokes("alt-left alt-left");
    assert_eq!(labels(&editor, "Shared", cx), ["text", "@Ana"]);
    cx.simulate_keystrokes("alt-left right down");
    let hidden = find(&editor, "Hidden", cx);
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.primary()),
        Some(hidden)
    );
    // Past Cleo, who has nothing to do.
    cx.simulate_keystrokes("right");
    let free = find(&editor, "Free", cx);
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.primary()),
        Some(free)
    );
    for _ in 0..4 {
        run(&editor, Command::Undo, cx);
    }
    assert_eq!(labels(&editor, "Shared", cx), ["@Ana", "text", "@Ben"]);
    assert!(!editor.read_with(cx, |editor, _| editor.history.can_undo()));
}

#[gpui::test]
fn a_double_click_shows_the_topic_in_the_map(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Board, cx);
    let at = card(&editor, "Done", "Hidden", cx).center();
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    }
    let hidden = find(&editor, "Hidden", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.board.is_none() && editor.layout.nodes.contains_key(&hidden));
        assert_eq!(editor.primary(), Some(hidden));
    });
}

/// Titles were typed out of sight when the branch of a task was closed.
#[gpui::test]
fn a_title_in_a_closed_branch_is_edited_where_it_can_be_seen(cx: &mut TestAppContext) {
    for view in [Command::Timeline, Command::Board] {
        let (editor, cx) = open(cx);
        let hidden = find(&editor, "Hidden", cx);
        editor.update(cx, |editor, cx| {
            editor.history.change(|document| {
                let start = Date::new(2026, 3, 2);
                document.sheets[0].edit(hidden, |content| content.start = start);
            });
            editor.select(Selection::Topics(vec![hidden]), cx);
        });
        run(&editor, view, cx);
        cx.simulate_keystrokes("f2");
        settle(&editor, cx);
        assert!(editor.read_with(cx, |e, _| e.layout.nodes.contains_key(&hidden)));
        cx.simulate_input("Seen");
        cx.simulate_keystrokes("enter");
        find(&editor, "Seen", cx);
        // Opening the branch and typing undo together.
        run(&editor, Command::Undo, cx);
        find(&editor, "Hidden", cx);
        assert!(!editor.read_with(cx, |e, _| e.layout.nodes.contains_key(&hidden)));
    }
}

/// All selected cards had the same frame, although one of them moves.
#[gpui::test]
fn the_card_that_moves_has_a_frame_of_its_own(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::GroupCards(Grouping::Person), cx);
    let frames = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let view = editor.board.as_ref().unwrap();
            let marks = editor.board_marks(view, &editor.board_of(view));
            let strong = |mark: &&Primitive| {
                matches!(mark, Primitive::Rect { stroke: Some(stroke), .. }
                    if stroke.color == editor.accent())
            };
            (marks.iter().filter(strong).count(), marks.len())
        })
    };
    run(&editor, Command::SelectAll, cx);
    assert_eq!(frames(cx), (1, 4));
    // One topic with two cards.
    let at = card(&editor, "Ben", "Shared", cx).center();
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(frames(cx), (1, 2));
}

#[gpui::test]
fn the_board_is_computed_only_after_a_change(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Board, cx);
    let board = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            editor.board_of(editor.board.as_ref().unwrap())
        })
    };
    let first = board(cx);
    let at = card(&editor, "Done", "Hidden", cx).center();
    cx.simulate_keystrokes("down");
    cx.simulate_click(at, Modifiers::none());
    assert!(Rc::ptr_eq(&first, &board(cx)));
    let closed = find(&editor, "Closed", cx);
    editor.update(cx, |editor, cx| editor.focus_on(Some(closed), cx));
    assert_eq!(cards(&editor, cx), ["Done: Hidden"]);
    editor.update(cx, |editor, cx| editor.focus_on(None, cx));
    assert_eq!(cards(&editor, cx).len(), 3);
    run(&editor, Command::GroupCards(Grouping::Label), cx);
    assert_eq!(cards(&editor, cx)[0], "text: Shared");
}

#[gpui::test]
fn exports_have_the_columns_on_screen(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let text = |cx: &mut VisualTestContext| {
        editor.update(cx, |editor, cx| {
            editor.copy_export(Format::MermaidKanban, cx)
        });
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap()
    };
    assert!(text(cx).contains("[\"In progress\"]"));
    run(&editor, Command::GroupCards(Grouping::Label), cx);
    assert!(text(cx).contains("[\"No label\"]"));
}

#[gpui::test]
fn no_command_breaks_the_board(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    for by in Grouping::ALL {
        // Escape before each command would close the board.
        for entry in crate::commands::COMMANDS {
            if matches!(
                entry.command,
                Command::Open | Command::Save | Command::SaveAs | Command::AddImage
            ) {
                continue;
            }
            editor.update_in(cx, |editor, window, cx| {
                editor.group_cards(by, cx);
                editor.select(Selection::None, cx);
                editor.run(Command::GoToRoot, window, cx);
            });
            run(&editor, entry.command, cx);
            editor.update_in(cx, |editor, window, cx| {
                for sheet in &editor.history.document().sheets {
                    let valid = sheet.validate();
                    assert!(valid.is_ok(), "{:?}: {valid:?}", entry.command);
                }
                assert!(editor.board.is_none() || editor.timeline.is_none());
                (editor.stage, editor.dialog, editor.zen) = (None, None, false);
                editor.finish_editing(window, cx);
                while editor.history.undo() {}
                editor.focus = None;
                editor.document_changed(cx);
            });
            settle(&editor, cx);
        }
    }
    run_every_command(&editor, &[Some("Shared"), Some("Hidden")], cx);
}

#[gpui::test]
fn boards_without_tasks_and_of_diagrams(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(
        &editor,
        Command::AddDiagram(cybermind_core::diagram::Kind::Flowchart),
        cx,
    );
    run(&editor, Command::Board, cx);
    assert!(cards(&editor, cx).is_empty());
    // The board stays when the first task appears on it.
    run(&editor, Command::ToggleTask, cx);
    assert_eq!(cards(&editor, cx), ["To do: Start"]);
    cx.simulate_keystrokes("alt-right");
    assert_eq!(cards(&editor, cx), ["In progress: Start"]);
    run(&editor, Command::PreviousSheet, cx);
    assert!(editor.read_with(cx, |editor, _| editor.board.is_none()));
}

#[gpui::test]
fn a_card_that_changes_its_column_stays_in_view(cx: &mut TestAppContext) {
    let tasks = (1..=5).map(|priority| {
        let mut tree = task(&format!("P{priority}"), false, &[]);
        tree.content.markers.priority = Some(priority);
        tree
    });
    let tree = TopicTree::new("Root").with(tasks);
    let (editor, cx) = open_sheet(Sheet::from_tree("Test", tree), cx);
    run(&editor, Command::GroupCards(Grouping::Priority), cx);
    cx.simulate_resize(gpui::size(px(900.), px(500.)));
    settle(&editor, cx);
    run(&editor, Command::GoToRoot, cx);
    let first = find(&editor, "P1", cx);
    editor.update(cx, |editor, cx| {
        assert_eq!(editor.primary(), Some(first));
        editor.edit(cx, |sheet| {
            sheet.edit(first, |content| content.markers.priority = Some(5));
        });
    });
    settle(&editor, cx);
    let cards = editor.read_with(cx, |editor, _| editor.cards_on_screen());
    let (_, _, card) = cards
        .into_iter()
        .find(|(_, title, _)| title == "P1")
        .unwrap();
    let board = editor.read_with(cx, |editor, _| editor.board.as_ref().unwrap().bounds());
    assert!(
        card.left() >= board.left() && card.right() <= board.right(),
        "{card:?} {board:?}"
    );
}
