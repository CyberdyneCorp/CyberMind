//! Copying and pasting topics and shapes.

use anyhow::Result;
use cybermind_core::export::plain_text;
use cybermind_core::xmind::Report;
use cybermind_core::{Relationship, Sheet, Target, TopicId, TopicTree, import, mermaid};
use gpui::{ClipboardItem, Context};

use super::dialogs::Dialog;
use super::{Editor, Selection};
use crate::commands::Command;

/// How far copies of shapes that were placed by hand are from the originals.
const SHIFT: f32 = 40.;

/// What was copied last, with everything that plain text cannot hold.
#[derive(Clone)]
pub struct Copied {
    /// What other programs get.
    text: String,
    trees: Vec<TopicTree>,
    /// Connectors between copied shapes.
    lines: Vec<Relationship>,
    /// Participants that copied steps need and that were not copied.
    others: Vec<TopicTree>,
    from_diagram: bool,
}

impl Copied {
    fn new(sheet: &Sheet, ids: &[TopicId]) -> Copied {
        let from_diagram = sheet.is_diagram();
        let sheet = &sheet.without_halves(ids);
        let ids = ids.iter().copied();
        let ids: Vec<TopicId> = ids.filter(|id| sheet.get(*id).is_some()).collect();
        let text = if from_diagram {
            mermaid::text_of(sheet, &ids)
        } else {
            // `plain_text` adds floating topics to the root's outline.
            ids.iter().map(|id| plain_text(sheet, *id)).collect()
        };
        let mut trees: Vec<TopicTree> = ids.iter().map(|id| sheet.tree(*id)).collect();
        trees.iter_mut().for_each(TopicTree::drop_outside_links);
        let all: Vec<TopicId> = ids.iter().flat_map(|id| sheet.subtree(*id)).collect();
        let inside = |line: &&Relationship| all.contains(&line.from) && all.contains(&line.to);
        let lines = sheet.relationships.iter().filter(|_| from_diagram);
        Copied {
            text,
            trees,
            lines: lines.filter(inside).cloned().collect(),
            others: sheet.others_needed(&ids),
            from_diagram,
        }
    }

    /// Adds copies to a diagram. In sequences they go after `beside`.
    fn add_shapes(
        self,
        sheet: &mut Sheet,
        parent: TopicId,
        beside: Option<TopicId>,
    ) -> Result<Vec<TopicId>> {
        if !self.from_diagram {
            return Ok(sheet.add_outlines(parent, &self.trees));
        }
        if sheet.is_sequence() {
            return sheet.paste_steps(self.trees, self.others, beside);
        }
        let mut trees = self.trees;
        trees.iter_mut().for_each(shift);
        Ok(sheet.paste(parent, trees, &self.lines))
    }
}

fn shift(tree: &mut TopicTree) {
    tree.position = tree.position.map(|(x, y)| (x + SHIFT, y + SHIFT));
    tree.children.iter_mut().for_each(shift);
}

/// Sheet numbers mean something else in another file.
fn drop_sheet_links(tree: &mut TopicTree) {
    if matches!(tree.content.link, Some(Target::Sheet { .. })) {
        tree.content.link = None;
    }
    tree.children.iter_mut().for_each(drop_sheet_links);
    let summaries = tree.summaries.iter_mut();
    summaries.for_each(|summary| drop_sheet_links(&mut summary.content));
}

impl Editor {
    /// Called when another document takes the place of the open one.
    pub(super) fn clipboard_leaves_document(&mut self) {
        if let Some(copied) = &mut self.clipboard {
            copied.trees.iter_mut().for_each(drop_sheet_links);
        }
    }

    pub(super) fn run_clipboard(&mut self, command: Command, cx: &mut Context<Self>) {
        let ids = self.current().topmost(self.topics());
        match command {
            Command::Cut => {
                self.copy(&ids, cx);
                self.delete_selection(cx);
            }
            Command::Copy => self.copy(&ids, cx),
            Command::Paste => self.paste(cx),
            Command::Duplicate => {
                let copies = self.edit(cx, |sheet| {
                    if sheet.is_diagram() {
                        return duplicate_shapes(sheet, &ids);
                    }
                    let copy = |id: &TopicId| duplicate(sheet, *id);
                    Ok(ids.iter().filter_map(copy).collect())
                });
                self.added(copies, cx);
            }
            _ => {}
        }
    }

    /// Other programs get an indented outline or Mermaid text, CyberMind keeps
    /// the full topics.
    fn copy(&mut self, ids: &[TopicId], cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let copied = Copied::new(self.current(), ids);
        if copied.trees.is_empty() {
            return self.show_message("An activation is only copied with both of its ends", cx);
        }
        cx.write_to_clipboard(ClipboardItem::new_string(copied.text.clone()));
        self.clipboard = Some(copied);
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let read = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let item = read.await;
            this.update(cx, |this, cx| {
                let item = item.ok().flatten();
                if !this.paste_image(item.as_ref(), cx) {
                    this.paste_text(item.and_then(|item| item.text()), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `None` means the system clipboard was not readable.
    pub(super) fn paste_text(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        let same = |a: &str, b: &str| a.replace("\r\n", "\n").trim() == b.trim();
        let copied = match (&self.clipboard, text) {
            (Some(copied), None) => copied.clone(),
            (Some(copied), Some(text)) if same(&text, &copied.text) => copied.clone(),
            (_, Some(text)) if mermaid::is_diagram_text(&text) => {
                return self.paste_diagram(&text, cx);
            }
            (_, Some(text)) if !text.trim().is_empty() => {
                let tree = import::tree_from_text(&text, "");
                Copied {
                    text,
                    // Several top-level lines come wrapped in an untitled topic.
                    trees: if tree.content.title.is_empty() {
                        tree.children
                    } else {
                        vec![tree]
                    },
                    lines: Vec::new(),
                    others: Vec::new(),
                    from_diagram: false,
                }
            }
            _ => return,
        };
        let sheet = self.current();
        let parent = match self.primary() {
            Some(id) if sheet.is_diagram() && !sheet.is_group(id) => sheet.topic(id).parent,
            other => other,
        };
        let parent = parent.unwrap_or(sheet.root);
        let beside = self.primary();
        let added = self.edit(cx, |sheet| {
            if sheet.is_diagram() {
                copied.add_shapes(sheet, parent, beside)
            } else {
                Ok(sheet.paste(parent, copied.trees, &copied.lines))
            }
        });
        self.added(added, cx);
    }

    /// Selects copies, or says why there are none.
    fn added(&mut self, copies: Result<Vec<TopicId>>, cx: &mut Context<Self>) {
        match copies {
            Ok(ids) if ids.is_empty() => {}
            Ok(ids) => self.select(Selection::Topics(ids), cx),
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }

    /// Mermaid text becomes a sheet of its own.
    fn paste_diagram(&mut self, text: &str, cx: &mut Context<Self>) {
        match import::diagram(text, "") {
            Ok((mut sheet, skipped)) => {
                let kind = sheet.diagram.unwrap_or_default().kind;
                kind.name().clone_into(&mut sheet.title);
                let old = self.current();
                sheet.theme.clone_from(&old.theme);
                sheet.own_theme.clone_from(&old.own_theme);
                self.add_sheet(sheet, cx);
                if !skipped.is_empty() {
                    self.dialog = Some(Dialog::Report(Report {
                        skipped,
                        ..Report::default()
                    }));
                }
            }
            Err(error) => self.show_message(format!("{error:#}"), cx),
        }
    }
}

/// Copies a topic next to the original.
fn duplicate(sheet: &mut Sheet, id: TopicId) -> Option<TopicId> {
    if id == sheet.root {
        return None;
    }
    let tree = sheet.tree(id);
    let topic = sheet.topic(id);
    match (topic.parent, sheet.index_in_parent(id), topic.position) {
        (Some(parent), Some(index), _) => Some(sheet.insert(parent, index + 1, tree)),
        (None, _, Some((x, y))) => Some(sheet.insert_floating((x + 40., y + 60.), tree)),
        _ => None,
    }
}

fn duplicate_shapes(sheet: &mut Sheet, ids: &[TopicId]) -> Result<Vec<TopicId>> {
    let Some(first) = ids.first() else {
        return Ok(Vec::new());
    };
    let parent = sheet.topic(*first).parent.unwrap_or(sheet.root);
    Copied::new(sheet, ids).add_shapes(sheet, parent, ids.last().copied())
}
