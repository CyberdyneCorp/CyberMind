//! The presenter view: the audience has a window with only the slide, and the
//! main window shows what the person who presents needs.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyWindowHandle, App, BorderStyle, Bounds, Context, Div, FocusHandle, MouseButton, Pixels,
    Render, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowHandle, WindowOptions, canvas,
    div, outline, px, size,
};
use web_time::Instant;

use super::Editor;
use super::stage::Stage;
use super::stage_view::{clock, stage_picture};
use crate::commands::{EDITOR_CONTEXT, MAP_CONTEXT, Run};
use crate::platform::toggle_full_screen;
use crate::ui::{Palette, hsla, icon_button};

/// A web page has only one window.
pub(super) const IS_POSSIBLE: bool = cfg!(not(target_family = "wasm"));

/// Sizes of the notes.
const NOTE_SIZES: std::ops::RangeInclusive<u32> = 12..=40;

/// The window of the audience, as the main window knows it.
pub(super) struct Screen {
    window: WindowHandle<Audience>,
    /// Where the main window shows the same slide.
    pub picture: Rc<Cell<Bounds<Pixels>>>,
}

impl Screen {
    pub fn close(&self, cx: &mut App) {
        close(self.window, cx);
    }
}

/// Later, because the window may be the one that is handling an event.
fn close(window: WindowHandle<Audience>, cx: &mut App) {
    cx.defer(move |cx| {
        // It is an error if the user closed it already.
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    });
}

/// The same place in another picture of the slide.
pub(super) fn carry(
    at: gpui::Point<Pixels>,
    from: Bounds<Pixels>,
    to: Bounds<Pixels>,
) -> gpui::Point<Pixels> {
    if from.size.width <= px(0.) {
        return at;
    }
    let scale = to.size.width / from.size.width;
    to.origin + (at - from.origin) * scale
}

/// The largest area with the shape of a slide.
fn inside(bounds: Bounds<Pixels>, slide: gpui::Size<Pixels>) -> Bounds<Pixels> {
    let (w, h) = (slide.width.max(px(1.)), slide.height.max(px(1.)));
    let scale = (bounds.size.width / w).min(bounds.size.height / h);
    Bounds::centered_at(bounds.center(), size(w * scale, h * scale))
}

/// Shows the slide and passes on what the user does here.
pub(super) struct Audience {
    editor: WeakEntity<Editor>,
    main: AnyWindowHandle,
    focus: FocusHandle,
}

impl Audience {
    fn new(
        editor: WeakEntity<Editor>,
        main: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if let Some(editor) = editor.upgrade() {
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
        }
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            this.update(cx, |this, cx| this.pass(cx, Editor::audience_closed))
                .ok();
            true
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Audience {
            editor,
            main,
            focus,
        }
    }

    /// Does something in the main window.
    fn pass(
        &self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) + 'static,
    ) {
        let (main, editor) = (self.main, self.editor.clone());
        cx.defer(move |cx| {
            let result = main.update(cx, |_, window, cx| {
                editor.update(cx, |editor, cx| act(editor, window, cx))
            });
            // Without a main window the program is about to end.
            result.ok();
        });
    }
}

impl Render for Audience {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().bg(gpui::black());
        let Some(editor) = self.editor.upgrade() else {
            return root;
        };
        let moves = editor.update(cx, |editor, _| {
            let settings = editor.stage_settings;
            editor.stage.as_mut().is_some_and(|s| s.frame(settings))
        });
        if moves {
            window.request_animation_frame();
        }
        let this = editor.read(cx);
        let Some(stage) = &this.stage else {
            return root;
        };
        let is_black = stage.is_black;
        let progress = this.stage_progress(stage, Palette::new(this.stage_theme()));
        let view = div()
            .size_full()
            .relative()
            .key_context(MAP_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let event = event.clone();
                this.pass(cx, move |editor, window, cx| {
                    editor.stage_key(&event, window, cx)
                });
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    let at = event.position;
                    this.pass(cx, move |editor, _, cx| editor.stage_clicked(at, cx));
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    let back = crate::commands::Command::Left;
                    this.pass(cx, move |editor, window, cx| editor.run(back, window, cx));
                }),
            )
            // The picture stays below the black, because its size is needed.
            .child(stage_picture(editor.clone(), true).size_full())
            .child(progress)
            .when(is_black, |view| {
                view.child(div().absolute().inset_0().bg(gpui::black()))
            });
        root.key_context(EDITOR_CONTEXT)
            .on_action(cx.listener(|this, action: &Run, _, cx| {
                let command = action.0;
                this.pass(cx, move |editor, window, cx| {
                    editor.run(command, window, cx)
                });
            }))
            .child(view)
    }
}

impl Editor {
    pub(super) fn toggle_presenter_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stage) = &mut self.stage else { return };
        if !IS_POSSIBLE {
            return;
        }
        let screen = stage.screen.take();
        self.stage_settings.presenter_view = screen.is_none();
        self.schedule_autosave(cx);
        match screen {
            Some(screen) => screen.close(cx),
            None => self.open_audience(window, cx),
        }
        cx.notify();
    }

    /// Opens the window of the audience, on another screen if there is one.
    pub(super) fn open_audience(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = window.display(cx).map(|display| display.id());
        let mut others = cx.displays().into_iter().map(|display| display.id());
        let other = others.find(|id| Some(*id) != here);
        let mut bounds = Bounds::centered(other, size(px(1280.), px(720.)), cx);
        // On the same screen it is in front and to the side: macOS does not
        // draw windows that are covered, also not in a video call.
        let shares_screen = other.is_none();
        if let Some(display) = cx.primary_display().filter(|_| shares_screen) {
            bounds.origin = display.visible_bounds().bottom_right() - bounds.size.into();
        }
        let is_full = other.is_some() && self.stage_settings.full_screen;
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Slides — CyberMind".into()),
                ..Default::default()
            }),
            window_bounds: Some(match is_full {
                true => WindowBounds::Fullscreen(bounds),
                false => WindowBounds::Windowed(bounds),
            }),
            display_id: other,
            focus: shares_screen,
            // Usually another window is active, and this one would move less
            // smoothly.
            inactive_frame_interval: None,
            app_id: Some("cybermind".into()),
            ..Default::default()
        };
        let (editor, main) = (cx.weak_entity(), window.window_handle());
        let opening = cx.open_window(options, move |window, cx| {
            cx.new(|cx| Audience::new(editor, main, window, cx))
        });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            // Not `update_in`: it takes the window that drew the editor last,
            // which may be the new one.
            cx.update(|window, cx| {
                this.update(cx, |this, cx| this.audience_opened(opened, window, cx))
            })
            .ok();
        })
        .detach();
    }

    fn audience_opened(
        &mut self,
        opened: anyhow::Result<WindowHandle<Audience>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = match opened {
            Ok(handle) => handle,
            Err(error) => {
                self.stage_settings.presenter_view = false;
                return self.show_message(format!("Could not open a second window: {error}"), cx);
            }
        };
        // The user may have changed their mind meanwhile.
        let is_wanted = self.stage_settings.presenter_view;
        let stage = self.stage.as_mut();
        let Some(stage) = stage.filter(|stage| is_wanted && stage.screen.is_none()) else {
            return close(handle, cx);
        };
        stage.screen = Some(Screen {
            window: handle,
            picture: Rc::default(),
        });
        if std::mem::take(&mut stage.enlarged) && window.is_fullscreen() {
            toggle_full_screen(window);
        }
        if cx.displays().len() > 1 {
            window.activate_window();
        }
        cx.notify();
    }

    /// The system closes that window, so this must not do it too.
    fn audience_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.on_stage(|stage| stage.screen = None);
        self.end_stage(window, cx);
    }

    /// Of the window that the audience sees.
    pub(super) fn toggle_stage_full_screen(&mut self, window: &Window, cx: &mut Context<Self>) {
        let screen = self.stage.as_ref().and_then(|stage| stage.screen.as_ref());
        let Some(audience) = screen.map(|screen| screen.window) else {
            return toggle_full_screen(window);
        };
        cx.defer(move |cx| {
            let result = audience.update(cx, |_, window, _| toggle_full_screen(window));
            // The user may just have closed it.
            result.ok();
        });
    }

    /// The main window while the audience has its own.
    pub(super) fn render_desk(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.prepare_next();
        let Some(stage) = &self.stage else {
            return div();
        };
        let width = f32::from(window.viewport_size().width);
        // Of the column with the notes.
        let side = (width * 0.34).clamp(220., 620.);
        let now = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(title("Now", palette))
            .child(
                self.stage_surface(stage, window, cx)
                    .flex_1()
                    .min_h_0()
                    .children(desk_picture(stage, palette, cx))
                    .children(stage.is_black.then(|| black_label(palette))),
            );
        let next = match &stage.next {
            Some(_) => canvas(
                {
                    let (editor, viewport) = (cx.entity(), stage.viewport.clone());
                    move |bounds, _, _| (editor, inside(bounds, viewport.get().size))
                },
                move |_, (editor, bounds), window, cx| {
                    Editor::paint_next(bounds, &editor, window, cx);
                    frame(bounds, palette, window);
                },
            )
            .size_full()
            .into_any_element(),
            None => div()
                .text_color(palette.muted)
                .child("This is the end")
                .into_any_element(),
        };
        let size = self.stage_settings.note_size as f32;
        let notes = div()
            .id("desk-notes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(10.))
            .bg(palette.raised)
            .child(self.note_content(stage, side - 32., size, palette, cx));
        let aside = div()
            .w(px(side))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(title("Next", palette))
            .child(div().flex_none().h(px(side * 9. / 16.)).child(next))
            .child(note_title(palette, cx))
            .child(notes);
        let time = div()
            .id("desk-time")
            .text_size(px(26.))
            .line_height(px(40.))
            .cursor_pointer()
            .tooltip(move |_, cx| {
                crate::ui::Tooltip::view("Start the clock again".into(), palette, cx)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.on_stage(|stage| stage.began = Instant::now());
                cx.notify();
            }))
            .child(clock(stage.began.elapsed().as_secs()));
        let below = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(time)
            .child(self.stage_bar(stage, palette, cx));
        self.stage_root(cx)
            .relative()
            .bg(hsla(self.stage_theme().background))
            .text_color(palette.text)
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(18.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(18.))
                    .child(now)
                    .child(aside),
            )
            .children(self.stage_panel(stage, palette, cx))
            .child(below)
            .child(self.stage_progress(stage, palette))
    }

    /// Lays out the slide of the next step, if it is not the one from before.
    fn prepare_next(&mut self) {
        let settings = self.stage_settings;
        let Some(stage) = &self.stage else { return };
        let index = stage.upcoming(settings).map(|(index, _)| index);
        if stage.next.as_ref().map(|(index, _)| *index) == index {
            return;
        }
        let next = index.map(|index| {
            let shot = self.shoot(&stage.slides[index], stage.viewport.get());
            (index, Rc::new(shot))
        });
        self.on_stage(|stage| stage.next = next);
    }
}

fn title(text: &'static str, palette: Palette) -> Div {
    div()
        .flex_none()
        .text_color(palette.muted)
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text)
}

/// The slide as the audience sees it, only smaller.
fn desk_picture(
    stage: &Stage,
    palette: Palette,
    cx: &Context<Editor>,
) -> Option<gpui::Canvas<Bounds<Pixels>>> {
    let picture = stage.screen.as_ref()?.picture.clone();
    let (viewport, editor) = (stage.viewport.clone(), cx.entity());
    let picture = canvas(
        move |bounds, _, _| {
            let area = inside(bounds, viewport.get().size);
            picture.set(area);
            area
        },
        move |_, bounds, window, cx| {
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                Editor::paint_stage(bounds, &editor, window, cx)
            });
            frame(bounds, palette, window);
        },
    );
    Some(picture.size_full())
}

fn frame(bounds: Bounds<Pixels>, palette: Palette, window: &mut Window) {
    window.paint_quad(outline(bounds, palette.border, BorderStyle::Solid));
}

fn black_label(palette: Palette) -> Div {
    div()
        .absolute()
        .top(px(12.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(palette.accent)
                .text_color(gpui::white())
                .child("The audience sees a black screen"),
        )
}

fn note_title(palette: Palette, cx: &Context<Editor>) -> Div {
    let resize = |icon: &'static str, hint: &'static str, by: i32| {
        let click = cx.listener(move |this: &mut Editor, _, _, cx| {
            let size = &mut this.stage_settings.note_size;
            let new = size.saturating_add_signed(by);
            *size = new.clamp(*NOTE_SIZES.start(), *NOTE_SIZES.end());
            this.schedule_autosave(cx);
            cx.notify();
        });
        icon_button(hint, icon, hint, false, palette, click)
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .child(title("Notes", palette).flex_1())
        .child(resize("minus", "Smaller Notes", -2))
        .child(resize("plus", "Larger Notes", 2))
}
