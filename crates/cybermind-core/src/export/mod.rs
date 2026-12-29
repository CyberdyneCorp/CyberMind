//! Writers for every supported file format.

mod image;
mod markup;
mod office;
mod outline;

use anyhow::Result;

use crate::gantt::Gantt;
use crate::layout::Layout;
use crate::model::{Document, Sheet, TopicId};
use crate::scene::Scene;

pub(crate) use image::{OPTIONS as SVG_OPTIONS, formula_png};
pub use image::{pdf, png, svg};
pub use markup::{freemind, html, opml};
pub use office::{docx, pptx};
pub(crate) use outline::CALLOUT;
pub use outline::{
    csv, graphviz, markdown, mermaid_flowchart, mermaid_mindmap, plain_text, plantuml,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    CyberMind,
    XMind,
    Markdown,
    MermaidMindmap,
    MermaidFlowchart,
    PlantUml,
    Graphviz,
    Svg,
    Png,
    Pdf,
    Word,
    PowerPoint,
    Timeline,
    Html,
    Opml,
    FreeMind,
    Csv,
    Text,
}

impl Format {
    pub const ALL: [Format; 18] = [
        Format::CyberMind,
        Format::XMind,
        Format::Markdown,
        Format::MermaidMindmap,
        Format::MermaidFlowchart,
        Format::PlantUml,
        Format::Graphviz,
        Format::Svg,
        Format::Png,
        Format::Pdf,
        Format::Word,
        Format::PowerPoint,
        Format::Timeline,
        Format::Html,
        Format::Opml,
        Format::FreeMind,
        Format::Csv,
        Format::Text,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Format::CyberMind => "CyberMind",
            Format::XMind => "XMind",
            Format::Markdown => "Markdown",
            Format::MermaidMindmap => "Mermaid mindmap",
            Format::MermaidFlowchart => "Mermaid flowchart",
            Format::PlantUml => "PlantUML",
            Format::Graphviz => "Graphviz DOT",
            Format::Svg => "SVG image",
            Format::Png => "PNG image",
            Format::Pdf => "PDF document",
            Format::Word => "Word document",
            Format::PowerPoint => "PowerPoint slides",
            Format::Timeline => "Task timeline (PDF)",
            Format::Html => "Web page",
            Format::Opml => "OPML outline",
            Format::FreeMind => "FreeMind / Freeplane",
            Format::Csv => "CSV table",
            Format::Text => "Plain text",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::CyberMind => "cybermind",
            Format::XMind => "xmind",
            Format::Markdown => "md",
            Format::MermaidMindmap | Format::MermaidFlowchart => "mmd",
            Format::PlantUml => "puml",
            Format::Graphviz => "dot",
            Format::Svg => "svg",
            Format::Png => "png",
            Format::Pdf | Format::Timeline => "pdf",
            Format::Word => "docx",
            Format::PowerPoint => "pptx",
            Format::Html => "html",
            Format::Opml => "opml",
            Format::FreeMind => "mm",
            Format::Csv => "csv",
            Format::Text => "txt",
        }
    }

    /// Identifies the format in arguments; mostly its extension.
    pub fn id(self) -> &'static str {
        match self {
            Format::MermaidMindmap => "mermaid",
            Format::MermaidFlowchart => "mermaid-flowchart",
            Format::Timeline => "timeline",
            other => other.extension(),
        }
    }

    pub fn by_id(id: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|format| format.id() == id)
    }

    pub fn is_text(self) -> bool {
        use Format::*;
        !matches!(self, XMind | Png | Pdf | Word | PowerPoint | Timeline)
    }

    /// Whether images inside topics are part of the format.
    pub fn has_images(self) -> bool {
        use Format::*;
        matches!(
            self,
            CyberMind | XMind | Svg | Png | Pdf | Html | Word | PowerPoint
        )
    }

    /// Whether the whole document is written, not only one sheet.
    pub fn whole_document(self) -> bool {
        matches!(self, Format::CyberMind | Format::XMind)
    }
}

/// Exports sheet number `sheet`, or every sheet for the document formats.
/// `focus` limits single-sheet formats to one branch.
pub fn export(
    document: &Document,
    sheet: usize,
    focus: Option<TopicId>,
    format: Format,
) -> Result<Vec<u8>> {
    let sheet = document
        .sheets
        .get(sheet)
        .ok_or_else(|| anyhow::anyhow!("there is no sheet {sheet}"))?;
    let root = focus.unwrap_or(sheet.root);
    let text = match format {
        Format::CyberMind => document.to_json()?,
        Format::XMind => return crate::xmind::write(document),
        Format::Markdown => markdown(sheet, root),
        Format::MermaidMindmap => mermaid_mindmap(sheet, root),
        Format::MermaidFlowchart => mermaid_flowchart(sheet, root),
        Format::PlantUml => plantuml(sheet, root),
        Format::Graphviz => graphviz(sheet, root),
        Format::Svg => svg(&render(sheet, focus)),
        Format::Png => return png(&render(sheet, focus), 2.),
        Format::Pdf => return pdf(&render(sheet, focus)),
        Format::Word => return docx(sheet, root),
        Format::PowerPoint => return pptx(sheet, root),
        Format::Timeline => {
            let gantt = Gantt::new(sheet, focus, None, 26., 0.);
            anyhow::ensure!(!gantt.rows.is_empty(), "no topic has a start or due date");
            return pdf(&gantt.scene(sheet.look()));
        }
        Format::Html => html(sheet, root),
        Format::Opml => opml(sheet, root),
        Format::FreeMind => freemind(sheet, root),
        Format::Csv => csv(sheet, root),
        Format::Text => plain_text(sheet, root),
    };
    Ok(text.into_bytes())
}

fn render(sheet: &Sheet, focus: Option<TopicId>) -> Scene {
    let theme = sheet.look();
    Scene::build(sheet, theme, &Layout::compute(sheet, theme, focus))
}

/// The trees an outline has to show: the main one, then floating topics when
/// the whole sheet is exported.
fn roots(sheet: &Sheet, root: TopicId) -> Vec<TopicId> {
    let floating = sheet.floating.iter().filter(|_| root == sheet.root);
    std::iter::once(root).chain(floating.copied()).collect()
}

/// Children followed by summary topics.
fn below(sheet: &Sheet, id: TopicId) -> Vec<TopicId> {
    let topic = sheet.topic(id);
    let summaries = topic.summaries.iter().map(|s| s.topic);
    topic.children.iter().copied().chain(summaries).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn xml_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\n' => escaped.push_str("&#10;"),
            // Not allowed in XML 1.0, not even escaped.
            c if c.is_control() && !matches!(c, '\t' | '\r') => {}
            c => escaped.push(c),
        }
    }
    escaped
}

/// Only links that are safe to make clickable in an exported page.
pub(crate) fn web_link(link: &str) -> Option<&str> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        .then_some(link)
}
