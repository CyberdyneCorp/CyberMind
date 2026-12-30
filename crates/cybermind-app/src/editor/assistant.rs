//! The assistant panel: a conversation with Claude about the open map.

use std::fmt::Write;

use anyhow::Result;
use cybermind_agent::{Agent, Conversation, Event, LARGEST_PDF, MODELS, Model, Question, ToolCall};
use futures::StreamExt;
use futures::channel::mpsc;
use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Focusable, FontWeight, ScrollHandle, Task,
    Window, div, px,
};

use super::Editor;
use crate::platform;
use crate::text_input::{InputEvent, TextInput};
use crate::ui::{Palette, chip, icon, icon_button, row};

const KEYS_PAGE: &str = "https://platform.claude.com/settings/keys";

/// Requests with one click. All but the last change the map.
const SHORTCUTS: [(&str, &str); 4] = [
    ("Expand", "Expand the selected topic with useful subtopics."),
    (
        "Summarise",
        "Write a short summary of the selected topic and everything below it into its note.",
    ),
    (
        "Reorganise",
        "Reorganise everything below the selected topic into clearer groups. Keep every topic.",
    ),
    (
        "What is missing?",
        "What is missing or unclear in this map? Only tell me, and leave the map as it is.",
    ),
];
const FROM_PDF: &str = "Turn this document into a map below the selected topic.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speaker {
    User,
    Claude,
    /// What Claude does, and problems.
    Status,
}

struct Entry {
    speaker: Speaker,
    text: String,
}

pub(super) struct Assistant {
    pub open: bool,
    /// Missing until there is an API key.
    pub agent: Option<Agent>,
    key: Option<String>,
    key_requested: bool,
    pub model: &'static Model,
    settings: bool,
    conversation: Conversation,
    entries: Vec<Entry>,
    pdf: Option<(String, Vec<u8>)>,
    /// What the user did with the changes, for the next question.
    pub verdict: Option<&'static str>,
    /// Dropping it stops the answer.
    answer: Option<Task<()>>,
    /// The sheet that was open when the user asked.
    pub(super) sheet: usize,
    scroll: ScrollHandle,
}

impl Assistant {
    pub fn new(model: &'static Model) -> Self {
        Assistant {
            open: false,
            agent: None,
            key: None,
            key_requested: false,
            model,
            settings: false,
            conversation: Conversation::default(),
            entries: Vec::new(),
            pdf: None,
            verdict: None,
            answer: None,
            sheet: 0,
            scroll: ScrollHandle::new(),
        }
    }

    fn add(&mut self, speaker: Speaker, text: impl Into<String>) {
        let text = text.into();
        self.entries.push(Entry { speaker, text });
        self.scroll.scroll_to_bottom();
    }

    fn add_status(&mut self, text: &str) {
        let last = self.entries.last();
        if last.is_none_or(|last| last.speaker != Speaker::Status || last.text != text) {
            self.add(Speaker::Status, text);
        }
    }

    fn add_answer(&mut self, text: &str) {
        match self.entries.last_mut() {
            Some(last) if last.speaker == Speaker::Claude => last.text.push_str(text),
            _ => self.add(Speaker::Claude, text.trim_start()),
        }
        self.scroll.scroll_to_bottom();
    }

    #[cfg(test)]
    pub fn transcript(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.text.as_str()).collect()
    }
}

fn status(tool: &str) -> &'static str {
    match tool {
        "read_map" | "search_topics" => "Reading the map",
        "add_topics" => "Adding topics",
        "update_topics" => "Changing topics",
        "move_topics" => "Moving topics",
        "delete_topics" => "Deleting topics",
        "add_sheet" => "Adding a sheet",
        _ => "Changing the map",
    }
}

impl Editor {
    pub(super) fn toggle_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.assistant.open = !self.assistant.open;
        if !self.assistant.open {
            return window.focus(&self.focus_handle, cx);
        }
        let field = match self.assistant.agent {
            Some(_) => &self.fields.question,
            None => &self.fields.key,
        };
        window.focus(&field.focus_handle(cx), cx);
        // Tests must not touch the user's keychain.
        if !std::mem::replace(&mut self.assistant.key_requested, true) && !cfg!(test) {
            let key = cx.background_spawn(async { platform::load_key() });
            cx.spawn(async move |this, cx| {
                let key = key.await;
                this.update(cx, |this, cx| {
                    match key {
                        Ok(Some(key)) => {
                            this.use_key(key);
                        }
                        Ok(None) => {}
                        Err(error) => this.assistant.add_status(&format!("{error:#}")),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn use_key(&mut self, key: String) -> bool {
        match Agent::new(&key, self.assistant.model) {
            Ok(agent) => {
                self.assistant.agent = Some(agent);
                self.assistant.key = Some(key);
                true
            }
            Err(error) => {
                self.assistant.add_status(&format!("{error:#}"));
                false
            }
        }
    }

    pub(super) fn key_event(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Submit => {
                let key = field.read(cx).text().trim().to_owned();
                if self.use_key(key.clone()) {
                    field.update(cx, |field, cx| field.set_text("", cx));
                    self.assistant.entries.clear();
                    self.store_key(Some(key), cx);
                    window.focus(&self.fields.question.focus_handle(cx), cx);
                }
                cx.notify();
            }
            event => self.leave_field(*event, window, cx),
        }
    }

    fn store_key(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let stored = cx.background_spawn(async move { platform::store_key(key.as_deref()) });
        cx.spawn(async move |this, cx| {
            if let Err(error) = stored.await {
                let message = format!("The key is not remembered: {error:#}");
                this.update(cx, |this, cx| this.show_message(message, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        self.stop_answer(cx);
        self.assistant.agent = None;
        self.assistant.key = None;
        self.assistant.settings = false;
        self.store_key(None, cx);
    }

    fn choose_model(&mut self, model: &'static Model, cx: &mut Context<Self>) {
        self.assistant.model = model;
        self.assistant.settings = false;
        if let Some(key) = self.assistant.key.clone() {
            self.use_key(key);
        }
        self.schedule_autosave(cx);
        cx.notify();
    }

    // ---- asking --------------------------------------------------------

    pub(super) fn question_event(
        &mut self,
        field: &Entity<TextInput>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Submit => {
                let text = field.read(cx).text().trim().to_owned();
                self.ask(text, cx);
            }
            InputEvent::Changed => cx.notify(),
            event => self.leave_field(*event, window, cx),
        }
    }

    pub(super) fn ask(&mut self, text: String, cx: &mut Context<Self>) {
        let has_pdf = self.assistant.pdf.is_some();
        if self.assistant.answer.is_some() || (text.is_empty() && !has_pdf) {
            return;
        }
        let Some(agent) = self.assistant.agent.clone() else {
            return;
        };
        let text = if text.is_empty() {
            FROM_PDF.to_owned()
        } else {
            text
        };
        self.fields
            .question
            .update(cx, |field, cx| field.set_text("", cx));
        let situation = self.situation();
        let assistant = &mut self.assistant;
        assistant.verdict = None;
        assistant.sheet = self.sheet;
        let pdf = assistant.pdf.take();
        let shown = match &pdf {
            Some((name, _)) => format!("{name}\n{text}"),
            None => text.clone(),
        };
        assistant.add(Speaker::User, shown);
        let question = Question {
            text,
            situation,
            pdf: pdf.map(|(_, bytes)| bytes),
        };
        let conversation = assistant.conversation.clone();
        let (sender, mut events) = mpsc::unbounded();
        let answer =
            platform::network(async move { agent.ask(&conversation, question, sender).await });
        assistant.answer = Some(cx.spawn(async move |this, cx| {
            let handle = async {
                while let Some(event) = events.next().await {
                    let handled = this.update(cx, |this, cx| this.answer_event(event, cx));
                    if handled.is_err() {
                        break;
                    }
                }
            };
            let (result, ()) = futures::join!(answer, handle);
            this.update(cx, |this, cx| this.answered(result, cx)).ok();
        }));
        cx.notify();
    }

    fn answer_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Text(text) => self.assistant.add_answer(&text),
            Event::Reading(url) => self.assistant.add_status(&format!("Read {url}")),
            Event::Call(call) => self.answer_call(call, cx),
        }
        cx.notify();
    }

    fn answer_call(&mut self, call: ToolCall, cx: &mut Context<Self>) {
        self.assistant.add_status(status(&call.name));
        let (sheet, args) = (self.assistant.sheet, call.args.clone());
        let result = self.remote_call(sheet, &call.name, args, cx);
        call.answer(result);
    }

    fn answered(&mut self, result: Result<()>, cx: &mut Context<Self>) {
        self.assistant.answer = None;
        if let Err(error) = result {
            self.assistant.add(Speaker::Status, format!("{error:#}."));
        }
        self.show_changes(cx);
        cx.notify();
    }

    /// Also for when another map is opened. Changes made so far stay.
    pub(super) fn stop_answer(&mut self, cx: &mut Context<Self>) {
        if self.assistant.answer.take().is_some() {
            self.assistant.add(Speaker::Status, "Stopped.");
        }
        cx.notify();
    }

    fn forget_conversation(&mut self, cx: &mut Context<Self>) {
        self.stop_answer(cx);
        self.assistant.conversation = Conversation::default();
        self.assistant.entries.clear();
        self.assistant.verdict = None;
    }

    fn situation(&self) -> String {
        let sheet = self.current();
        let name = |id: &cybermind_core::TopicId| {
            let title = sheet.content(*id).caption().replace('\n', " ");
            format!("[{}] {title:?}", id.0)
        };
        let mut text = format!(
            "The map is {:?}. Sheet {} {:?} is open and has {} topics.",
            self.document_name(),
            self.sheet + 1,
            sheet.title,
            sheet.topics.len()
        );
        // A long list says no more than the first few.
        let selected: Vec<String> = self.topics().iter().take(30).map(name).collect();
        let _ = match selected.is_empty() {
            true => write!(text, "\nNo topic is selected."),
            false => write!(text, "\nSelected: {}", selected.join(", ")),
        };
        if let Some(focus) = &self.focus {
            let _ = write!(text, "\nOnly the branch {} is shown.", name(focus));
        }
        if let Some(verdict) = self.assistant.verdict {
            let _ = write!(text, "\n{verdict}");
        }
        text
    }

    fn attach_pdf(&mut self, cx: &mut Context<Self>) {
        let picked = platform::pick_file(cx, &["pdf"]);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Some(file)) if !file.bytes.starts_with(b"%PDF") => {
                    this.show_message("Only PDF files can be read", cx);
                }
                Ok(Some(file)) if file.bytes.len() > LARGEST_PDF => {
                    this.show_message("This PDF is too large", cx);
                }
                Ok(Some(file)) => {
                    this.assistant.pdf = Some((file.name, file.bytes));
                    cx.notify();
                }
                Ok(None) => {}
                Err(error) => this.show_message(format!("{error:#}"), cx),
            })
            .ok();
        })
        .detach();
    }

    // ---- rendering -----------------------------------------------------

    pub(super) fn render_assistant(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette();
        let ready = self.assistant.agent.is_some();
        let panel = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(330.))
            .h_full()
            .bg(palette.panel)
            .border_l_1()
            .border_color(palette.border)
            .child(self.assistant_header(palette, cx));
        if !ready {
            return panel.child(self.key_form(palette, cx));
        }
        panel
            .when(self.assistant.settings, |panel| {
                panel.child(self.assistant_settings(palette, cx))
            })
            .child(self.render_entries(palette, cx))
            .child(self.question_box(palette, cx))
    }

    fn assistant_header(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let button = |name: &'static str, hint, on, run: fn(&mut Self, &mut Context<Self>)| {
            icon_button(
                hint,
                name,
                hint,
                on,
                palette,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    run(this, cx);
                    cx.notify();
                }),
            )
        };
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(8.))
            .pl(px(14.))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Assistant"),
            )
            .when(self.assistant.agent.is_some(), |header| {
                let settings = self.assistant.settings;
                header
                    .child(button(
                        "message-square-plus",
                        "New conversation",
                        false,
                        Self::forget_conversation,
                    ))
                    .child(button(
                        "settings-2",
                        "Model and key",
                        settings,
                        |this, _| this.assistant.settings = !this.assistant.settings,
                    ))
            })
            .child(icon_button(
                "close-assistant",
                "x",
                "Close",
                false,
                palette,
                cx.listener(|this, _, window, cx| {
                    this.toggle_assistant(window, cx);
                    cx.notify();
                }),
            ))
    }

    fn key_form(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let paragraph = |text: &'static str| div().text_color(palette.muted).child(text);
        let problem = self
            .assistant
            .entries
            .last()
            .map(|entry| entry.text.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(14.))
            .child(
                "Ask Claude to expand, summarise or reorganise your map, or to turn a PDF or web \
                 page into one. You see every change on the map and keep or discard it.",
            )
            .child(paragraph(
                "This needs your own Claude API key. Your questions, the documents you add and \
                 the parts of the map Claude reads are sent to Anthropic, which bills your \
                 account and keeps the data for 30 days. Nothing is sent until you ask \
                 something.",
            ))
            .child(self.field_box(&self.fields.key, palette))
            .children(problem.map(|problem| div().child(problem)))
            .child(
                row()
                    .child(
                        chip("use-key", true, palette)
                            .child("Use this key")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let field = this.fields.key.clone();
                                this.key_event(&field, &InputEvent::Submit, window, cx);
                            })),
                    )
                    .child(
                        chip("get-key", false, palette)
                            .child("Get a key")
                            .on_click(|_, _, cx| cx.open_url(KEYS_PAGE)),
                    ),
            )
            .child(paragraph(platform::KEY_STORAGE))
            .children(self.live_switch(palette, cx))
    }

    fn assistant_settings(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let current = self.assistant.model;
        let models = MODELS.iter().map(|model| {
            chip(model.id, model == current, palette)
                .justify_between()
                .child(model.name)
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(palette.muted)
                        .child(model.hint),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.choose_model(model, cx)))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(14.))
            .border_b_1()
            .border_color(palette.border)
            .children(models)
            .child(div().text_color(palette.muted).child(
                "If a model declines a request, another Claude model may answer it instead.",
            ))
            .child(
                chip("remove-key", false, palette)
                    .child("Remove the API key")
                    .on_click(cx.listener(|this, _, _, cx| this.remove_key(cx))),
            )
            .children(self.live_switch(palette, cx))
    }

    fn live_switch(&self, palette: Palette, cx: &Context<Self>) -> Option<Div> {
        let on = self.live.is_some();
        let switch = chip("live", on, palette)
            .child(if on { "On" } else { "Off" })
            .on_click(cx.listener(move |this, _, _, cx| this.set_live(!on, cx)));
        let text = div().child("Let other assistants use the open map").child(
            div().text_color(palette.muted).child(
                "For programs on this computer that you connected to CyberMind's MCP server.",
            ),
        );
        platform::HAS_LIVE_CALLS.then(|| {
            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .pt(px(12.))
                .mt(px(4.))
                .border_t_1()
                .border_color(palette.border)
                .child(text.flex_1().min_w_0())
                .child(switch)
        })
    }

    fn render_entries(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let entries = self.assistant.entries.iter().map(|entry| {
            let text = div().max_w_full().child(entry.text.clone());
            match entry.speaker {
                Speaker::User => text
                    .ml(px(28.))
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .bg(palette.active),
                Speaker::Claude => text,
                Speaker::Status => text.text_size(px(12.)).text_color(palette.muted),
            }
        });
        let working = self.assistant.answer.is_some();
        let list = div()
            .id("conversation")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.assistant.scroll)
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(14.))
            .py(px(8.));
        if self.assistant.entries.is_empty() {
            let shortcuts = SHORTCUTS.map(|(name, prompt)| {
                chip(name, false, palette)
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.ask(prompt.to_owned(), cx)))
            });
            return list
                .child(
                    div()
                        .text_color(palette.muted)
                        .child("About the selected topic:"),
                )
                .child(row().children(shortcuts))
                .child(div().text_color(palette.muted).child(
                    "Or write what you want. Add a PDF or the address of a web page to turn it \
                     into a map.",
                ))
                .into_any_element();
        }
        list.children(entries)
            .when(working, |list| {
                list.child(div().text_color(palette.accent).child("Working…"))
            })
            .into_any_element()
    }

    fn question_box(&self, palette: Palette, cx: &Context<Self>) -> Div {
        let working = self.assistant.answer.is_some();
        let pdf = self.assistant.pdf.as_ref().map(|(name, _)| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(icon("file-text", 15., palette.muted))
                .child(div().flex_1().min_w_0().truncate().child(name.clone()))
                .child(icon_button(
                    "remove-pdf",
                    "x",
                    "Remove",
                    false,
                    palette,
                    cx.listener(|this, _, _, cx| {
                        this.assistant.pdf = None;
                        cx.notify();
                    }),
                ))
        });
        let send = if working {
            icon_button(
                "stop-answer",
                "square",
                "Stop",
                true,
                palette,
                cx.listener(|this, _, _, cx| this.stop_answer(cx)),
            )
        } else {
            icon_button(
                "send",
                "arrow-up",
                "Send",
                true,
                palette,
                cx.listener(|this, _, _, cx| {
                    let text = this.fields.question.read(cx).text().trim().to_owned();
                    this.ask(text, cx);
                }),
            )
        };
        let buttons = div()
            .flex()
            .items_center()
            .child(icon_button(
                "add-pdf",
                "paperclip",
                "Add a PDF",
                false,
                palette,
                cx.listener(|this, _, _, cx| this.attach_pdf(cx)),
            ))
            .child(
                div()
                    .flex_1()
                    .px(px(6.))
                    .text_size(px(11.5))
                    .text_color(palette.muted)
                    .child(self.assistant.model.name),
            )
            .child(send);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(12.))
            .border_t_1()
            .border_color(palette.border)
            .children(pdf)
            .child(self.field_box(&self.fields.question, palette))
            .child(buttons)
    }
}
