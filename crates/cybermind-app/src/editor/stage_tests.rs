//! Presents real maps in a test window.

use std::time::Duration;

use cybermind_core::diagram::Kind;
use cybermind_core::{Sheet, Structure, TopicTree};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use web_time::Instant;

use super::stage::{Arrangement, Look, Movement, Panel, Reveal, Settings};
use super::tests::{find, open_sheet, run};
use super::{Editor, Selection};
use crate::commands::Command;

fn open(cx: &mut TestAppContext) -> (Entity<Editor>, &mut VisualTestContext) {
    let tree = TopicTree::new("Root").with([
        TopicTree::new("A").with([TopicTree::new("A1"), TopicTree::new("A2")]),
        TopicTree::new("B"),
    ]);
    open_sheet(Sheet::from_tree("Test", tree), cx)
}

/// The title of the slide, and what is pointed out on it.
fn shown(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> (String, String) {
    editor.read_with(cx, |editor, _| {
        let stage = editor.stage.as_ref().expect("it is presenting");
        let title = |id| editor.current().content(id).title.clone();
        let slide = stage.slide().topic.map_or("*".to_owned(), title);
        let step = stage.current().filter(|_| stage.step > 0);
        (slide, step.map(title).unwrap_or_default())
    })
}

#[track_caller]
fn expect(editor: &Entity<Editor>, slide: &str, step: &str, cx: &mut VisualTestContext) {
    assert_eq!(shown(editor, cx), (slide.to_owned(), step.to_owned()));
}

/// Skips the way to the slide.
fn arrive(editor: &Entity<Editor>, cx: &mut VisualTestContext) {
    editor.update(cx, |editor, cx| {
        let settings = editor.stage_settings;
        editor.stage.as_mut().unwrap().arrive(settings);
        cx.notify();
    });
    cx.run_until_parked();
}

#[gpui::test]
fn going_through_a_map_and_back(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = editor.read_with(cx, |editor, _| editor.history.document().clone());
    cx.simulate_keystrokes("f5");
    expect(&editor, "Root", "", cx);
    let way = [
        ("right", "Root", "A"),
        ("space", "Root", "B"),
        ("pagedown", "A", ""),
        ("enter", "A", "A1"),
        ("down", "A", "A2"),
        ("right", "*", ""),
        // The end.
        ("right", "*", ""),
        ("left", "A", "A2"),
        ("pageup", "A", "A1"),
        ("backspace", "A", ""),
        ("up", "Root", "B"),
        ("end", "*", ""),
        ("home", "Root", ""),
        ("alt-right", "A", ""),
        ("alt-left", "Root", ""),
    ];
    for (key, slide, step) in way {
        cx.simulate_keystrokes(key);
        expect(&editor, slide, step, cx);
    }
    // Would change the map.
    cx.simulate_keystrokes("tab secondary-x secondary-z x f5");
    editor.read_with(cx, |editor, _| {
        assert!(editor.stage.is_none());
        assert_eq!(editor.history.document(), &before);
    });
}

#[gpui::test]
fn clicking_goes_on_or_into_a_topic(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    arrive(&editor, cx);
    let a = find(&editor, "A", cx);
    let at = |id, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let stage = editor.stage.as_ref().unwrap();
            let rect = stage.shot.layout.nodes[&id].rect;
            stage.camera.to_screen(rect.center(), stage.viewport.get())
        })
    };
    let b = find(&editor, "B", cx);
    let place = at(b, cx);
    cx.simulate_click(place, Modifiers::none());
    expect(&editor, "Root", "A", cx);
    let place = at(a, cx);
    cx.simulate_click(place, Modifiers::none());
    expect(&editor, "A", "", cx);
    cx.simulate_mouse_down(place, MouseButton::Right, Modifiers::none());
    expect(&editor, "Root", "B", cx);
}

#[gpui::test]
fn starting_and_ending_at_a_topic(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let a2 = find(&editor, "A2", cx);
    editor.update(cx, |editor, cx| {
        editor.select(Selection::Topics(vec![a2]), cx)
    });
    cx.simulate_keystrokes("shift-f5");
    expect(&editor, "A", "A2", cx);
    cx.simulate_keystrokes("left escape");
    let a1 = find(&editor, "A1", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.stage.is_none());
        assert_eq!(editor.primary(), Some(a1));
        assert_eq!(editor.focus, None);
    });
}

#[gpui::test]
fn escape_closes_what_is_open_first(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    cx.simulate_keystrokes("o");
    editor.read_with(cx, |editor, _| {
        let stage = editor.stage.as_ref().unwrap();
        assert_eq!(stage.panel, Some(Panel::Overview));
    });
    cx.simulate_keystrokes("escape b");
    editor.read_with(cx, |editor, _| {
        let stage = editor.stage.as_ref().unwrap();
        assert_eq!((stage.panel, stage.is_black), (None, true));
    });
    cx.simulate_keystrokes("escape");
    expect(&editor, "Root", "", cx);
    cx.simulate_keystrokes("escape");
    editor.read_with(cx, |editor, _| assert!(editor.stage.is_none()));
}

#[gpui::test]
fn the_window_returns_to_its_size(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let is_full = |cx: &mut VisualTestContext| cx.update(|window, _| window.is_fullscreen());
    run(&editor, Command::Present, cx);
    assert!(is_full(cx));
    cx.simulate_keystrokes("escape");
    assert!(!is_full(cx));
    editor.update(cx, |editor, _| editor.stage_settings.full_screen = false);
    run(&editor, Command::Present, cx);
    assert!(!is_full(cx));
}

#[gpui::test]
fn it_plays_by_itself_to_the_end(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    cx.simulate_keystrokes("p");
    let tick = |after: u64, cx: &mut VisualTestContext| {
        editor.update(cx, |editor, cx| {
            editor.stage_tick(Instant::now() + Duration::from_secs(after), cx)
        });
    };
    tick(1, cx);
    expect(&editor, "Root", "", cx);
    tick(6, cx);
    expect(&editor, "Root", "A", cx);
    // Nobody sees it.
    cx.simulate_keystrokes("b");
    tick(6, cx);
    expect(&editor, "Root", "A", cx);
    cx.simulate_keystrokes("b");
    for _ in 0..8 {
        tick(15, cx);
    }
    expect(&editor, "*", "", cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.stage.as_ref().unwrap().playing.is_none())
    });
}

#[gpui::test]
fn topics_light_up_when_it_is_their_turn(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    editor.update(cx, |editor, _| {
        editor.stage_settings.reveal = Reveal::Hidden
    });
    run(&editor, Command::Present, cx);
    let (a, b) = (find(&editor, "A", cx), find(&editor, "B", cx));
    let light = |cx: &mut VisualTestContext| {
        arrive(&editor, cx);
        editor.read_with(cx, |editor, _| {
            let stage = editor.stage.as_ref().unwrap();
            (stage.light[&a], stage.light[&b])
        })
    };
    assert_eq!(light(cx), (0., 0.));
    cx.simulate_keystrokes("right");
    assert_eq!(light(cx), (1., 0.));
    cx.simulate_keystrokes("right");
    let (first, second) = light(cx);
    assert!(0. < first && first < 1. && second == 1.);
    editor.update(cx, |editor, cx| {
        editor.change_stage(|settings| settings.reveal = Reveal::All, cx)
    });
    assert_eq!(light(cx), (1., 1.));
    cx.simulate_keystrokes("right");
    expect(&editor, "A", "", cx);
}

#[gpui::test]
fn zooming_into_a_topic_begins_where_it_was(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    arrive(&editor, cx);
    let a = find(&editor, "A", cx);
    let place = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let stage = editor.stage.as_ref().unwrap();
            let rect = stage.shot.layout.nodes[&a].rect;
            stage.camera.rect_to_screen(rect, stage.viewport.get())
        })
    };
    let before = place(cx);
    editor.update(cx, |editor, cx| editor.show_step(1, 0, cx));
    let after = place(cx);
    assert!((before.center() - after.center()).magnitude() < 1.);
    assert!((before.size.height - after.size.height).abs() < gpui::px(1.));
}

#[gpui::test]
fn a_changed_map_keeps_its_place(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    cx.simulate_keystrokes("alt-right right right");
    expect(&editor, "A", "A2", cx);
    let (a1, root) = (find(&editor, "A1", cx), find(&editor, "Root", cx));
    // Someone else edits.
    editor.update(cx, |editor, cx| {
        editor.edit(cx, |sheet| {
            sheet.remove(a1);
            let new = TopicTree::new("New").with([TopicTree::new("N")]);
            sheet.insert(root, 0, new);
        });
    });
    cx.run_until_parked();
    expect(&editor, "A", "A2", cx);
    let a = find(&editor, "A", cx);
    editor.update(cx, |editor, cx| editor.edit(cx, |sheet| sheet.remove(a)));
    cx.run_until_parked();
    // It is somewhere, and goes on.
    cx.simulate_keystrokes("right home");
    expect(&editor, "Root", "", cx);
}

#[gpui::test]
fn every_setting_can_be_drawn(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let mut diagram = Sheet::new_diagram("Flow", Kind::Flowchart);
    for title in ["Start", "End"] {
        diagram.append(diagram.root, TopicTree::new(title));
    }
    editor.update(cx, |editor, cx| editor.add_sheet(diagram, cx));
    let settings = |movement, look, reveal, arrangement| Settings {
        movement,
        look,
        reveal,
        arrangement,
        ..Settings::default()
    };
    use Arrangement::{As, Best, Map};
    let all = [
        settings(Movement::Slides, Look::Black, Reveal::Hidden, Best),
        settings(Movement::Slides, Look::Midnight, Reveal::Dimmed, Map),
        settings(
            Movement::Slides,
            Look::Light,
            Reveal::All,
            As(Structure::OrgDown),
        ),
        settings(Movement::Flight, Look::Map, Reveal::Hidden, Best),
        settings(Movement::Flight, Look::Black, Reveal::Dimmed, Best),
    ];
    for settings in all {
        editor.update(cx, |editor, _| editor.stage_settings = settings);
        for sheet in [0, 1] {
            editor.update(cx, |editor, cx| editor.show_sheet(sheet, cx));
            run(&editor, Command::Present, cx);
            // With every panel, the laser pointer and notes.
            for keys in [
                "right",
                "l",
                "n",
                "o",
                "o ,",
                "escape right right",
                "end left",
            ] {
                cx.simulate_keystrokes(keys);
                cx.run_until_parked();
                arrive(&editor, cx);
            }
            run(&editor, Command::Present, cx);
            editor.read_with(cx, |editor, _| assert!(editor.stage.is_none()));
        }
    }
}

#[gpui::test]
fn a_diagram_is_shown_shape_by_shape(cx: &mut TestAppContext) {
    let mut sheet = Sheet::new_diagram("Flow", Kind::Flowchart);
    for title in ["Start", "End"] {
        sheet.append(sheet.root, TopicTree::new(title));
    }
    let (editor, cx) = open_sheet(sheet, cx);
    run(&editor, Command::Present, cx);
    expect(&editor, "*", "", cx);
    cx.simulate_keystrokes("right");
    expect(&editor, "*", "Start", cx);
    cx.simulate_keystrokes("right right");
    expect(&editor, "*", "End", cx);
}

#[test]
fn settings_of_an_older_session_are_complete() {
    let session: super::Session = serde_json::from_str("{}").unwrap();
    assert_eq!(session.stage, Settings::default());
    let written = serde_json::to_string(&Settings::default()).unwrap();
    assert_eq!(
        serde_json::from_str::<Settings>(&written).unwrap(),
        Settings::default()
    );
}
