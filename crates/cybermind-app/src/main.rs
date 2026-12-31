//! CyberMind, a mind map editor for desktop and web on one codebase.

// Without this, Windows opens a console next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod commands;
mod editor;
mod platform;
mod text_input;
mod ui;

use std::borrow::Cow;
use std::path::PathBuf;

use futures::Stream;
#[cfg(not(target_family = "wasm"))]
use futures::StreamExt;
use gpui::prelude::*;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};

use editor::{Editor, Session};

fn main() {
    let app = platform::application().with_assets(assets::Assets);
    #[cfg(not(target_family = "wasm"))]
    let files = platform::opened_files(&app);
    #[cfg(target_family = "wasm")]
    let files = futures::stream::pending();
    app.run(|cx| start(files, cx));
}

fn start(files: impl Stream<Item = PathBuf> + 'static, cx: &mut App) {
    let fonts = cybermind_core::font::ALL.map(Cow::Borrowed);
    cx.text_system()
        .add_fonts(fonts.into())
        .expect("the bundled fonts are valid");
    #[cfg(target_os = "macos")]
    platform::show_icon_in_dock();
    commands::bind_keys(cx);
    text_input::bind_keys(cx);
    cx.on_action(|_: &commands::Quit, cx| cx.quit());
    cx.set_menus(commands::menus(platform::account().is_some()));

    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("CyberMind".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1360.), px(860.)),
            cx,
        ))),
        window_min_size: Some(size(px(640.), px(420.))),
        // Linux finds the icon of the window in the menu entry with this name.
        app_id: Some("cybermind".into()),
        ..Default::default()
    };
    cx.spawn(async move |cx| {
        let session = Session::load().await;
        let window = cx.update(|cx| {
            cx.open_window(options, |window, cx| {
                cx.new(|cx| Editor::new(session, window, cx))
            })
        });
        let window = window.await.expect("the main window opens");
        #[cfg(not(target_family = "wasm"))]
        if let Some(path) = std::env::args_os().nth(1) {
            let opened = platform::read_file(path.as_ref());
            window
                .update(cx, |editor, window, cx| editor.opened(opened, window, cx))
                .ok();
        }
        cx.update(|cx| {
            cx.activate(true);
            // The program ends with its main window. The one for an audience
            // cannot be used alone.
            let main = window.window_id();
            cx.on_window_closed(move |cx, closed| {
                if closed == main {
                    cx.quit();
                }
            })
            .detach();
        });
        #[cfg(not(target_family = "wasm"))]
        {
            let mut files = std::pin::pin!(files);
            while let Some(path) = files.next().await {
                let opened = platform::read_file(&path);
                let shown = window.update(cx, |editor, window, cx| {
                    editor.opened(opened, window, cx);
                });
                if shown.is_err() {
                    break;
                }
            }
        }
        #[cfg(target_family = "wasm")]
        let _ = (window, files);
    })
    .detach();
}
