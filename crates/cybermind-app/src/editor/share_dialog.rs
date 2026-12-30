//! The dialogs for sharing a map and for opening one of someone else.

use cybermind_live::{Access, Grant, Link, Live, Over, Role};
use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, Div, Entity, Stateful, Window, div, px,
};

use super::Editor;
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, chip, icon_button, main_button, row, section};

/// Roles that can be given to someone.
const ROLES: [Role; 3] = [Role::Viewer, Role::Commenter, Role::Editor];

fn column() -> Div {
    div().flex().flex_col().gap(px(14.))
}

fn muted(text: impl Into<gpui::SharedString>, palette: Palette) -> Div {
    div().text_color(palette.muted).child(text.into())
}

fn line(name: String, palette: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .py(px(4.))
        .border_b_1()
        .border_color(palette.border)
        .child(div().flex_1().min_w_0().truncate().child(name))
}

impl Editor {
    pub(super) fn address_event(
        &mut self,
        _: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Submit => self.invite(cx),
            InputEvent::Cancel => self.close_dialog(window, cx),
            _ => {}
        }
    }

    pub(super) fn map_link_event(
        &mut self,
        _: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Submit => self.open_link_to_map(cx),
            InputEvent::Cancel => self.close_dialog(window, cx),
            _ => {}
        }
    }

    /// What is going on, or went wrong.
    fn sharing_status(&self, palette: Palette) -> Option<Div> {
        let sharing = &self.sharing;
        if let Some(work) = &sharing.work {
            return Some(muted(work.text, palette));
        }
        let problem = sharing.problem.clone()?;
        Some(div().text_color(palette.accent).child(problem))
    }

    fn copy_button(
        &self,
        id: &'static str,
        text: String,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        chip(id, false, palette)
            .flex_none()
            .child("Copy link")
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                this.show_message("Link copied", cx);
            }))
    }

    // ---- sharing -------------------------------------------------------

    pub(super) fn share_body(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let status = self.sharing_status(palette);
        let body = match self.history.shared() {
            None => self.before_sharing(palette, cx),
            Some(live) => match live.link() {
                Link::Over(why) => self.access_ended(why, palette, cx),
                _ => self.shared_body(live, palette, cx),
            },
        };
        body.children(status).into_any_element()
    }

    fn before_sharing(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let share = main_button("share-map", palette)
            .child("Share this map")
            .on_click(cx.listener(|this, _, _, cx| this.share_map(cx)));
        let api = self.sharing.api.as_ref();
        let server = api.map_or("the server", |api| api.host()).to_owned();
        column()
            .child(
                "Several people can edit a shared map at the same time. Nobody else sees it \
                 before you invite them.",
            )
            .child(muted(
                format!(
                    "The map, its pictures and its attached files are stored on {server} until \
                     you stop sharing. Whoever runs that server can read them. Maps that you do \
                     not share stay on this device."
                ),
                palette,
            ))
            .child(row().child(share))
    }

    fn access_ended(&self, why: Over, palette: Palette, cx: &Context<Self>) -> Div {
        let text = match why {
            Over::NoAccess => "You do not have access to this map any more.",
            Over::Stopped => "The owner has stopped sharing this map.",
            Over::Deleted => "This map was deleted from the server.",
            Over::Refused => {
                "The server did not take your last changes, so the others do not have them. Keep \
                 a copy, then open the shared map again."
            }
        };
        let keep = main_button("keep-copy", palette)
            .child("Keep a copy")
            .on_click(cx.listener(|this, _, _, cx| this.keep_copy(cx)));
        let close = chip("close-shared", false, palette)
            .child("Close it")
            .on_click(cx.listener(|this, _, _, cx| this.close_shared(cx)));
        column().child(text).child(row().child(keep).child(close))
    }

    fn shared_body(&self, live: &Live, palette: Palette, cx: &Context<Self>) -> Div {
        let is_owner = live.role() == Role::Owner;
        let about = match live.link() {
            Link::Offline => {
                "There is no connection. You can go on; your changes are kept on this device \
                 and sent later."
            }
            Link::SignedOut => {
                "You are signed out. Your changes are kept on this device and sent when you \
                 have signed in again."
            }
            _ if is_owner => "You own this map.",
            _ => live.role().name(),
        };
        let link = self.sharing.api.as_ref().map(|api| {
            let link = format!("{}#map={}", api.account().app, live.map);
            section("Link for people with access", palette).child(
                line(link.clone(), palette).child(self.copy_button("copy-map", link, palette, cx)),
            )
        });
        let access = self.sharing.access.as_ref().filter(|_| is_owner);
        let close = chip("close-shared", false, palette)
            .child("Close shared map")
            .on_click(cx.listener(|this, _, _, cx| this.close_shared(cx)));
        column()
            .child(about)
            .children(link)
            .children(access.map(|access| self.access_body(access, palette, cx)))
            .child(
                row()
                    .child(close)
                    .children(is_owner.then(|| self.stop_button(palette, cx))),
            )
            .when(self.sharing.is_stopping, |body| {
                body.child(muted(
                    "Everyone else loses access, and the map is deleted from the server with its \
                     history. It stays here as your own map.",
                    palette,
                ))
            })
    }

    fn stop_button(&self, palette: Palette, cx: &Context<Self>) -> Stateful<Div> {
        if !self.sharing.is_stopping {
            return chip("stop", false, palette)
                .child("Stop sharing…")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sharing.is_stopping = true;
                    cx.notify();
                }));
        }
        main_button("really-stop", palette)
            .child("Stop sharing now")
            .on_click(cx.listener(|this, _, _, cx| this.stop_sharing(cx)))
    }

    fn access_body(&self, access: &Access, palette: Palette, cx: &Context<Self>) -> Div {
        let people = access.people.iter().enumerate();
        let people = people.map(|(index, grant)| self.person(index, grant, palette, cx));
        let invitations = access.invitations.iter().enumerate();
        let invitations = invitations.map(|(index, invitation)| {
            let id = invitation.id.clone();
            let withdraw = cx.listener(move |this, _: &ClickEvent, _, cx| {
                let id = id.clone();
                let change = |api: cybermind_live::Api, map: String| async move {
                    api.withdraw_invitation(&map, &id).await
                };
                this.change_access(change, cx);
            });
            let name = format!("{} (invited)", invitation.address);
            line(name, palette)
                .child(muted(invitation.role.name(), palette))
                .child(icon_button(
                    ("withdraw-invitation", index),
                    "x",
                    "Withdraw the invitation",
                    false,
                    palette,
                    withdraw,
                ))
        });
        let list = div()
            .id("people")
            .max_h(px(220.))
            .overflow_y_scroll()
            .children(people)
            .children(invitations);
        column()
            .child(self.invite_section(palette, cx))
            .child(section("People", palette).child(list))
            .children(self.organization_section(access, palette, cx))
    }

    fn person(&self, index: usize, grant: &Grant, palette: Palette, cx: &Context<Self>) -> Div {
        let name = grant.name.clone().unwrap_or_else(|| grant.user.clone());
        if grant.role == Role::Owner {
            return line(name, palette).child(muted("Owner", palette).py(px(5.)));
        }
        let user = grant.user.clone();
        let change = move |role: Option<Role>| {
            let user = user.clone();
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                let user = user.clone();
                let change = move |api: cybermind_live::Api, map: String| async move {
                    api.set_person(&map, &user, role).await
                };
                this.change_access(change, cx);
            })
        };
        let roles = ROLES.into_iter().map(|role| {
            let id = gpui::SharedString::from(format!("person-{index}-{role:?}"));
            chip(id, grant.role == role, palette)
                .child(short(role))
                .on_click(change(Some(role)))
        });
        line(name, palette)
            .children(roles)
            .child(self.owner_button(index, &grant.user, palette, cx))
            .child(icon_button(
                ("withdraw", index),
                "x",
                "Withdraw the access",
                false,
                palette,
                change(None),
            ))
    }

    /// Only the new owner could take it back, so it needs a second click.
    fn owner_button(
        &self,
        index: usize,
        user: &str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let is_sure = self.sharing.next_owner.as_deref() == Some(user);
        let user = user.to_owned();
        if is_sure {
            let hand_over = cx.listener(move |this, _: &ClickEvent, _, cx| {
                let user = user.clone();
                let change = move |api: cybermind_live::Api, map: String| async move {
                    api.hand_over(&map, &user).await
                };
                this.sharing.next_owner = None;
                this.change_access(change, cx);
            });
            return main_button("hand-over", palette)
                .child("Make owner")
                .on_click(hand_over)
                .into_any_element();
        }
        let ask = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.sharing.next_owner = Some(user.clone());
            cx.notify();
        });
        icon_button(
            ("make-owner", index),
            "star",
            "Make this person the owner instead of you…",
            false,
            palette,
            ask,
        )
        .into_any_element()
    }

    fn invite_section(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let roles = ROLES.into_iter().map(|role| {
            let id = gpui::SharedString::from(format!("invite-{role:?}"));
            chip(id, self.sharing.role == role, palette)
                .child(role.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.sharing.role = role;
                    cx.notify();
                }))
        });
        let invite = main_button("invite", palette)
            .child("Invite")
            .on_click(cx.listener(|this, _, _, cx| this.invite(cx)));
        let invited = self.sharing.invited.as_ref().map(|(address, link)| {
            let text = format!(
                "CyberMind sends no mail. Give {address} this link. It works once, only for this \
                 address, and is not shown again:"
            );
            div().flex().flex_col().gap(px(6.)).child(text).child(
                line(link.clone(), palette).child(self.copy_button(
                    "copy-invitation",
                    link.clone(),
                    palette,
                    cx,
                )),
            )
        });
        section("Invite someone", palette)
            .child(self.field_box(&self.fields.address, palette))
            .child(row().children(roles).child(invite))
            .children(invited)
    }

    fn organization_section(
        &self,
        access: &Access,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let organization = self.sharing.api.as_ref()?.account().organization.clone()?;
        let mut grants = access.organizations.iter();
        let grant = grants.find(|grant| grant.organization == organization);
        let now = grant.map(|grant| grant.role);
        let choices = std::iter::once(None).chain(ROLES.map(Some));
        let choices = choices.map(|role| {
            let id = gpui::SharedString::from(format!("organization-{role:?}"));
            let organization = organization.clone();
            chip(id, now == role, palette)
                .child(role.map_or("No access", Role::name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let organization = organization.clone();
                    let change = move |api: cybermind_live::Api, map: String| async move {
                        api.set_organization(&map, &organization, role).await
                    };
                    this.change_access(change, cx);
                }))
        });
        let title = "Everyone in your organization";
        Some(section(title, palette).child(row().children(choices)))
    }

    // ---- joining -------------------------------------------------------

    pub(super) fn join_body(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let open = main_button("open-link", palette)
            .child("Open")
            .on_click(cx.listener(|this, _, _, cx| this.open_link_to_map(cx)));
        let recent = self.sharing.recent.iter().enumerate();
        let recent = recent.map(|(index, recent)| {
            let map = recent.map.clone();
            div()
                .id(("recent", index))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .child(recent.name.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.join_map(map.clone(), cx)))
        });
        let has_recent = !self.sharing.recent.is_empty();
        let recent = has_recent.then(|| section("Opened before", palette).children(recent));
        column()
            .child(self.field_box(&self.fields.map_link, palette))
            .child(row().child(open))
            .child(muted(
                "The others see your name and what you select. Your own map comes back when you \
                 close the shared one.",
                palette,
            ))
            .children(
                self.is_joining()
                    .then(|| muted("Opening the map…", palette)),
            )
            .children(self.sharing_status(palette))
            .children(recent)
            .into_any_element()
    }
}

fn short(role: Role) -> &'static str {
    match role {
        Role::Viewer => "View",
        Role::Commenter => "Comment",
        Role::Editor => "Edit",
        Role::Owner => "Own",
    }
}
