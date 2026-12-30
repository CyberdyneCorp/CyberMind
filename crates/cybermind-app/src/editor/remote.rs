//! Changes to the map that come from an assistant: marked on the map until the
//! user keeps or discards them.

use anyhow::Result;
use cybermind_core::{Document, Sheet, Topic, TopicId, tools};
use futures::StreamExt;
use gpui::prelude::*;
use gpui::{ClickEvent, Context, FontWeight, div, px};
use serde_json::Value;

use super::Editor;
use crate::platform::{self, LiveCall};
use crate::ui::Palette;

/// What an assistant changed since the user last had a say.
pub(super) struct Pending {
    before: Document,
    after: Document,
    /// Topics that are new or different, by sheet.
    marked: Vec<Vec<TopicId>>,
    /// Connectors of diagrams that are new or different, by sheet.
    lines: Vec<Vec<usize>>,
    added: usize,
    changed: usize,
    removed: usize,
    /// Steps with the same key undo together.
    key: String,
}

fn differs(before: &Topic, after: &Topic) -> bool {
    before.parent != after.parent
        || before.content != after.content
        || before.boundaries != after.boundaries
        || before.summaries != after.summaries
}

/// Two connectors that are the same count as two.
fn new_lines(before: Option<&Sheet>, after: &Sheet) -> Vec<usize> {
    if !after.is_diagram() {
        return Vec::new();
    }
    let mut old: Vec<_> = before.map_or(Vec::new(), |sheet| sheet.relationships.clone());
    let lines = after.relationships.iter().enumerate();
    let lines = lines.filter(|(_, line)| match old.iter().position(|o| o == *line) {
        Some(index) => {
            old.swap_remove(index);
            false
        }
        None => true,
    });
    lines.map(|(index, _)| index).collect()
}

impl Pending {
    fn new(before: Document, after: Document, key: String) -> Self {
        let mut pending = Pending {
            marked: Vec::new(),
            lines: Vec::new(),
            added: 0,
            changed: 0,
            removed: 0,
            key,
            before,
            after,
        };
        let sheets = pending.after.sheets.iter().enumerate();
        for (index, sheet) in sheets {
            let old = pending.before.sheets.get(index);
            let old_topic = |id: TopicId| old.and_then(|old: &Sheet| old.get(id));
            let mut marked = Vec::new();
            for topic in sheet.topics.values() {
                match old_topic(topic.id) {
                    None => pending.added += 1,
                    Some(old) if differs(old, topic) => pending.changed += 1,
                    Some(_) => continue,
                }
                marked.push(topic.id);
            }
            let old_sheet = old;
            let old = old.iter().flat_map(|old| old.topics.keys());
            pending.removed += old.filter(|id| sheet.get(**id).is_none()).count();
            pending.marked.push(marked);
            pending.lines.push(new_lines(old_sheet, sheet));
        }
        pending
    }

    fn summary(&self) -> String {
        let parts = [
            (self.added, "added"),
            (self.changed, "changed"),
            (self.removed, "removed"),
        ];
        let parts = parts.iter().filter(|(count, _)| *count > 0);
        let parts: Vec<String> = parts
            .map(|(count, what)| format!("{count} {what}"))
            .collect();
        match parts.is_empty() {
            true => "The map was changed".to_owned(),
            false => format!("Topics: {}", parts.join(", ")),
        }
    }
}

impl Editor {
    /// Runs a tool of an assistant on the open map.
    pub(super) fn remote_call(
        &mut self,
        sheet: usize,
        tool: &str,
        args: Value,
        cx: &mut Context<Self>,
    ) -> Result<String> {
        let before = self.history.document().clone();
        let (start, key) = match &self.pending {
            Some(pending) => (pending.before.clone(), pending.key.clone()),
            None => {
                self.remote_steps += 1;
                (before, format!("remote:{}", self.remote_steps))
            }
        };
        let call = |document: &mut Document| tools::call(document, sheet, tool, args);
        let (result, changed) = self.history.suggest(&key, call);
        if !changed {
            self.tell_refusal(cx);
        } else {
            let after = self.history.document().clone();
            self.pending = Some(Pending::new(start, after, key));
            self.document_changed(cx);
        }
        result
    }

    /// Lets assistants in other programs use the open map, through the MCP
    /// server that comes with the app.
    pub(super) fn set_live(&mut self, on: bool, cx: &mut Context<Self>) {
        self.live = None;
        if on {
            match platform::live_calls() {
                Ok((listener, mut calls)) => {
                    self.live = Some(cx.spawn(async move |this, cx| {
                        let _listening = listener;
                        while let Some(call) = calls.next().await {
                            let done = this.update(cx, |this, cx| this.live_call(call, cx));
                            if done.is_err() {
                                break;
                            }
                        }
                    }));
                }
                Err(error) => self.show_message(format!("{error:#}"), cx),
            }
        }
        self.schedule_autosave(cx);
        cx.notify();
    }

    pub(super) fn live_call(&mut self, call: LiveCall, cx: &mut Context<Self>) {
        let result = self.remote_call(self.sheet, &call.tool, call.args, cx);
        self.show_changes(cx);
        // The other program may have given up.
        call.answer.send(result).ok();
    }

    /// Any other change means that the user goes on with what is there.
    pub(super) fn check_pending(&mut self) {
        let document = self.history.document();
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.after != *document)
        {
            self.pending = None;
        }
    }

    /// Others have changed the map below what an assistant suggests.
    pub(super) fn update_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if let Some(live) = self.history.shared().filter(|live| live.has_draft()) {
            let (before, after) = (live.settled_document(), live.document());
            self.pending = Some(Pending::new(before.clone(), after.clone(), pending.key));
        }
    }

    pub(super) fn keep_changes(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_none() {
            return;
        }
        match self.history.agree() {
            Ok(()) => {
                self.pending = None;
                self.assistant.verdict = Some("The user kept your last changes.");
                if self.history.shared().is_some() {
                    self.document_changed(cx);
                }
            }
            Err(problem) => self.show_message(problem.to_string(), cx),
        }
        cx.notify();
    }

    pub(super) fn discard_changes(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.history.disagree(&pending.before);
        self.assistant.verdict = Some("The user discarded your last changes.");
        self.document_changed(cx);
    }

    /// Topics to mark on the sheet that is shown.
    pub(super) fn marked(&self) -> &[TopicId] {
        let pending = self.pending.as_ref();
        let marked = pending.and_then(|pending| pending.marked.get(self.sheet));
        marked.map_or(&[], Vec::as_slice)
    }

    /// Connectors to mark on the sheet that is shown.
    pub(super) fn marked_lines(&self) -> &[usize] {
        let pending = self.pending.as_ref();
        let lines = pending.and_then(|pending| pending.lines.get(self.sheet));
        lines.map_or(&[], Vec::as_slice)
    }

    /// Brings changes into view that would otherwise go unnoticed.
    pub(super) fn show_changes(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = &self.pending else {
            return;
        };
        let has_marks = |marked: &Vec<TopicId>| !marked.is_empty();
        if self.marked().is_empty()
            && let Some(sheet) = pending.marked.iter().position(has_marks)
        {
            self.show_sheet(sheet, cx);
        }
        let view = self.camera.visible(self.viewport.get());
        let hidden = |id: &TopicId| {
            let node = self.layout.nodes.get(id);
            node.is_some_and(|node| node.rect.union(&view) != view)
        };
        if self.marked().iter().any(hidden) {
            self.fit(cx);
        }
    }

    pub(super) fn render_pending(
        &self,
        palette: Palette,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let summary = self.pending.as_ref()?.summary();
        let button = |name: &'static str, strong: bool| {
            div()
                .id(name)
                .px(px(12.))
                .py(px(5.))
                .rounded(px(7.))
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .border_1()
                .border_color(palette.border)
                .when(strong, |button| {
                    button.bg(palette.accent).text_color(palette.on_accent)
                })
                .when(!strong, |button| {
                    button.hover(|style| style.bg(palette.hover))
                })
                .child(name)
        };
        let bar = div()
            .id("pending")
            .flex()
            .items_center()
            .gap(px(8.))
            .p(px(7.))
            .pl(px(14.))
            .rounded(px(11.))
            .bg(palette.raised)
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .occlude()
            .child(div().mr(px(6.)).child(summary))
            .child(
                button("Discard", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.discard_changes(cx))),
            )
            .child(
                button("Keep", true)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.keep_changes(cx))),
            );
        let line = div().absolute().top(px(14.)).left_0().right_0();
        Some(line.flex().justify_center().child(bar))
    }
}
