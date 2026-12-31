//! Drives the real editor in a test window: keys, mouse and rendering.

use cybermind_core::diagram::Kind;
use cybermind_core::layout::Link;
use cybermind_core::{Color, Content, Date, Document, Point, Sheet, Structure, TopicId, TopicTree};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px,
};

use super::diagram_tests::drag;
use super::dialogs::Dialog;
use super::drag::Drag;
use super::files::Session;
use super::inspector::Tab;
use super::rearrange::DropTarget;
use super::{Editor, Selection};
use crate::commands::{COMMANDS, Command};

fn open(cx: &mut TestAppContext) -> (Entity<Editor>, &mut VisualTestContext) {
    let tree = TopicTree::new("Root").with([
        TopicTree::new("A").with([TopicTree::new("A1"), TopicTree::new("A2")]),
        TopicTree::new("B"),
    ]);
    let mut sheet = Sheet::from_tree("Test", tree);
    sheet.structure = Structure::LogicRight;
    open_sheet(sheet, cx)
}

pub(super) fn open_sheet(
    sheet: Sheet,
    cx: &mut TestAppContext,
) -> (Entity<Editor>, &mut VisualTestContext) {
    cx.update(|cx| {
        crate::commands::bind_keys(cx);
        crate::text_input::bind_keys(cx);
    });
    let (editor, cx) = cx.add_window_view(|window, cx| {
        Editor::with_document(Document::from_sheet(sheet), Session::default(), window, cx)
    });
    settle(&editor, cx);
    (editor, cx)
}

/// Skips animations, which depend on real time.
pub(super) fn settle(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    editor.update(cx, |editor, cx| {
        if let Some(goal) = editor.camera_goal.take() {
            editor.camera = goal;
        }
        editor.relayout(false);
        editor.animated_at = None;
        cx.notify();
    });
    cx.run_until_parked();
}

fn outline(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| {
        let sheet = editor.current();
        cybermind_core::export::plain_text(sheet, sheet.root)
    })
}

pub(super) fn find(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) -> TopicId {
    editor.read_with(cx, |editor, _| {
        let sheet = editor.current();
        let mut all = sheet.all().into_iter();
        all.find(|id| sheet.content(*id).title == title)
            .unwrap_or_else(|| panic!("no topic {title}"))
    })
}

pub(super) fn screen(
    editor: &Entity<Editor>,
    title: &str,
    cx: &mut VisualTestContext,
) -> gpui::Point<gpui::Pixels> {
    let id = find(editor, title, cx);
    editor.read_with(cx, |editor, _| {
        let center = editor.layout.nodes[&id].rect.center();
        editor.camera.to_screen(center, editor.viewport.get())
    })
}

pub(super) fn click(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) {
    let at = screen(editor, title, cx);
    cx.simulate_click(at, Modifiers::none());
}

pub(super) fn run(editor: &Entity<Editor>, command: Command, cx: &mut VisualTestContext) {
    editor.update_in(cx, |editor, window, cx| editor.run(command, window, cx));
    settle(editor, cx);
}

#[gpui::test]
fn typing_an_outline_with_the_keyboard(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    cx.simulate_keystrokes("tab");
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("two");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("deep");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        outline(&editor, cx),
        "Root\n\tA\n\t\tA1\n\t\tA2\n\tB\n\t\tone\n\t\ttwo\n\t\t\tdeep\n"
    );
}

#[gpui::test]
fn adding_and_naming_a_topic_is_one_undo_step(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    click(&editor, "B", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("new");
    cx.simulate_keystrokes("enter");
    let after = outline(&editor, cx);
    assert_ne!(before, after);
    run(&editor, Command::Undo, cx);
    assert_eq!(outline(&editor, cx), before);
    run(&editor, Command::Redo, cx);
    assert_eq!(outline(&editor, cx), after);
}

#[gpui::test]
fn a_new_topic_left_empty_disappears(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    click(&editor, "B", cx);
    cx.simulate_keystrokes("tab escape");
    assert_eq!(outline(&editor, cx), before);
    editor.read_with(cx, |editor, _| assert!(editor.title_edit.is_none()));
}

#[gpui::test]
fn escape_restores_the_old_title(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    click(&editor, "A1", cx);
    cx.simulate_keystrokes("f2");
    cx.simulate_input("changed");
    assert!(outline(&editor, cx).contains("changed"));
    cx.simulate_keystrokes("escape");
    assert_eq!(outline(&editor, cx), before);
}

#[gpui::test]
fn deleting_selects_a_neighbour(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "A1", cx);
    cx.simulate_keystrokes("backspace");
    assert_eq!(outline(&editor, cx), "Root\n\tA\n\t\tA2\n\tB\n");
    let a2 = find(&editor, "A2", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(a2)));
}

#[gpui::test]
fn arrow_keys_follow_the_layout(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "Root", cx);
    for (key, expected) in [
        ("right", "A"),
        ("right", "A1"),
        ("down", "A2"),
        ("left", "A"),
        ("down", "B"),
        ("left", "Root"),
    ] {
        cx.simulate_keystrokes(key);
        let id = find(&editor, expected, cx);
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.primary(), Some(id), "{key} should reach {expected}");
        });
    }
}

#[gpui::test]
fn dragging_a_topic_onto_another_moves_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let (from, to) = (screen(&editor, "A1", cx), screen(&editor, "B", cx));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        from + point(px(20.), px(5.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), "Root\n\tA\n\t\tA2\n\tB\n\t\tA1\n");
}

/// Presses on a topic and moves the pointer far enough for a drag.
fn pick_up(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) {
    let from = screen(editor, title, cx);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    drag_to(from + point(px(9.), px(3.)), cx);
}

/// Moves the pointer and waits until the map has made room.
fn drag_to(at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    drag_with(Modifiers::none(), at, cx);
}

fn drag_with(held: Modifiers, at: gpui::Point<gpui::Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(at, MouseButton::Left, held);
    cx.executor().advance_clock(super::rearrange::REST);
    cx.run_until_parked();
}

/// The map as it is shown while topics are dragged.
fn preview(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| {
        let sheet = editor.preview.as_ref().expect("a preview");
        cybermind_core::export::plain_text(sheet, sheet.root)
    })
}

#[gpui::test]
fn a_drag_shows_the_map_as_it_will_be(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    let b = screen(&editor, "B", cx);
    pick_up(&editor, "A1", cx);
    drag_to(b, cx);

    let shown = preview(&editor, cx);
    assert_eq!(shown, "Root\n\tA\n\t\tA2\n\tB\n\t\tA1\n");
    assert_eq!(outline(&editor, cx), before, "nothing has moved yet");
    let layout = editor.read_with(cx, |editor, _| editor.layout.clone());
    let ids = ["A1", "B"].map(|title| find(&editor, title, cx));
    let [a1, b_node] = ids.map(|id| &layout.nodes[&id]);
    assert_eq!(a1.parent, Some(b_node.id));
    assert!(a1.rect.x > b_node.rect.right());

    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), shown);
    editor.read_with(cx, |editor, _| {
        assert!(editor.preview.is_none());
        let same = |id| editor.layout.nodes[&id].rect == layout.nodes[&id].rect;
        assert!(ids.into_iter().all(same), "the drop changes nothing more");
    });
    run(&editor, Command::Undo, cx);
    assert_eq!(outline(&editor, cx), before);
}

#[gpui::test]
fn a_drag_makes_room_between_topics(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let height = editor.read_with(cx, |editor, _| editor.camera.zoom) * 14.;
    let above_a = screen(&editor, "A", cx) - point(px(0.), px(height));
    pick_up(&editor, "B", cx);
    drag_to(above_a, cx);
    let shown = "Root\n\tB\n\tA\n\t\tA1\n\t\tA2\n";
    assert_eq!(preview(&editor, cx), shown);
    cx.simulate_mouse_up(above_a, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), shown);
}

/// The edge of a topic, where it would make room, is on the way to its middle.
#[gpui::test]
fn a_topic_waits_for_a_pointer_on_its_way(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    pick_up(&editor, "A1", cx);
    let above = screen(&editor, "A", cx) - point(px(0.), px(60.));
    drag_to(above, cx);
    let a = screen(&editor, "A", cx);
    for step in 0..=20 {
        let at = above + (a - above) * (step as f32 / 20.);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        assert_eq!(screen(&editor, "A", cx), a, "step {step}");
    }
    cx.simulate_mouse_up(a, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), "Root\n\tA\n\t\tA2\n\t\tA1\n\tB\n");
}

/// A mind map balances its sides again when a branch is gone, so everything
/// would move at the moment a topic is picked up.
#[gpui::test]
fn a_map_stands_still_until_the_pointer_rests_on_a_topic(cx: &mut TestAppContext) {
    let branch = |title: &str| {
        let leaves = [1, 2, 3].map(|n| TopicTree::new(format!("{title}{n}")));
        TopicTree::new(title).with(leaves)
    };
    let tree = TopicTree::new("Root").with(["A", "B", "C", "D"].map(branch));
    let (editor, cx) = open_sheet(Sheet::from_tree("Test", tree), cx);
    let before = outline(&editor, cx);
    let a = find(&editor, "A", cx);
    let others = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let is_other = |id| id != a && !editor.current().is_ancestor(a, id);
            let nodes = editor.layout.nodes.values();
            let nodes = nodes.filter(|node| is_other(node.id));
            let mut places: Vec<_> = nodes
                .map(|node| (node.id, node.rect, node.link, editor.shown[&node.id]))
                .collect();
            places.sort_by_key(|place| place.0);
            places
        })
    };
    let still = others(cx);
    let (home, passed) = (screen(&editor, "A", cx), screen(&editor, "C2", cx));
    let empty = editor.read_with(cx, |editor, _| editor.viewport.get().origin);
    let empty = empty + point(px(4.), px(4.));
    pick_up(&editor, "A", cx);
    for at in [
        home + point(px(12.), px(4.)),
        empty,
        empty + point(px(9.), px(2.)),
    ] {
        drag_to(at, cx);
        assert_eq!(others(cx), still);
    }
    // Passing a topic is no reason to move either.
    cx.simulate_mouse_move(passed, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(empty, MouseButton::Left, Modifiers::none());
    assert_eq!(others(cx), still);
    // Over its gap, the topic goes back.
    drag_to(home, cx);
    cx.simulate_mouse_up(home, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), before);
    assert_eq!(others(cx), still);
}

/// When the map goes back, another topic can come under the pointer.
#[gpui::test]
fn a_dragged_topic_is_never_put_on_another(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let dragged = find(&editor, "A1", cx);
    let corner = screen(&editor, "Root", cx) - point(px(60.), px(120.));
    pick_up(&editor, "A1", cx);
    for step in 0..400 {
        let at = corner + point(px((step * 37 % 300) as f32), px((step * 53 % 240) as f32));
        let held = Modifiers {
            alt: step % 2 == 0,
            ..Modifiers::none()
        };
        drag_with(held, at, cx);
        editor.read_with(cx, |editor, _| {
            let Drag::Topics(carried) = &editor.drag else {
                panic!("the drag goes on");
            };
            if !matches!(carried.target, DropTarget::Free | DropTarget::Place) {
                return; // It has landed.
            }
            let pointer = editor.camera.to_map(at, editor.viewport.get());
            let mut others = editor.layout.iter().filter(|node| node.id != dragged);
            assert!(
                !others.any(|node| node.rect.contains(pointer)),
                "step {step}"
            );
        });
    }
}

/// The map moves under the pointer when it makes room.
#[gpui::test]
fn a_resting_pointer_keeps_its_drop_target(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    for title in ["A2", "B", "Root"] {
        let middle = screen(&editor, title, cx);
        for step in -4..=4 {
            let at = middle + point(px(0.), px(step as f32 * 4.));
            pick_up(&editor, "A1", cx);
            drag_to(at, cx);
            let first = preview(&editor, cx);
            for jitter in [0.5, -0.5, 0.] {
                drag_to(at + point(px(jitter), px(0.)), cx);
                assert_eq!(preview(&editor, cx), first, "{title} {step}");
            }
            run(&editor, Command::Cancel, cx);
        }
    }
}

#[gpui::test]
fn a_topic_dragged_to_empty_space_follows_the_pointer(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let corner = editor.read_with(cx, |editor, _| editor.viewport.get().origin);
    pick_up(&editor, "A", cx);
    let child = find(&editor, "A1", cx);
    for (by, alt) in [(40., false), (80., false), (60., true)] {
        let at = corner + point(px(by + 60.), px(by));
        let held = Modifiers {
            alt,
            ..Modifiers::none()
        };
        drag_with(held, at, cx);
        let expected = match alt {
            false => "Root\n\tA\n\t\tA1\n\t\tA2\n\tB\n",
            true => "Root\n\tB\nA\n\tA1\n\tA2\n",
        };
        assert_eq!(preview(&editor, cx), expected);
        let id = find(&editor, "A", cx);
        editor.read_with(cx, |editor, _| {
            let pointer = editor.camera.to_map(at, editor.viewport.get());
            assert!(editor.shown[&id].contains(pointer));
            assert_eq!(editor.shown[&child], editor.layout.nodes[&child].rect);
        });
    }
}

fn hint(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> String {
    editor.read_with(cx, |editor, _| match &editor.drag {
        Drag::Topics(carried) => editor.drop_hint(carried, "Alt"),
        _ => String::new(),
    })
}

fn center(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) -> Point {
    let id = find(editor, title, cx);
    editor.read_with(cx, |editor, _| editor.layout.nodes[&id].rect.center())
}

#[gpui::test]
fn a_topic_moves_without_leaving_its_parent(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    let titles = ["Root", "A", "A1", "A2", "B"];
    let places = titles.map(|title| center(&editor, title, cx));
    let empty = screen(&editor, "B", cx) + point(px(30.), px(130.));
    pick_up(&editor, "B", cx);
    drag_to(empty, cx);
    assert_eq!(hint(&editor, cx), "Move, still in “Root” · Alt detaches");
    let shown = center(&editor, "B", cx);
    cx.simulate_mouse_up(empty, MouseButton::Left, Modifiers::none());
    settle(&editor, cx);

    assert_eq!(outline(&editor, cx), before, "the hierarchy stays");
    let moved = titles.map(|title| center(&editor, title, cx));
    assert_eq!(moved[..4], places[..4], "nothing else has moved");
    assert!(
        moved[4].distance(shown) < 0.1,
        "it stays where it was let go"
    );
    assert!(moved[4].y > places[4].y + 50.);
    let b = find(&editor, "B", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.current().floating.is_empty());
        assert_ne!(editor.layout.nodes[&b].link, Link::None);
        assert!(editor.applies(Command::ArrangeAutomatically));
    });

    run(&editor, Command::Undo, cx);
    assert_eq!(titles.map(|title| center(&editor, title, cx)), places);
    run(&editor, Command::Redo, cx);
    assert!(center(&editor, "B", cx).distance(moved[4]) < 0.1);
    click(&editor, "B", cx);
    run(&editor, Command::ArrangeAutomatically, cx);
    assert_eq!(titles.map(|title| center(&editor, title, cx)), places);
}

#[gpui::test]
fn a_topic_is_only_detached_on_purpose(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let (before, place) = (outline(&editor, cx), center(&editor, "B", cx));
    let empty = screen(&editor, "B", cx) + point(px(30.), px(130.));
    let alt = Modifiers {
        alt: true,
        ..Modifiers::none()
    };
    pick_up(&editor, "B", cx);
    drag_with(alt, empty, cx);
    assert_eq!(hint(&editor, cx), "Detach from “Root”");
    cx.simulate_mouse_up(empty, MouseButton::Left, alt);
    let b = find(&editor, "B", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.current().floating, [b]));
    run(&editor, Command::Undo, cx);
    assert_eq!(outline(&editor, cx), before);
    assert_eq!(center(&editor, "B", cx), place);

    click(&editor, "B", cx);
    run(&editor, Command::Detach, cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.current().floating, [b]));
    assert_eq!(center(&editor, "B", cx), place, "it stays where it is");
}

#[gpui::test]
fn a_drag_says_what_letting_go_does(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let (b, a2) = (screen(&editor, "B", cx), screen(&editor, "A2", cx));
    pick_up(&editor, "A1", cx);
    cx.simulate_mouse_move(b, MouseButton::Left, Modifiers::none());
    assert_eq!(hint(&editor, cx), "Move into “B”");
    let below = editor.read_with(cx, |editor, _| editor.camera.zoom) * 14.;
    let after = a2 + point(px(0.), px(below));
    cx.simulate_mouse_move(after, MouseButton::Left, Modifiers::none());
    assert_eq!(hint(&editor, cx), "Change the order in “A”");
}

#[gpui::test]
fn a_relationship_is_bent_with_the_mouse(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let [a, b] = ["A", "B"].map(|title| find(&editor, title, cx));
    editor.update(cx, |editor, cx| {
        editor.edit(cx, |sheet| {
            sheet.relate(a, b);
            sheet.relationships[0].title = "because".into();
        });
    });
    settle(&editor, cx);
    let middle = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let middle = editor.middle_of(0).unwrap();
            editor.camera.to_screen(middle, editor.viewport.get())
        })
    };
    let before = middle(cx);
    let to = before + point(px(-60.), px(90.));
    drag(before, to, cx);
    let near = |a: gpui::Point<gpui::Pixels>, b| (a - b).magnitude() < 1.;
    assert!(near(middle(cx), to));
    settle(&editor, cx);
    assert!(near(middle(cx), to), "the drop changes nothing more");
    assert!(editor.read_with(cx, |editor, _| {
        editor.applies(Command::ArrangeAutomatically)
    }));

    run(&editor, Command::Undo, cx);
    assert!(near(middle(cx), before));
    run(&editor, Command::Redo, cx);
    assert!(near(middle(cx), to));
    let bend = editor.read_with(cx, |editor, _| editor.current().relationships[0].bend);
    editor.update(cx, |editor, cx| {
        editor.edit(cx, |sheet| sheet.structure = Structure::OrgDown);
    });
    let after = editor.read_with(cx, |editor, _| editor.current().relationships[0].bend);
    assert_eq!(after, bend, "another structure keeps it");
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Relationship(0), cx)
    });
    run(&editor, Command::ArrangeAutomatically, cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.current().relationships[0].bend, None);
    });
}

/// The topic and its field, while text and equations grow at each edge.
#[gpui::test]
fn what_is_typed_stays_in_view(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    for structure in [
        Structure::LogicLeft,
        Structure::LogicRight,
        Structure::OrgDown,
    ] {
        for command in [Command::AddEquation, Command::Summary, Command::AddChild] {
            editor.update(cx, |editor, cx| {
                editor.edit(cx, |sheet| sheet.structure = structure);
            });
            settle(&editor, cx);
            click(&editor, "A1", cx);
            let place = center(&editor, "A1", cx);
            editor.update(cx, |editor, _| {
                // Each edge in turn, with the topic right beside it.
                let (w, h) = (
                    editor.viewport.get().size.width,
                    editor.viewport.get().size.height,
                );
                editor.camera.zoom = 1.2;
                let (w, h) = (f32::from(w) / 2.4 - 40., f32::from(h) / 2.4 - 30.);
                let (dx, dy) = match structure {
                    Structure::LogicLeft => (w, 0.),
                    Structure::LogicRight => (-w, 0.),
                    _ => (0., -h),
                };
                editor.camera.center = place.offset(dx, dy);
            });
            editor.update_in(cx, |editor, window, cx| editor.run(command, window, cx));
            cx.simulate_input("abcdefghijklmnopqrst + uvwxyz");
            cx.run_until_parked();
            editor.read_with(cx, |editor, _| {
                let edit = editor.title_edit.as_ref().expect("a title is typed");
                let rect = editor.layout.nodes[&edit.id].rect;
                let camera = editor.camera_goal.unwrap_or(editor.camera);
                let seen = camera.visible(editor.viewport.get());
                let field = editor.title_field(edit, rect).union(&rect);
                assert_eq!(seen.union(&field), seen, "{structure:?} {command:?}");
            });
            cx.simulate_keystrokes("escape");
            run(&editor, Command::Undo, cx);
        }
    }
}

#[test]
fn the_menu_bar_offers_only_what_does_something() {
    let names = |kind| {
        let menus = crate::commands::menus(false, kind);
        let items = menus.into_iter().flat_map(|menu| menu.items);
        let names = items.filter_map(|item| match item {
            gpui::MenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        });
        names.collect::<Vec<_>>()
    };
    let has = |kind, name: &str| names(kind).iter().any(|other| other == name);
    assert!(has(None, "Add Summary") && !has(None, "Add Branch"));
    assert!(has(Some(Kind::Flowchart), "Add Branch"));
    assert!(has(Some(Kind::Flowchart), "Add Next Shape"));
    assert!(!has(Some(Kind::Flowchart), "Add Summary"));
    assert!(!has(Some(Kind::Class), "Add Branch"));
}

#[gpui::test]
fn escape_and_lost_topics_end_a_drag(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    let (a1, b) = (find(&editor, "A1", cx), screen(&editor, "B", cx));
    let place = |editor: &Editor| editor.layout.nodes[&a1].rect;
    let old = editor.read_with(cx, |editor, _| place(editor));
    pick_up(&editor, "A1", cx);
    drag_to(b, cx);
    cx.simulate_keystrokes("escape");
    editor.read_with(cx, |editor, _| assert_eq!(place(editor), old));
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), before);

    // Such as when an assistant deletes it meanwhile.
    pick_up(&editor, "A1", cx);
    drag_to(b, cx);
    editor.update(cx, |editor, cx| editor.edit(cx, |sheet| sheet.remove(a1)));
    drag_to(b + point(px(2.), px(2.)), cx);
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
    assert_eq!(outline(&editor, cx), "Root\n\tA\n\t\tA2\n\tB\n");
}

#[gpui::test]
fn double_clicking_empty_space_adds_a_floating_topic(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let empty = editor.read_with(cx, |editor, _| {
        editor.viewport.get().origin + point(px(30.), px(30.))
    });
    cx.simulate_event(gpui::MouseDownEvent {
        position: empty,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_input("free");
    cx.simulate_keystrokes("enter");
    let id = find(&editor, "free", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.current().floating, [id]));
}

#[gpui::test]
fn double_clicking_a_topic_edits_its_title(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let position = screen(&editor, "B", cx);
    cx.simulate_event(gpui::MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_input("two words");
    cx.simulate_keystrokes("enter");
    assert!(outline(&editor, cx).ends_with("\ttwo words\n"));
}

#[gpui::test]
fn shift_drag_selects_with_a_rubber_band(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let from = screen(&editor, "A1", cx) + point(px(-45.), px(-30.));
    let to = screen(&editor, "A2", cx) + point(px(40.), px(20.));
    let shift = Modifiers::shift();
    cx.simulate_mouse_down(from, MouseButton::Left, shift);
    cx.simulate_mouse_move(to, MouseButton::Left, shift);
    cx.simulate_mouse_up(to, MouseButton::Left, shift);
    let ids = [find(&editor, "A1", cx), find(&editor, "A2", cx)];
    editor.read_with(cx, |editor, _| {
        assert!(ids.iter().all(|id| editor.is_selected(*id)));
    });
}

#[gpui::test]
fn copy_and_paste_keep_formatting(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "A", cx);
    editor.update(cx, |editor, cx| {
        editor.edit_selected(cx, |content| content.markers.star = true);
    });
    cx.simulate_keystrokes("secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("A\n\tA1\n\tA2\n"));
    click(&editor, "B", cx);
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        let pasted = editor.primary().expect("the copy is selected");
        assert!(editor.current().content(pasted).markers.star);
        assert_eq!(editor.current().subtree(pasted).len(), 3);
    });
}

#[gpui::test]
fn pasted_outlines_become_topics(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    editor.update(cx, |editor, cx| {
        editor.paste_text(Some("- x\n  - y\n- z".into()), cx);
    });
    assert!(outline(&editor, cx).ends_with("\tB\n\t\tx\n\t\t\ty\n\t\tz\n"));
}

#[gpui::test]
fn notes_are_edited_in_the_panel(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "A", cx);
    cx.simulate_keystrokes("f4");
    cx.run_until_parked();
    cx.simulate_input("first");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("second");
    let a = find(&editor, "A", cx);
    let note = editor.read_with(cx, |editor, _| editor.current().content(a).note.clone());
    assert_eq!(note, "first\nsecond");
    // Escape returns to the map, where keys mean commands again.
    cx.simulate_keystrokes("escape right");
    let a1 = find(&editor, "A1", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(a1)));
}

#[gpui::test]
fn relationships_connect_two_clicked_topics(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "A1", cx);
    cx.simulate_keystrokes("alt-j");
    click(&editor, "B", cx);
    let ends = (find(&editor, "A1", cx), find(&editor, "B", cx));
    editor.read_with(cx, |editor, _| {
        let r = &editor.current().relationships[0];
        assert_eq!((r.from, r.to), ends);
        assert_eq!(editor.selection, Selection::Relationship(0));
    });
    cx.simulate_keystrokes("delete");
    editor.read_with(cx, |editor, _| {
        assert!(editor.current().relationships.is_empty())
    });
}

#[gpui::test]
fn the_palette_finds_and_runs_commands(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    cx.simulate_keystrokes("secondary-k");
    cx.run_until_parked();
    cx.simulate_input("collapse all");
    cx.simulate_keystrokes("enter");
    let a = find(&editor, "A", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.dialog.is_none());
        assert!(editor.current().content(a).collapsed);
    });
}

#[gpui::test]
fn a_program_without_a_package_says_where_the_licences_are(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    editor.update_in(cx, |editor, window, cx| {
        editor.run(Command::Licences, window, cx)
    });
    editor.read_with(cx, |editor, _| {
        let message = editor.message.as_deref().unwrap();
        assert!(message.contains("part of the packages"), "{message}");
    });
}

#[gpui::test]
fn finding_a_hidden_topic_reveals_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::CollapseAll, cx);
    cx.simulate_keystrokes("secondary-f");
    cx.run_until_parked();
    cx.simulate_input("a2");
    cx.simulate_keystrokes("enter");
    let a2 = find(&editor, "A2", cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.primary(), Some(a2));
        assert!(editor.layout.nodes.contains_key(&a2));
    });
}

#[gpui::test]
fn a_new_map_can_be_undone(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    run(&editor, Command::DuplicateSheet, cx);
    run(&editor, Command::AddSheet, cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.sheet, 2));
    for _ in 0..2 {
        run(&editor, Command::Undo, cx);
    }
    editor.read_with(cx, |editor, _| assert_eq!(editor.sheet, 0));
    assert_eq!(outline(&editor, cx), before);
}

/// Every command in every kind of selection must leave a valid document and
/// a window that still renders.
#[gpui::test]
fn no_command_breaks_the_document(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run_every_command(&editor, &[None, Some("Root"), Some("A"), Some("A1")], cx);
}

pub(super) fn run_every_command(
    editor: &Entity<Editor>,
    titles: &[Option<&str>],
    cx: &mut VisualTestContext,
) {
    for title in titles {
        for entry in COMMANDS {
            // These open system dialogs.
            if matches!(
                entry.command,
                Command::Open | Command::Save | Command::SaveAs | Command::AddImage
            ) {
                continue;
            }
            editor.update_in(cx, |editor, window, cx| {
                editor.cancel(window, cx);
                let sheet = editor.current();
                let id = title.and_then(|title| {
                    let mut all = sheet.all().into_iter();
                    all.find(|id| sheet.content(*id).title == title)
                });
                editor.select(
                    id.map_or(Selection::None, |id| Selection::Topics(vec![id])),
                    cx,
                );
            });
            run(editor, entry.command, cx);
            editor.update_in(cx, |editor, window, cx| {
                for sheet in &editor.history.document().sheets {
                    let valid = sheet.validate();
                    assert!(valid.is_ok(), "{:?} on {title:?}: {valid:?}", entry.command);
                }
                editor.stage = None;
                editor.dialog = None;
                editor.zen = false;
                editor.finish_editing(window, cx);
                while editor.history.undo() {}
                editor.focus = None;
                editor.document_changed(cx);
            });
            settle(editor, cx);
        }
    }
}

/// Only the last of two commands would ever run.
#[test]
fn no_two_commands_have_the_same_shortcut() {
    let mut seen = std::collections::HashMap::new();
    for entry in COMMANDS {
        for keys in entry.keys {
            let other = seen.insert(*keys, entry.command);
            assert_eq!(other, None, "{keys} also means {:?}", entry.command);
        }
    }
}

#[gpui::test]
fn shortcuts_of_the_map_are_known_everywhere(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);
    cx.update(|_, cx| {
        for entry in COMMANDS.iter().filter(|entry| !entry.keys.is_empty()) {
            assert_ne!(
                super::panels::shortcut(entry.command, cx),
                "",
                "{}",
                entry.name
            );
        }
    });
}

#[gpui::test]
fn the_keyboard_works_after_clicking_a_button(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "A", cx);
    cx.update(|window, cx| window.blur(cx));
    run(&editor, Command::ToggleOutline, cx);
    cx.simulate_keystrokes("right");
    let a1 = find(&editor, "A1", cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(a1)));
}

#[gpui::test]
fn a_fitted_map_stays_fitted_when_the_space_changes(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let zoom_after = |size: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui::size(px(size), px(size * 0.7)));
        settle(&editor, cx);
        editor.read_with(cx, |editor, _| editor.camera.zoom)
    };
    let small = zoom_after(560., cx);
    let large = zoom_after(1200., cx);
    assert!(small < large, "{small} should be smaller than {large}");
    // A zoom level the user chose is kept.
    run(&editor, Command::ZoomReset, cx);
    assert_eq!(zoom_after(560., cx), 1.);
}

fn png() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let picture = image::RgbaImage::from_pixel(120, 80, image::Rgba([200, 40, 90, 255]));
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn paste_png(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, png());
    cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
    run(editor, Command::Paste, cx);
}

#[gpui::test]
fn pasting_an_image_fills_the_topic_and_then_adds_subtopics(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    paste_png(&editor, cx);
    let b = find(&editor, "B", cx);
    editor.read_with(cx, |editor, _| {
        let image = editor.current().content(b).image.clone().unwrap();
        assert_eq!((image.width, image.height), (120., 80.));
        assert!(editor.images.get(&image.data).is_some(), "it is decoded");
    });
    paste_png(&editor, cx);
    assert_eq!(
        outline(&editor, cx),
        "Root\n\tA\n\t\tA1\n\t\tA2\n\tB\n\t\tImage\n"
    );
    run(&editor, Command::Undo, cx);
    run(&editor, Command::Undo, cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.current().content(b).image.is_none());
    });
}

#[gpui::test]
fn dragging_its_corner_resizes_an_image(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    paste_png(&editor, cx);
    settle(&editor, cx);
    let b = find(&editor, "B", cx);
    let size = |editor: &Editor| {
        let image = editor.current().content(b).image.as_ref().unwrap();
        (image.width, image.height)
    };
    let (corner, zoom) = editor.read_with(cx, |editor, _| {
        let (_, corner) = editor.image_corner().expect("a corner");
        let screen = editor.camera.to_screen(corner, editor.viewport.get());
        (screen, editor.camera.zoom)
    });
    let to = corner + point(px(60. * zoom), px(40. * zoom));
    let drag = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(corner, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    };
    drag(cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(size(editor), (120., 80.), "not before the release");
        let shown = editor.layout.boxes[&b].image_area(editor.layout.nodes[&b].rect);
        assert!((shown.unwrap().w - 180.).abs() < 0.5, "{shown:?}");
    });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    editor.read_with(cx, |editor, _| {
        let (width, height) = size(editor);
        assert!((width - 180.).abs() < 0.5 && (height - 120.).abs() < 0.5);
    });
    run(&editor, Command::Undo, cx);
    editor.read_with(cx, |editor, _| assert_eq!(size(editor), (120., 80.)));

    drag(cx);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    editor.read_with(cx, |editor, _| assert_eq!(size(editor), (120., 80.)));
}

#[gpui::test]
fn a_file_that_is_no_image_changes_nothing(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let b = find(&editor, "B", cx);
    editor.update(cx, |editor, cx| {
        editor.place_image(b"plain text".to_vec(), super::pictures::Place::On(b), cx);
    });
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert!(!editor.history.can_undo());
        let message = editor.message.as_deref().unwrap();
        assert!(message.starts_with("The image was not added"), "{message}");
    });
}

#[gpui::test]
fn the_title_below_an_image_can_be_edited(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    paste_png(&editor, cx);
    cx.simulate_keystrokes("f2");
    cx.simulate_input("caption");
    cx.simulate_keystrokes("enter");
    let id = find(&editor, "caption", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.current().content(id).image.is_some());
    });
}

#[gpui::test]
fn opening_a_map_tells_what_is_not_shown(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let topic =
        |extra: &str| format!(r#"[{{"title":"S","rootTopic":{{"id":"r","title":"R"{extra}}}}}]"#);
    let with_audio = topic(r#","extensions":[{"provider":"org.xmind.ui.audionotes"}]"#);
    for (content, warned) in [(topic(""), false), (with_audio, true)] {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("content.json", options).unwrap();
        std::io::Write::write_all(&mut zip, content.as_bytes()).unwrap();
        let file = crate::platform::OpenedFile {
            name: "a.xmind".into(),
            path: None,
            bytes: zip.finish().unwrap().into_inner(),
        };
        editor.update_in(cx, |editor, window, cx| editor.opened(Ok(file), window, cx));
        settle(&editor, cx);
        editor.read_with(cx, |editor, _| {
            assert_eq!(matches!(editor.dialog, Some(Dialog::Report(_))), warned);
        });
    }
}

#[gpui::test]
fn an_equation_is_typed_into_the_title(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    run(&editor, Command::AddEquation, cx);
    cx.simulate_input("x^2");
    cx.simulate_keystrokes("enter");
    let id = find(&editor, "B $x^2$", cx);
    run(&editor, Command::Undo, cx);
    assert_eq!(find(&editor, "B", cx), id);

    run(&editor, Command::AddChild, cx);
    run(&editor, Command::AddEquation, cx);
    cx.simulate_input("\\frac{a}{b}");
    cx.simulate_keystrokes("enter");
    find(&editor, "$$\\frac{a}{b}$$", cx);
}

#[gpui::test]
fn an_equation_left_empty_leaves_nothing_behind(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    click(&editor, "B", cx);
    run(&editor, Command::AddEquation, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(outline(&editor, cx), before);
    run(&editor, Command::AddChild, cx);
    run(&editor, Command::AddEquation, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(outline(&editor, cx), before);
}

fn content(editor: &Entity<Editor>, title: &str, cx: &mut VisualTestContext) -> Content {
    let id = find(editor, title, cx);
    editor.read_with(cx, |editor, _| editor.current().content(id).clone())
}

#[gpui::test]
fn a_topic_link_is_made_with_a_click_and_followed(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    run(&editor, Command::LinkTopic, cx);
    click(&editor, "A1", cx);
    let target = find(&editor, "A1", cx);
    assert_eq!(content(&editor, "B", cx).linked_topic(), Some(target));
    // Also when the target is inside a closed topic.
    click(&editor, "A", cx);
    run(&editor, Command::ToggleCollapse, cx);
    click(&editor, "B", cx);
    run(&editor, Command::OpenLink, cx);
    editor.read_with(cx, |editor, _| assert_eq!(editor.primary(), Some(target)));
    run(&editor, Command::Delete, cx);
    assert_eq!(content(&editor, "B", cx).link, None);
}

#[gpui::test]
fn callouts_are_added_typed_selected_and_deleted(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    run(&editor, Command::AddCallout, cx);
    cx.simulate_input("Careful");
    cx.simulate_keystrokes("enter");
    assert_eq!(content(&editor, "B", cx).callouts[0].title, "Careful");
    let id = find(&editor, "B", cx);
    click(&editor, "A", cx);
    let at = editor.read_with(cx, |editor, _| {
        let layout = &editor.layout;
        let area = layout.boxes[&id].area(layout.nodes[&id].rect);
        let top = cybermind_core::geometry::pt(area.center().x, area.y + 8.);
        editor.camera.to_screen(top, editor.viewport.get())
    });
    cx.simulate_click(at, Modifiers::none());
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.selection, Selection::Callout(id, 0));
    });
    cx.simulate_keystrokes("backspace");
    assert!(content(&editor, "B", cx).callouts.is_empty());
}

#[gpui::test]
fn dates_are_typed_and_dragged_on_the_timeline(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    editor.update(cx, |editor, _| editor.tab = Tab::Markers);
    for (start, text) in [(true, "2026-03-02"), (false, "2026-03-05")] {
        editor.update_in(cx, |editor, window, cx| {
            let fields = &editor.fields;
            let field = if start { &fields.start } else { &fields.due };
            window.focus(&field.focus_handle(cx), cx);
        });
        cx.simulate_input(text);
    }
    let day = |day| Date::new(2026, 3, day);
    let dates = |c: Content| (c.start, c.due);
    assert_eq!(dates(content(&editor, "B", cx)), (day(2), day(5)));

    run(&editor, Command::Timeline, cx);
    let bar = |editor: &Entity<Editor>, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.bar_on_screen(0))
    };
    let from = bar(&editor, cx).center();
    let to = from + point(px(56.), px(0.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        from + point(px(20.), px(0.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(dates(content(&editor, "B", cx)), (day(4), day(7)));
    // The end of the bar, and all of a drag is one undo step.
    let bounds = bar(&editor, cx);
    let from = point(bounds.right() - px(2.), bounds.center().y);
    let to = from - point(px(28.), px(0.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    assert_eq!(dates(content(&editor, "B", cx)), (day(4), day(6)));
    run(&editor, Command::Undo, cx);
    run(&editor, Command::Undo, cx);
    assert_eq!(dates(content(&editor, "B", cx)), (day(2), day(5)));
    run(&editor, Command::Cancel, cx);
    editor.read_with(cx, |editor, _| assert!(editor.timeline.is_none()));
}

#[gpui::test]
fn notes_are_formatted_with_the_toolbar(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    run(&editor, Command::EditNote, cx);
    cx.simulate_input("one");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("two");
    let field = editor.read_with(cx, |editor, _| editor.fields.note.clone());
    field.update_in(cx, |field, window, cx| {
        field.select_everything(cx);
        field.mark_lines("- ", window, cx);
    });
    assert_eq!(content(&editor, "B", cx).note, "- one\n- two");
    field.update_in(cx, |field, window, cx| {
        field.select_everything(cx);
        field.mark_lines("- ", window, cx);
        field.select_everything(cx);
        field.surround("**", window, cx);
    });
    assert_eq!(content(&editor, "B", cx).note, "**one\ntwo**");
}

#[gpui::test]
fn an_own_theme_is_made_kept_and_used(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    editor.update_in(cx, |editor, window, cx| {
        editor.tab = Tab::Map;
        editor.start_own_theme(cx);
        let color = editor.fields.color.clone();
        window.focus(&color.focus_handle(cx), cx);
        color.update(cx, |field, cx| field.select_everything(cx));
    });
    cx.simulate_input("#102030");
    editor.update(cx, |editor, cx| {
        assert_eq!(editor.theme().background, Color::hex(0x102030));
        editor.keep_theme(cx);
        assert_eq!(editor.themes.len(), 1);
    });
    run(&editor, Command::Undo, cx);
    run(&editor, Command::Undo, cx);
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.current().own_theme, None);
        assert_eq!(editor.themes[0].background, Color::hex(0x102030));
    });
}

/// An assistant whose API gives these answers, one for each request.
fn pretend_assistant(
    editor: &Entity<Editor>,
    answers: &[serde_json::Value],
    cx: &mut VisualTestContext,
) {
    let api = anthropic::transport::mock::MockHttpClient::new();
    for content in answers {
        let calls = content.to_string().contains("tool_use");
        let message: anthropic::types::beta::messages::BetaMessage =
            serde_json::from_value(serde_json::json!({
                "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6",
                "content": content, "stop_reason": if calls { "tool_use" } else { "end_turn" },
                "stop_sequence": null, "usage": { "input_tokens": 1, "output_tokens": 1 },
            }))
            .unwrap();
        api.push_message_stream(message);
    }
    let agent = cybermind_agent::Agent::with_client(api.client(), &cybermind_agent::MODELS[0]);
    editor.update(cx, |editor, _| editor.assistant.agent = Some(agent));
}

fn add_topics(parent: TopicId, outline: &str) -> serde_json::Value {
    serde_json::json!([{
        "type": "tool_use", "id": "t1", "name": "add_topics",
        "input": { "parent": parent.0, "outline": outline },
    }])
}

fn said(text: &str) -> serde_json::Value {
    serde_json::json!([{ "type": "text", "text": text }])
}

#[gpui::test]
fn changes_of_the_assistant_can_be_kept_or_discarded(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    let b = find(&editor, "B", cx);
    let answers = [
        add_topics(b, "- B1\n- B2"),
        add_topics(b, "- B3"),
        said("Three ideas."),
    ];
    pretend_assistant(&editor, &answers, cx);
    run(&editor, Command::Assistant, cx);
    cx.simulate_input("Expand B");
    cx.simulate_keystrokes("enter");
    settle(&editor, cx);
    assert!(outline(&editor, cx).contains("B3"));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.marked().len(), 3);
        assert_eq!(
            editor.assistant.transcript(),
            ["Expand B", "Adding topics", "Three ideas."]
        );
    });
    // Discarding goes back in one step, and so does undoing after keeping.
    editor.update(cx, |editor, cx| editor.discard_changes(cx));
    assert_eq!(outline(&editor, cx), before);

    pretend_assistant(&editor, &answers, cx);
    editor.update(cx, |editor, cx| editor.ask("Again".into(), cx));
    settle(&editor, cx);
    editor.update(cx, |editor, cx| editor.keep_changes(cx));
    assert!(outline(&editor, cx).contains("B3"));
    assert!(editor.read_with(cx, |editor, _| editor.marked().is_empty()));
    run(&editor, Command::Undo, cx);
    assert_eq!(outline(&editor, cx), before);
}

#[gpui::test]
fn going_on_editing_keeps_the_changes_of_the_assistant(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let b = find(&editor, "B", cx);
    pretend_assistant(&editor, &[add_topics(b, "- B1"), said("Done")], cx);
    editor.update(cx, |editor, cx| editor.ask("Expand B".into(), cx));
    settle(&editor, cx);
    assert!(editor.read_with(cx, |editor, _| editor.pending.is_some()));
    editor.update(cx, |editor, cx| {
        editor.edit(cx, |sheet| sheet.sort_children(b))
    });
    // Nothing changed, so there still is a choice.
    assert!(editor.read_with(cx, |editor, _| editor.pending.is_some()));
    click(&editor, "A2", cx);
    cx.simulate_keystrokes("delete");
    settle(&editor, cx);
    assert!(editor.read_with(cx, |editor, _| editor.pending.is_none()));
    run(&editor, Command::Undo, cx);
    let text = outline(&editor, cx);
    assert!(text.contains("A2") && text.contains("B1"), "{text}");
}

#[gpui::test]
fn the_api_key_is_never_shown_or_stored(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Assistant, cx);
    let field = editor.read_with(cx, |editor, _| editor.fields.key.clone());
    cx.simulate_input("sk-ant-secret");
    cx.simulate_keystrokes("secondary-a secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, None);
    cx.simulate_keystrokes("enter");
    editor.read_with(cx, |editor, cx| {
        assert!(editor.assistant.agent.is_some());
        assert_eq!(field.read(cx).text(), "");
        let (_, session) = editor.session();
        let stored = serde_json::to_string(&session).unwrap();
        assert!(!stored.contains("secret"), "{stored}");
    });
}

#[gpui::test]
fn another_assistant_edits_the_open_map(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let b = find(&editor, "B", cx);
    let mut call = |tool: &str, args: serde_json::Value| {
        let (answer, mut result) = futures::channel::oneshot::channel();
        let tool = tool.to_owned();
        let call = crate::platform::LiveCall { tool, args, answer };
        editor.update(cx, |editor, cx| editor.live_call(call, cx));
        settle(&editor, cx);
        result.try_recv().unwrap().unwrap()
    };
    let map = call("read_map", serde_json::json!({})).unwrap();
    assert!(map.contains(&format!("[{}] B", b.0)), "{map}");
    let args = serde_json::json!({ "parent": b.0, "outline": "- From outside" });
    call("add_topics", args).unwrap();
    assert!(call("add_topics", serde_json::json!({ "parent": 99 })).is_err());
    assert!(outline(&editor, cx).contains("From outside"));
    editor.update(cx, |editor, cx| editor.discard_changes(cx));
    assert!(!outline(&editor, cx).contains("From outside"));
}

#[gpui::test]
fn opening_a_file_does_not_lose_an_unsaved_map(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    click(&editor, "B", cx);
    cx.simulate_keystrokes("delete");
    let unsaved = outline(&editor, cx);
    let bytes = Document::from_sheet(Sheet::from_tree("S", TopicTree::new("Other")))
        .to_json()
        .unwrap()
        .into_bytes();
    let file = crate::platform::OpenedFile {
        name: "other.cybermind".into(),
        path: Some("/tmp/other.cybermind".into()),
        bytes,
    };
    editor.update_in(cx, |editor, window, cx| editor.opened(Ok(file), window, cx));
    settle(&editor, cx);
    assert!(outline(&editor, cx).contains("Other"));
    run(&editor, Command::Undo, cx);
    assert_eq!(outline(&editor, cx), unsaved);
    // Saving must not write this map over the other file.
    editor.read_with(cx, |editor, _| assert_eq!(editor.path, None));
}

#[gpui::test]
fn dialogs_stay_inside_a_low_window(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    cx.simulate_resize(gpui::size(px(900.), px(420.)));
    for dialog in [Dialog::Templates, Dialog::Export, Dialog::Shortcuts] {
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| editor.open_dialog(dialog, window, cx));
        });
        cx.run_until_parked();
        let card = cx.debug_bounds("dialog").unwrap();
        let body = cx.debug_bounds("dialog-body").unwrap();
        assert!(card.bottom() <= px(420.), "{card:?}");
        assert!(body.bottom() <= card.bottom(), "{body:?} in {card:?}");
    }
}

#[gpui::test]
fn keys_of_the_map_do_nothing_behind_a_dialog(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = outline(&editor, cx);
    click(&editor, "B", cx);
    run(&editor, Command::Shortcuts, cx);
    for command in [Command::AddChild, Command::AddSibling, Command::Delete] {
        // As the menu bar does it.
        cx.dispatch_action(crate::commands::Run(command));
    }
    assert_eq!(outline(&editor, cx), before);
    let b = find(&editor, "B", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.dialog.is_some() && editor.title_edit.is_none());
        assert_eq!(editor.primary(), Some(b));
    });
}
