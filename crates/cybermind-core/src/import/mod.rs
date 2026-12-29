//! Readers. Every importer produces a [`TopicTree`], so they share one path
//! into the document.

mod markdown;
mod mermaid;
mod text;
mod xml;

use anyhow::{Context, Result, bail, ensure};

use crate::mermaid::{Flowchart, is_flowchart};
use crate::model::{Document, Sheet, TopicTree};
use crate::xmind::Report;

pub use markdown::markdown;
pub(crate) use markdown::numbered;
pub use mermaid::mermaid;
pub(crate) use text::indentation;
pub use text::plain_text;
pub use xml::{freemind, opml};

/// Deeper trees than this are refused rather than risking a stack overflow.
pub(crate) const MAX_DEPTH: usize = 200;

/// File extensions [`open`] understands.
pub const EXTENSIONS: [&str; 10] = [
    "cybermind",
    "xmind",
    "md",
    "markdown",
    "mmd",
    "opml",
    "mm",
    "txt",
    "json",
    "xml",
];

/// Reads a file, choosing the format by extension and then by content.
pub fn open(name: &str, bytes: &[u8]) -> Result<Document> {
    Ok(open_with_report(name, bytes)?.0)
}

/// Like [`open`], and tells what of the file cannot be shown.
pub fn open_with_report(name: &str, bytes: &[u8]) -> Result<(Document, Report)> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let extension = extension.to_ascii_lowercase();
    if extension == "xmind" || bytes.starts_with(b"PK") {
        return crate::xmind::read(bytes);
    }
    let text = std::str::from_utf8(bytes).context("the file is not UTF-8 text")?;
    let text = text.trim_start_matches('\u{feff}');
    match extension.as_str() {
        "md" | "markdown" if !starts_like_mermaid(text) => return open_markdown(stem, text),
        "cybermind" | "json" | "opml" | "mm" | "xml" => {}
        _ if is_flowchart(text) => {
            let (sheet, skipped) = diagram(text, stem)?;
            return Ok((Document::from_sheet(sheet), Report::skipped(skipped)));
        }
        _ => {}
    }
    Ok((open_text(stem, &extension, text)?, Report::default()))
}

/// A sheet from a Mermaid flowchart, and the lines that were left out.
pub fn diagram(text: &str, title: &str) -> Result<(Sheet, Vec<String>)> {
    let mut chart = Flowchart::read(text)?;
    let skipped = std::mem::take(&mut chart.skipped);
    Ok((chart.into_sheet(title), skipped))
}

/// A map from the headings and lists, and a diagram from every flowchart.
fn open_markdown(stem: &str, text: &str) -> Result<(Document, Report)> {
    let mut rest = String::new();
    let mut sheets = Vec::new();
    let mut skipped = Vec::new();
    // Text and the insides of code fences alternate.
    let mut block: Option<String> = None;
    let mut heading = stem.to_owned();
    for line in text.split_inclusive('\n') {
        let fence = line.trim_start().starts_with("```");
        match &mut block {
            Some(code) => {
                code.push_str(line);
                if !fence {
                    continue;
                }
                let code = block.take().unwrap_or_default();
                match diagram(&code, &heading) {
                    Ok((sheet, lines)) => {
                        sheets.push(sheet);
                        skipped.extend(lines);
                    }
                    // Not a flowchart, or one with a mistake.
                    Err(_) => rest.push_str(&code),
                }
            }
            None if fence => block = Some(line.to_owned()),
            None => {
                if let Some(title) = line.strip_prefix('#') {
                    heading = title.trim_start_matches('#').trim().to_owned();
                }
                rest.push_str(line);
            }
        }
    }
    rest.push_str(&block.unwrap_or_default());
    let mut lines = rest.lines().filter(|line| !line.trim().is_empty());
    let only_title = lines.next().is_none_or(|line| line.starts_with('#'));
    if sheets.is_empty() || !only_title || lines.next().is_some() {
        let map = Sheet::from_tree(stem, checked(markdown(&rest, stem))?);
        sheets.insert(0, map);
    }
    let mut document = Document::from_sheet(sheets.remove(0));
    document.sheets.extend(sheets);
    Ok((document, Report::skipped(skipped)))
}

fn open_text(stem: &str, extension: &str, text: &str) -> Result<Document> {
    let tree = match extension {
        "cybermind" | "json" => return Document::from_json(text),
        "mmd" | "mermaid" | "md" | "markdown" => mermaid(text)?,
        "opml" => opml(text)?,
        "mm" => freemind(text)?,
        "xml" if text.contains("<opml") => opml(text)?,
        "xml" if text.contains("<map") => freemind(text)?,
        "txt" | "" => tree_from_text(text, stem),
        other => bail!("files of type .{other} cannot be opened"),
    };
    let sheet = Sheet::from_tree(stem, checked(tree)?);
    Ok(Document::from_sheet(sheet))
}

/// Understands pasted text: Mermaid, Markdown or an indented outline.
pub fn tree_from_text(text: &str, fallback_title: &str) -> TopicTree {
    if starts_like_mermaid(text)
        && let Ok(tree) = mermaid(text)
    {
        return tree;
    }
    if looks_like_markdown(text) {
        markdown(text, fallback_title)
    } else {
        plain_text(text, fallback_title)
    }
}

/// The topics an outline lists, without a common root.
pub fn topics(outline: &str) -> Result<Vec<TopicTree>> {
    let tree = checked(tree_from_text(outline, ""))?;
    let listed = tree.content.title.is_empty() && !tree.children.is_empty();
    let topics = if listed { tree.children } else { vec![tree] };
    ensure!(
        topics.iter().any(|topic| !topic.content.title.is_empty()),
        "the outline has no topics"
    );
    Ok(topics)
}

fn starts_like_mermaid(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with("mindmap") || text.starts_with("```mermaid")
}

fn looks_like_markdown(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("# ")
            || line.starts_with("## ")
            || line.starts_with("- ")
            || line.starts_with("* ")
    })
}

fn checked(tree: TopicTree) -> Result<TopicTree> {
    fn depth(tree: &TopicTree) -> usize {
        1 + tree.children.iter().map(depth).max().unwrap_or(0)
    }
    ensure!(
        depth(&tree) <= MAX_DEPTH,
        "the outline is nested too deeply"
    );
    Ok(tree)
}

/// Builds a tree from `(level, topic)` rows. A row becomes a child of the
/// closest earlier row with a smaller level.
pub(crate) struct OutlineBuilder {
    /// Path from the root to the last inserted topic.
    open: Vec<(usize, TopicTree)>,
    done: Vec<TopicTree>,
}

impl OutlineBuilder {
    pub fn new() -> Self {
        OutlineBuilder {
            open: Vec::new(),
            done: Vec::new(),
        }
    }

    pub fn push(&mut self, level: usize, topic: TopicTree) {
        while self.open.last().is_some_and(|(open, _)| *open >= level) {
            self.close_last();
        }
        // Clamp runaway nesting instead of failing on odd indentation.
        if self.open.len() >= MAX_DEPTH - 2 {
            self.close_last();
        }
        self.open.push((level, topic));
    }

    pub fn last(&mut self) -> Option<&mut TopicTree> {
        self.open.last_mut().map(|(_, topic)| topic)
    }

    fn close_last(&mut self) {
        let Some((_, topic)) = self.open.pop() else {
            return;
        };
        match self.open.last_mut() {
            Some((_, parent)) => parent.children.push(topic),
            None => self.done.push(topic),
        }
    }

    /// The single root, or a new root titled `title` above several.
    pub fn finish(mut self, title: &str) -> TopicTree {
        while !self.open.is_empty() {
            self.close_last();
        }
        if self.done.len() == 1 {
            return self.done.remove(0);
        }
        TopicTree::new(title).with(self.done)
    }
}
