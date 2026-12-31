//! Maps that several people edit: sharing, joining, leaving, and the
//! connection to the server.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use cybermind_core::diagram::Row;
use cybermind_core::{Callout, Document, History, TopicId};
use cybermind_live::{
    Access, Api, Heard, Kept, Link, Live, Problem, Role, Say, Welcome, connect, topic_name,
};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::{Either, select};
use gpui::{Context, Task, Window};
use serde::{Deserialize, Serialize};

use super::book::Book;
use super::dialogs::Dialog;
use super::{Editor, Selection, files};
use crate::commands::Command;
use crate::platform::{self, Movable};

/// The server says something every 8 seconds.
const SILENCE: Duration = Duration::from_secs(25);
/// What happens within this time is one message.
const MOMENT: Duration = Duration::from_millis(120);
/// How long changes of others can arrive after sharing was stopped.
const LAST_CHANGES: Duration = Duration::from_secs(6);
const MAX_RECENT: usize = 8;

/// A shared map that was open before. The server has no list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub map: String,
    pub name: String,
}

/// The open shared map between two runs. Its document is that of the session.
#[derive(Serialize, Deserialize)]
pub struct Stored {
    kept: Kept,
    /// The user's own map that comes back when this one is closed.
    aside: String,
    file_name: String,
    path: Option<PathBuf>,
    unsaved: bool,
}

/// The user's own map while a shared one is open.
struct Aside {
    history: History,
    file_name: String,
    path: Option<PathBuf>,
    unsaved: bool,
}

struct Joining {
    map: String,
    welcome: Option<Welcome>,
}

/// Something that takes a while, and what to say meanwhile.
pub(super) struct Work {
    pub text: &'static str,
    _task: Task<()>,
}

pub(super) struct Sharing {
    /// Missing without a server; then there is no sharing in the app.
    pub api: Option<Api>,
    pub recent: Vec<Recent>,
    aside: Option<Aside>,
    joining: Option<Joining>,
    connection: Option<Task<()>>,
    pub(super) says: Option<UnboundedSender<Say>>,
    flush: Option<Task<()>>,

    pub work: Option<Work>,
    pub problem: Option<String>,
    /// Known only to the owner.
    pub access: Option<Access>,
    /// Whom the last invitation is for, and its link.
    pub invited: Option<(String, String)>,
    /// What the next invitation allows.
    pub role: Role,
    /// The user is asked whether to stop sharing.
    pub is_stopping: bool,
    /// Who becomes the owner with one more click.
    pub next_owner: Option<String>,
}

impl Sharing {
    pub fn new(recent: Vec<Recent>) -> Self {
        Sharing {
            api: platform::account().and_then(|account| Api::new(account).ok()),
            recent,
            aside: None,
            joining: None,
            connection: None,
            says: None,
            flush: None,
            work: None,
            problem: None,
            access: None,
            invited: None,
            role: Role::Editor,
            is_stopping: false,
            next_owner: None,
        }
    }

    fn remember(&mut self, map: &str, name: String) {
        let map = map.to_owned();
        self.recent.retain(|recent| recent.map != map);
        self.recent.insert(0, Recent { map, name });
        self.recent.truncate(MAX_RECENT);
    }

    fn forget(&mut self, map: &str) {
        self.recent.retain(|recent| recent.map != map);
    }
}

/// What a link to the web app opens.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Target {
    Map(String),
    Invitation(String),
}

impl Target {
    /// The secret of an invitation is behind the `#`, which browsers do not
    /// send to the server of the page.
    pub fn read(link: &str) -> Option<Target> {
        let (_, target) = link.trim().rsplit_once('#')?;
        let (kind, value) = target.split_once('=')?;
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        if value.is_empty() || !value.chars().all(is_plain) {
            return None;
        }
        match kind {
            "map" => Some(Target::Map(value.to_owned())),
            "invitation" => Some(Target::Invitation(value.to_owned())),
            _ => None,
        }
    }
}

/// What is selected and open, by names that stay the same when others add and
/// remove things.
struct Place {
    sheet: u64,
    part: Option<Part>,
    renaming: Option<u64>,
    /// The sheet that the assistant works on.
    assistant: Option<u64>,
}

enum Part {
    Line(u64),
    Frame(TopicId, u64),
    Callout(TopicId, Callout),
    Row(TopicId, Row),
}

impl Editor {
    /// Commands for shared maps are only there with a server.
    pub(super) fn offers(&self, command: Command) -> bool {
        match command {
            Command::CloseShared => self.history.shared().is_some(),
            Command::Share => self.sharing.api.is_some() || self.history.shared().is_some(),
            Command::OpenShared => self.sharing.api.is_some(),
            _ => true,
        }
    }

    // ---- requests ------------------------------------------------------

    /// Does something that the user waits for.
    fn work(&mut self, text: &'static str, task: Task<()>, cx: &mut Context<Self>) {
        self.sharing.problem = None;
        self.sharing.work = Some(Work { text, _task: task });
        cx.notify();
    }

    fn work_ended(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.sharing.work = None;
        self.sharing.problem = problem;
        cx.notify();
    }

    /// Another map cannot take the place of one that is on its way to the
    /// server, or back.
    pub(super) fn is_sharing_now(&mut self, cx: &mut Context<Self>) -> bool {
        let work = self.sharing.work.as_ref().map(|work| work.text);
        if let Some(text) = work {
            self.show_message(text, cx);
        }
        work.is_some()
    }

    /// Asks the server for something, and shows a problem in the dialog.
    fn request<T: Movable + 'static>(
        &mut self,
        text: &'static str,
        request: impl Future<Output = Result<T, Problem>> + Movable + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.is_sharing_now(cx) {
            return;
        }
        let answer = platform::network(async move { Ok(request.await?) });
        let task = cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                let problem = answer.as_ref().err().map(ToString::to_string);
                this.work_ended(problem, cx);
                if let Ok(answer) = answer {
                    done(this, answer, cx);
                }
            })
            .ok();
        });
        self.work(text, task, cx);
    }

    /// The name of the open map on the server, for a request about it.
    pub(super) fn shared_map(&self) -> Option<(Api, String)> {
        let live = self.history.shared()?;
        Some((self.sharing.api.clone()?, live.map.clone()))
    }

    // ---- access --------------------------------------------------------

    pub(super) fn open_share_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sharing.invited = None;
        self.sharing.is_stopping = false;
        self.sharing.next_owner = None;
        self.sharing.problem = None;
        self.open_dialog(Dialog::Share, window, cx);
        self.load_access(cx);
    }

    fn load_access(&mut self, cx: &mut Context<Self>) {
        let is_owner = |live: &&Live| live.role() == Role::Owner && live.link() == Link::Online;
        if self.history.shared().filter(is_owner).is_none() || self.sharing.work.is_some() {
            return;
        }
        if let Some((api, map)) = self.shared_map() {
            let request = async move { api.access(&map).await };
            let done = |this: &mut Self, access, _: &mut Context<Self>| {
                this.sharing.access = Some(access);
            };
            self.request("Asking who has access…", request, done, cx);
        }
    }

    /// Changes who may do what, and shows how it is then.
    pub(super) fn change_access<F>(
        &mut self,
        change: impl FnOnce(Api, String) -> F,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<(), Problem>> + Movable + 'static,
    {
        if let Some((api, map)) = self.shared_map() {
            let request = change(api, map);
            let done = |this: &mut Self, (), cx: &mut Context<Self>| this.load_access(cx);
            self.request("Changing the access…", request, done, cx);
        }
    }

    pub(super) fn invite(&mut self, cx: &mut Context<Self>) {
        let address = self.fields.address.read(cx).text().trim().to_owned();
        let Some((api, map)) = self.shared_map() else {
            return;
        };
        if !address.contains('@') {
            self.sharing.problem = Some("Type a mail address".to_owned());
            return cx.notify();
        }
        let page = api.account().app.clone();
        let (role, invited) = (self.sharing.role, address.clone());
        let request = async move { api.invite(&map, &address, role).await };
        let done = move |this: &mut Self, secret: String, cx: &mut Context<Self>| {
            this.sharing.invited = Some((invited, format!("{page}#invitation={secret}")));
            let field = &this.fields.address;
            field.update(cx, |field, cx| field.set_text("", cx));
            this.load_access(cx);
        };
        self.request("Inviting…", request, done, cx);
    }

    // ---- sharing the open map ------------------------------------------

    pub(super) fn share_map(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.sharing.api.clone() else {
            return;
        };
        if self.history.shared().is_some() || self.is_sharing_now(cx) {
            return;
        }
        let prepared = match Live::prepare(self.history.document()) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.sharing.problem = Some(format!("This map cannot be shared: {error:#}"));
                return cx.notify();
            }
        };
        let (state, files) = (prepared.state(), prepared.files());
        let request = platform::network(async move {
            let map = api.share(state).await?;
            for (digest, file) in files {
                if let Err(problem) = api.upload(&map, digest, &file).await {
                    // Half a map is of no use to anyone.
                    api.delete(&map).await.ok();
                    return Err(problem.into());
                }
            }
            Ok(map)
        });
        let task = cx.spawn(async move |this, cx| {
            let answer = request.await;
            this.update(cx, |this, cx| match answer {
                Ok(map) => {
                    this.work_ended(None, cx);
                    this.shared(prepared.shared(map), cx);
                }
                Err(error) => this.work_ended(Some(error.to_string()), cx),
            })
            .ok();
        });
        self.work("Sharing the map…", task, cx);
    }

    /// The server has the map now. The user may have gone on meanwhile.
    pub(super) fn shared(&mut self, mut live: Live, cx: &mut Context<Self>) {
        self.keep_changes(cx);
        let now = self.history.document().clone();
        live.change(None, |document| *document = now);
        let (sheet, selection) = (self.sheet, self.selection.clone());
        self.enter(live, cx);
        self.show_sheet(sheet, cx);
        self.select(selection, cx);
        self.connect_shared(cx);
    }

    /// Shows a shared map and puts the user's own aside.
    fn enter(&mut self, live: Live, cx: &mut Context<Self>) {
        self.stop_answer(cx);
        self.pending = None;
        self.replaced = None;
        self.clipboard_leaves_document();
        self.sharing.access = None;
        self.sharing.invited = None;
        let map = live.map.clone();
        let old = std::mem::replace(&mut self.history, Book::Shared(Box::new(live)));
        let file_name = std::mem::take(&mut self.file_name);
        let (path, unsaved) = (self.path.take(), std::mem::take(&mut self.unsaved));
        if let Book::Own(history) = old {
            self.sharing.aside = Some(Aside {
                history,
                file_name,
                path,
                unsaved,
            });
        }
        let name = self.document_name();
        self.sharing.remember(&map, name);
        self.show_sheet(0, cx);
        self.schedule_autosave(cx);
    }

    // ---- leaving -------------------------------------------------------

    pub(super) fn close_shared(&mut self, cx: &mut Context<Self>) {
        if self.history.shared().is_none() || self.is_sharing_now(cx) {
            return;
        }
        if self.leave_shared(false) {
            self.show_message(
                "Undo brings back a copy with your changes that the server does not have",
                cx,
            );
        }
        self.left(cx);
    }

    /// Goes on with the shared map as one of the user's own.
    pub(super) fn keep_copy(&mut self, cx: &mut Context<Self>) {
        if self.history.shared().is_some() {
            self.leave_shared(true);
            self.left(cx);
        }
    }

    fn left(&mut self, cx: &mut Context<Self>) {
        self.stop_answer(cx);
        self.clipboard_leaves_document();
        self.dialog = None;
        self.show_sheet(0, cx);
        self.schedule_autosave(cx);
    }

    /// Returns to the user's own map, or to a copy of the shared one. Whichever
    /// is not shown comes back with Undo, if it has something that is nowhere
    /// else. Returns whether that is so for changes of the shared map.
    pub(super) fn leave_shared(&mut self, keep: bool) -> bool {
        if self.history.shared().is_none() {
            return false;
        }
        let aside = self.sharing.aside.take().unwrap_or_else(|| Aside {
            history: History::new(files::first_map()),
            file_name: String::new(),
            path: None,
            unsaved: false,
        });
        self.sharing.connection = None;
        self.sharing.says = None;
        self.sharing.flush = None;
        self.pending = None;
        let own = aside.history.document().clone();
        let old = std::mem::replace(&mut self.history, Book::Own(aside.history));
        let Book::Shared(live) = old else {
            return false;
        };
        let copy = live.document().clone();
        (self.file_name, self.path) = (aside.file_name, aside.path);
        self.unsaved = aside.unsaved;
        if keep {
            self.history.change(|document| *document = copy.clone());
            self.file_name.clear();
            self.path = None;
            self.unsaved = true;
            self.replaced = Some((own, copy));
            return false;
        }
        if live.owes() {
            self.history.change(|document| *document = copy.clone());
            self.history.change(|document| *document = own.clone());
            self.replaced = Some((copy, own));
        }
        live.owes()
    }

    /// Ends the sharing for everyone and leaves the map to its owner.
    pub(super) fn stop_sharing(&mut self, cx: &mut Context<Self>) {
        let Some((api, map)) = self.shared_map() else {
            return;
        };
        if self.is_sharing_now(cx) {
            return;
        }
        self.keep_changes(cx);
        let live = self.history.shared_mut().expect("it is shared");
        if live.owes() || live.missing_files() > 0 || live.link() != Link::Online {
            let text = "Wait until everything is saved and all pictures have arrived";
            self.sharing.problem = Some(text.to_owned());
            return cx.notify();
        }
        live.freeze(Some("The sharing of this map is being stopped"));
        self.sharing.is_stopping = false;
        let task = cx.spawn(async move |this, cx| {
            let (stopping, name) = (api.clone(), map.clone());
            let stopped = platform::network(async move { Ok(stopping.stop(&name).await?) }).await;
            if stopped.is_ok() {
                // What others did before that is still on its way.
                cx.background_executor().timer(LAST_CHANGES).await;
            }
            let is_kept = this.update(cx, |this, cx| this.stopped(stopped, cx));
            if !is_kept.unwrap_or(false) {
                return;
            }
            let name = map.clone();
            let deleted = platform::network(async move { Ok(api.delete(&name).await?) }).await;
            this.update(cx, |this, cx| {
                this.work_ended(None, cx);
                match deleted {
                    Ok(()) => {
                        this.sharing.forget(&map);
                        this.show_message("The map is only yours again", cx);
                    }
                    Err(_) => this.show_message(
                        "Nobody else can open the map any more, but the server still has it. \
                         Open it again from “Open Shared Map” to delete it",
                        cx,
                    ),
                }
                this.schedule_autosave(cx);
            })
            .ok();
        });
        self.work("Waiting for the last changes of the others…", task, cx);
    }

    /// Returns whether the map is safe on this side.
    fn stopped(&mut self, stopped: Result<()>, cx: &mut Context<Self>) -> bool {
        let Some(live) = self.history.shared_mut() else {
            self.work_ended(None, cx);
            return false;
        };
        live.freeze(None);
        let problem = match stopped {
            Err(error) => Some(error.to_string()),
            Ok(()) if live.link() != Link::Online || live.missing_files() > 0 => {
                Some("The connection was lost. Nobody else has access now. Try again".to_owned())
            }
            Ok(()) => None,
        };
        if problem.is_some() {
            self.work_ended(problem, cx);
            return false;
        }
        self.keep_copy(cx);
        true
    }

    // ---- joining -------------------------------------------------------

    pub(super) fn open_join_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sharing.problem = None;
        self.open_dialog(Dialog::Join, window, cx);
        let field = &self.fields.map_link;
        field.update(cx, |field, cx| field.set_text("", cx));
        window.focus(&gpui::Focusable::focus_handle(field, cx), cx);
    }

    /// Shows a link that opened the app. Nothing happens before the user agrees.
    pub(super) fn offer_link(&mut self, link: &str, cx: &mut Context<Self>) {
        if self.sharing.api.is_none() {
            return self.show_message("This version of CyberMind has no shared maps", cx);
        }
        let field = &self.fields.map_link;
        field.update(cx, |field, cx| field.set_text(link, cx));
        self.dialog = Some(Dialog::Join);
    }

    pub(super) fn open_link_to_map(&mut self, cx: &mut Context<Self>) {
        let link = self.fields.map_link.read(cx).text().to_owned();
        match (Target::read(&link), self.sharing.api.clone()) {
            (Some(Target::Map(map)), _) => self.join_map(map, cx),
            (Some(Target::Invitation(secret)), Some(api)) => {
                let request = async move { api.accept(&secret).await };
                self.request("Accepting the invitation…", request, Self::join_map, cx);
            }
            _ => {
                self.sharing.problem = Some("This is no link to a shared map".to_owned());
                cx.notify();
            }
        }
    }

    pub(super) fn join_map(&mut self, map: String, cx: &mut Context<Self>) {
        if self.is_sharing_now(cx) {
            return;
        }
        if let Some(live) = self.history.shared_mut() {
            if live.map == map && !matches!(live.link(), Link::Over(_)) {
                self.dialog = None;
                return cx.notify();
            }
            if live.owes() {
                let text = "The open map has changes that are not saved yet. Close it first";
                self.sharing.problem = Some(text.to_owned());
                return cx.notify();
            }
            live.hear(Heard::Closed(None));
        }
        self.sharing.problem = None;
        self.sharing.joining = Some(Joining { map, welcome: None });
        self.connect_shared(cx);
        cx.notify();
    }

    pub(super) fn is_joining(&self) -> bool {
        self.sharing.joining.is_some()
    }

    fn joining_heard(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let Some(joining) = &mut self.sharing.joining else {
            return;
        };
        match heard {
            Heard::Welcome(welcome) => joining.welcome = Some(welcome),
            Heard::Update(state) => {
                let Some(welcome) = joining.welcome.take() else {
                    return;
                };
                let live = Live::open(joining.map.clone(), welcome, &state);
                self.sharing.joining = None;
                match live {
                    Ok(live) => {
                        self.dialog = None;
                        self.enter(live, cx);
                        self.tell_others(cx);
                    }
                    Err(error) => {
                        self.not_joined(format!("This map cannot be read: {error:#}"), cx);
                    }
                }
            }
            Heard::Closed(reason) => {
                let map = joining.map.clone();
                let problem = match reason.as_deref() {
                    None | Some("reconnect") => Problem::Unreachable,
                    Some("no-access" | "stopped" | "deleted" | "unknown") => {
                        self.sharing.forget(&map);
                        Problem::Refused("unknown".to_owned())
                    }
                    Some(reason) => Problem::Refused(reason.to_owned()),
                };
                self.not_joined(problem.to_string(), cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn not_joined(&mut self, problem: String, cx: &mut Context<Self>) {
        self.sharing.joining = None;
        self.sharing.problem = Some(problem);
        // Back to the shared map that is still open, if there is one.
        self.connect_shared(cx);
    }

    // ---- the connection ------------------------------------------------

    pub(super) fn stored(&self) -> Option<Stored> {
        let live = self.history.shared()?;
        let aside = self.sharing.aside.as_ref();
        let document = aside.map(|aside| serde_json::to_string(aside.history.document()));
        Some(Stored {
            kept: live.keep(),
            aside: document.and_then(Result::ok).unwrap_or_default(),
            file_name: aside.map_or(String::new(), |aside| aside.file_name.clone()),
            path: aside.and_then(|aside| aside.path.clone()),
            unsaved: aside.is_some_and(|aside| aside.unsaved),
        })
    }

    pub(super) fn restore_shared(&mut self, stored: Stored, cx: &mut Context<Self>) {
        let document = self.history.document();
        let Ok(live) = Live::restore(&stored.kept, document) else {
            // What was seen last is still there, as a map of the user.
            self.unsaved = true;
            return;
        };
        if let Ok(document) = Document::from_json(&stored.aside) {
            self.sharing.aside = Some(Aside {
                history: History::new(document),
                file_name: stored.file_name,
                path: stored.path,
                unsaved: stored.unsaved,
            });
        }
        self.history = Book::Shared(Box::new(live));
        self.connect_shared(cx);
    }

    /// The map to connect to, what is known of it, and how long to wait before.
    fn next_connection(&self) -> Option<(String, Option<Vec<u8>>, Duration)> {
        if let Some(joining) = &self.sharing.joining {
            return Some((joining.map.clone(), None, Duration::ZERO));
        }
        let live = self.history.shared()?;
        Some((live.map.clone(), Some(live.version()), live.pause()?))
    }

    /// Stays connected until the map is closed.
    pub(super) fn connect_shared(&mut self, cx: &mut Context<Self>) {
        self.sharing.says = None;
        self.sharing.connection = None;
        let Some(api) = self.sharing.api.clone().filter(|_| !cfg!(test)) else {
            return;
        };
        self.sharing.connection = Some(cx.spawn(async move |this, cx| {
            while let Ok(Some((map, version, pause))) =
                this.read_with(cx, |this, _| this.next_connection())
            {
                cx.background_executor().timer(pause).await;
                let (says, to_say) = unbounded();
                let (sender, mut heard) = unbounded();
                let talk = connect(api.clone(), map, version, to_say, sender);
                let talk = platform::network(async move {
                    talk.await;
                    Ok(())
                });
                let _talking = cx.spawn(async move |_| talk.await.ok());
                if this
                    .update(cx, |this, _| this.sharing.says = Some(says))
                    .is_err()
                {
                    return;
                }
                loop {
                    let silence = cx.background_executor().timer(SILENCE);
                    let news = match select(heard.next(), silence).await {
                        Either::Left((Some(news), _)) => news,
                        _ => Heard::Closed(None),
                    };
                    let is_end = matches!(news, Heard::Closed(_));
                    // What someone holds with the mouse must not move away.
                    while this
                        .read_with(cx, |this, _| this.drag.is_active())
                        .unwrap_or(false)
                    {
                        let moment = Duration::from_millis(60);
                        cx.background_executor().timer(moment).await;
                    }
                    if this.update(cx, |this, cx| this.heard(news, cx)).is_err() {
                        return;
                    }
                    if is_end {
                        break;
                    }
                }
            }
        }));
    }

    pub(super) fn heard(&mut self, news: Heard, cx: &mut Context<Self>) {
        if self.is_joining() {
            return self.joining_heard(news, cx);
        }
        let place = matches!(news, Heard::Update(_) | Heard::File(..)).then(|| self.place());
        let Some(live) = self.history.shared_mut() else {
            return;
        };
        let (link, owed) = (live.link(), live.owes());
        let is_different = live.hear(news);
        let (now, owes) = (live.link(), live.owes());
        if let Some(place) = place.filter(|_| is_different) {
            self.follow_others(&place, cx);
        }
        if is_different || owed != owes {
            self.schedule_autosave(cx);
        }
        if now != link {
            self.connection_changed(now, cx);
        }
        self.tell_others(cx);
        cx.notify();
    }

    fn connection_changed(&mut self, now: Link, cx: &mut Context<Self>) {
        match now {
            Link::Over(_) => {
                self.title_edit = None;
                self.sharing.problem = None;
                self.dialog = Some(Dialog::Share);
            }
            // The dialog is open when a map was just shared.
            Link::Online if matches!(self.dialog, Some(Dialog::Share)) => self.load_access(cx),
            _ => {}
        }
    }

    /// Sends what is new, together with what follows within a moment.
    pub(super) fn tell_others(&mut self, cx: &mut Context<Self>) {
        if self.history.shared().is_none() {
            return;
        }
        let id = self.current().id;
        let selected = self.topics().iter().map(|topic| topic_name(id, *topic));
        let selected = selected.collect();
        if let Some(live) = self.history.shared_mut() {
            live.select(selected);
        }
        if self.sharing.flush.is_some() {
            return;
        }
        let moment = cx.background_executor().timer(MOMENT);
        self.sharing.flush = Some(cx.spawn(async move |this, cx| {
            moment.await;
            this.update(cx, |this, _| this.flush()).ok();
        }));
    }

    fn flush(&mut self) {
        self.sharing.flush = None;
        let (Some(live), Some(says)) = (self.history.shared_mut(), &self.sharing.says) else {
            return;
        };
        for say in live.say() {
            // If the connection is gone, the next one catches up.
            says.unbounded_send(say).ok();
        }
    }

    // ---- changes of others ---------------------------------------------

    fn place(&self) -> Place {
        let sheets = &self.history.document().sheets;
        let sheet = self.current();
        let content = |id: TopicId| sheet.get(id).map(|topic| &topic.content);
        let part = self
            .history
            .shared()
            .and_then(|live| match &self.selection {
                Selection::None | Selection::Topics(_) => None,
                Selection::Relationship(index) => {
                    live.lines(sheet.id).get(*index).copied().map(Part::Line)
                }
                Selection::Boundary(id, index) => {
                    let frame = live.frames(sheet.id, *id).get(*index)?;
                    Some(Part::Frame(*id, *frame))
                }
                Selection::Callout(id, index) => {
                    let callout = content(*id)?.callouts.get(*index)?;
                    Some(Part::Callout(*id, callout.clone()))
                }
                Selection::Row(id, index) => {
                    let row = content(*id)?.rows.get(*index)?;
                    Some(Part::Row(*id, row.clone()))
                }
            });
        let name = |index: usize| sheets.get(index).map(|sheet| sheet.id);
        Place {
            sheet: sheet.id,
            part,
            renaming: self.renaming_sheet.and_then(name),
            assistant: name(self.assistant.sheet),
        }
    }

    /// Others have changed the map. What the user looks at stays the same as
    /// far as it is still there.
    fn follow_others(&mut self, place: &Place, cx: &mut Context<Self>) {
        let index = |id: u64| self.history.document().sheet_with_id(id);
        let shown = index(place.sheet);
        self.renaming_sheet = place.renaming.and_then(index);
        let assistant = place.assistant.and_then(index);
        match assistant {
            Some(sheet) => self.assistant.sheet = sheet,
            None => self.stop_answer(cx),
        }
        self.update_pending();
        let Some(shown) = shown else {
            self.show_sheet(self.sheet, cx);
            return self.show_message("Someone has deleted the sheet", cx);
        };
        self.sheet = shown;
        if let Some(part) = &place.part {
            self.selection = self.find_part(place.sheet, part).unwrap_or_default();
        }
        self.follow_texts(cx);
        self.refresh(cx);
    }

    fn find_part(&self, sheet: u64, part: &Part) -> Option<Selection> {
        let live = self.history.shared()?;
        let content = |id: TopicId| Some(&self.current().get(id)?.content);
        let position = |names: &[u64], name: &u64| names.iter().position(|other| other == name);
        Some(match part {
            Part::Line(line) => Selection::Relationship(position(live.lines(sheet), line)?),
            Part::Frame(id, frame) => {
                Selection::Boundary(*id, position(live.frames(sheet, *id), frame)?)
            }
            Part::Callout(id, callout) => {
                let mut callouts = content(*id)?.callouts.iter();
                Selection::Callout(*id, callouts.position(|other| other == callout)?)
            }
            Part::Row(id, row) => {
                let mut rows = content(*id)?.rows.iter();
                Selection::Row(*id, rows.position(|other| other == row)?)
            }
        })
    }

    /// Texts that this user and others change at the same time.
    fn follow_texts(&mut self, cx: &mut Context<Self>) {
        let sheet = &self.history.document().sheets[self.sheet];
        if let Some(edit) = &self.title_edit
            && let Some(topic) = sheet.get(edit.id)
        {
            let title = &topic.content.title;
            edit.input.update(cx, |input, cx| input.follow(title, cx));
        }
        if let Some(topic) = self.primary().and_then(|id| sheet.get(id)) {
            let note = &topic.content.note;
            let field = &self.fields.note;
            field.update(cx, |field, cx| field.follow(note, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_name_a_map_or_an_invitation() {
        let map = Target::Map("0b5c-1".to_owned());
        assert_eq!(Target::read("https://a.example/#map=0b5c-1"), Some(map));
        let invitation = Target::Invitation("aB_9".to_owned());
        assert_eq!(Target::read(" #invitation=aB_9\n"), Some(invitation));
        for bad in [
            "",
            "https://a.example",
            "https://a.example/#map=",
            "#map=../access",
            "#map=a/b",
            "#other=1",
        ] {
            assert_eq!(Target::read(bad), None, "{bad}");
        }
    }
}
