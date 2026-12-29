//! New versions of the app.

use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, div, px};

use super::Editor;
use super::dialogs::Dialog;
use crate::platform::{self, Release};
use crate::ui::{Palette, chip, icon, row};

#[derive(Default)]
pub(super) struct Updates {
    /// Look for new versions at every start.
    pub automatic: bool,
    found: Option<Release>,
    installing: bool,
}

impl Updates {
    pub fn new(automatic: bool) -> Self {
        Updates {
            automatic,
            ..Updates::default()
        }
    }
}

impl Editor {
    /// `asked` is false for the check at the start, which stays silent unless
    /// it finds something.
    pub(super) fn check_for_updates(&mut self, asked: bool, cx: &mut Context<Self>) {
        let Some(check) = platform::find_update() else {
            if asked {
                self.show_message("This version of CyberMind does not update itself", cx);
            }
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = check.await;
            this.update(cx, |this, cx| match found {
                Ok(Some(release)) => {
                    this.updates.found = Some(release);
                    if asked {
                        this.dialog = Some(Dialog::Update);
                    }
                    cx.notify();
                }
                Ok(None) if asked => this.show_message("This is the newest version", cx),
                Err(error) if asked => {
                    this.show_message(format!("The check for updates failed: {error:#}"), cx);
                }
                Ok(None) | Err(_) => {}
            })
            .ok();
        })
        .detach();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.updates.found.clone() else {
            return;
        };
        self.updates.installing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let installed = platform::install_update(release).await;
            let program = match installed {
                Ok(program) => program,
                Err(error) => {
                    this.update(cx, |this, cx| {
                        this.updates.installing = false;
                        this.show_message(format!("The update failed: {error:#}"), cx);
                    })
                    .ok();
                    return;
                }
            };
            // The open map has to be there again after the restart.
            let Ok(session) = this.read_with(cx, |this, _| this.session_text()) else {
                return;
            };
            let stored = match session {
                Ok(text) => platform::store_session(text).await,
                Err(error) => Err(error),
            };
            this.update(cx, |this, cx| {
                this.updates.installing = false;
                match stored {
                    Ok(()) => {
                        cx.set_restart_path(program);
                        cx.restart();
                    }
                    Err(error) => {
                        let text = format!("Updated, but save your map first: {error:#}");
                        this.show_message(text, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_update_button(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.updates.found.as_ref()?;
        let button = chip("update", true, palette)
            .mr(px(6.))
            .child(icon("download", 14., palette.accent))
            .child("Update");
        Some(button.on_click(cx.listener(|this, _, window, cx| {
            this.open_dialog(Dialog::Update, window, cx);
        })))
    }

    pub(super) fn update_body(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let Some(release) = &self.updates.found else {
            return div().into_any_element();
        };
        let title = format!(
            "CyberMind {} is available. You have {}.",
            release.version,
            env!("CARGO_PKG_VERSION")
        );
        let install = if self.updates.installing {
            chip("install", false, palette).child("Installing…")
        } else {
            chip("install", true, palette)
                .child("Install and restart")
                .on_click(cx.listener(|this, _, _, cx| this.install_update(cx)))
        };
        let automatic = self.updates.automatic;
        let switch = chip("automatic", automatic, palette)
            .child(if automatic {
                "Look for updates at every start: on"
            } else {
                "Look for updates at every start: off"
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.updates.automatic = !automatic;
                this.schedule_autosave(cx);
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(
                div()
                    .id("notes")
                    .max_h(px(300.))
                    .overflow_y_scroll()
                    .child(release.notes.clone()),
            )
            .child(
                div()
                    .text_color(palette.muted)
                    .child("Your open map comes back after the restart."),
            )
            .child(row().child(install).child(switch))
            .into_any_element()
    }
}
