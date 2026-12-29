//! Notes are Markdown, with formulas between dollar signs as in titles. Every
//! line break counts. This module reads them once for all exports, and turns
//! the HTML of XMind notes into Markdown.

mod html;
mod parse;
mod scene;

pub use html::{from_html, to_html};
pub use parse::{Block, Kind, Span, Style, escape, parse};
pub use scene::{Colors, layout};

use crate::math;

/// The words without any formatting.
pub fn plain(note: &str) -> String {
    let line = |block: &Block| {
        let text: String = block.spans.iter().map(Span::text).collect();
        match block.kind {
            Kind::Bullet(depth) => format!("{}• {text}", "  ".repeat(depth)),
            Kind::Number(depth, number) => format!("{}{number}. {text}", "  ".repeat(depth)),
            _ => text,
        }
    };
    let lines: Vec<String> = parse(note).iter().map(line).collect();
    lines.join("\n")
}

/// Whether the note is more than plain lines.
pub fn is_formatted(note: &str) -> bool {
    parse(note).iter().any(|block| {
        let plain =
            |span: &Span| !span.math && span.link.is_none() && span.style == Style::default();
        block.kind != Kind::Paragraph || !block.spans.iter().all(plain)
    })
}

/// Text and address of the links.
pub fn links(note: &str) -> Vec<(String, String)> {
    let spans = parse(note).into_iter().flat_map(|block| block.spans);
    let links = spans.filter_map(|span| Some((span.content, span.link?)));
    links.collect()
}

/// Why a formula in the note cannot be shown, if there is one.
pub fn problem(note: &str) -> Option<String> {
    let blocks = parse(note);
    let spans = blocks.iter().flat_map(|block| &block.spans);
    spans
        .filter(|span| span.math)
        .find_map(|span| math::problem(&span.content))
}
