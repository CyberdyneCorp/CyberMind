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

// ---- presenter view ------------------------------------------------------

/// Starts with a window for the audience, and returns that window.
fn with_audience(editor: &Entity<Editor>, cx: &mut VisualTestContext) -> VisualTestContext {
    let main = cx.update(|window, _| window.window_handle());
    run(editor, Command::Present, cx);
    cx.simulate_keystrokes("v");
    cx.run_until_parked();
    let windows = cx.update(|_, cx| cx.windows());
    let other = windows.into_iter().find(|window| *window != main);
    VisualTestContext::from_window(other.expect("there is a second window"), cx)
}

fn count_windows(cx: &mut VisualTestContext) -> usize {
    cx.run_until_parked();
    cx.update(|_, cx| cx.windows().len())
}

#[gpui::test]
fn the_audience_has_its_own_window(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let mut audience = with_audience(&editor, cx);
    // The large slide is over there.
    assert!(!cx.update(|window, _| window.is_fullscreen()));
    cx.simulate_keystrokes("right");
    expect(&editor, "Root", "A", cx);
    audience.simulate_keystrokes("pagedown");
    expect(&editor, "Root", "B", cx);
    audience.simulate_keystrokes("right");
    expect(&editor, "A", "", cx);
    let place = gpui::point(gpui::px(3.), gpui::px(3.));
    audience.simulate_click(place, Modifiers::none());
    expect(&editor, "A", "A1", cx);
    audience.simulate_keystrokes("escape");
    assert_eq!(count_windows(cx), 1);
    editor.read_with(cx, |editor, _| assert!(editor.stage.is_none()));
    // It is remembered.
    cx.simulate_keystrokes("f5");
    assert_eq!(count_windows(cx), 2);
    cx.simulate_keystrokes("v");
    assert_eq!(count_windows(cx), 1);
    expect(&editor, "Root", "", cx);
}

#[gpui::test]
fn closing_the_window_of_the_audience_ends_it(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let mut audience = with_audience(&editor, cx);
    assert!(audience.simulate_close());
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| assert!(editor.stage.is_none()));
}

#[gpui::test]
fn the_picture_for_the_presenter_is_the_slide(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let audience = with_audience(&editor, cx);
    audience.simulate_resize(gpui::size(gpui::px(800.), gpui::px(800.)));
    cx.run_until_parked();
    arrive(&editor, cx);
    let a = find(&editor, "A", cx);
    let place = editor.read_with(cx, |editor, _| {
        let stage = editor.stage.as_ref().unwrap();
        let slide = stage.viewport.get();
        let picture = stage.screen.as_ref().unwrap().picture.get();
        assert_eq!(slide.size.width, gpui::px(800.));
        assert!((picture.size.width - picture.size.height).abs() < gpui::px(0.1));
        let center = stage.shot.layout.nodes[&a].rect.center();
        let at = stage.camera.to_screen(center, slide);
        super::presenter::carry(at, slide, picture)
    });
    cx.simulate_click(place, Modifiers::none());
    expect(&editor, "A", "", cx);
}

// ---- pen and controls ----------------------------------------------------

#[gpui::test]
fn lines_stay_on_their_slide(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    let before = editor.read_with(cx, |editor, _| editor.history.document().clone());
    run(&editor, Command::Present, cx);
    arrive(&editor, cx);
    let count = |cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| {
            let stage = editor.stage.as_ref().unwrap();
            stage
                .ink
                .items(stage.current_page(editor.stage_settings))
                .len()
        })
    };
    let draw = |cx: &mut VisualTestContext| {
        let at = |x: f32| gpui::point(gpui::px(x), gpui::px(200.));
        cx.simulate_mouse_down(at(100.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(150.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(at(150.), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(at(300.), None, Modifiers::none());
    };
    cx.simulate_keystrokes("d");
    draw(cx);
    draw(cx);
    assert_eq!(count(cx), 2);
    // Drawing does not turn the page.
    expect(&editor, "Root", "", cx);
    cx.simulate_keystrokes("alt-right");
    assert_eq!(count(cx), 0);
    draw(cx);
    cx.simulate_keystrokes("e");
    assert_eq!(count(cx), 0);
    cx.simulate_keystrokes("alt-left secondary-z");
    assert_eq!(count(cx), 1);
    // Puts the pen away first.
    cx.simulate_keystrokes("escape");
    expect(&editor, "Root", "", cx);
    cx.simulate_keystrokes("escape");
    editor.read_with(cx, |editor, _| {
        assert!(editor.stage.is_none());
        assert_eq!(editor.history.document(), &before);
    });
}

#[gpui::test]
fn controls_stay_under_the_pointer(cx: &mut TestAppContext) {
    let (editor, cx) = open(cx);
    run(&editor, Command::Present, cx);
    let rest = |cx: &mut VisualTestContext| {
        editor.update(cx, |editor, cx| {
            editor.stage.as_mut().unwrap().pointer_moved -= Duration::from_secs(60);
            cx.notify();
        });
        cx.run_until_parked();
        editor.read_with(cx, |editor, _| {
            editor.stage.as_ref().unwrap().shows_controls()
        })
    };
    let size = cx.update(|window, _| window.viewport_size());
    let bar = gpui::point(size.width / 2., size.height - gpui::px(40.));
    cx.simulate_mouse_move(bar, None, Modifiers::none());
    assert!(rest(cx));
    cx.simulate_mouse_move(gpui::point(bar.x, bar.y / 2.), None, Modifiers::none());
    assert!(!rest(cx));
}
