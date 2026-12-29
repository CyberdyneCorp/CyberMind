//! Text formats that list topics one per line.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use super::{below, one_line, roots, web_link};
use crate::date::Date;
use crate::math::{self, Piece};
use crate::model::{Content, Shape, Sheet, TopicId};
use crate::note;

/// Topics up to this depth become Markdown headings, the rest nested lists.
const HEADING_DEPTH: usize = 2;
/// Marks a quoted line as a callout, also when it is read again.
pub(crate) const CALLOUT: &str = "💬 ";

pub fn markdown(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::new();
    for (index, id) in roots(sheet, root).into_iter().enumerate() {
        markdown_topic(sheet, id, index.min(1), &mut out);
    }
    let related: Vec<_> = sheet
        .relationships
        .iter()
        .filter(|_| root == sheet.root)
        .collect();
    if !related.is_empty() {
        out.push_str("\n## Relationships\n\n");
        for r in related {
            let from = markdown_escape(&one_line(sheet.content(r.from).caption()));
            let to = markdown_escape(&one_line(sheet.content(r.to).caption()));
            let title = markdown_escape(&one_line(&r.title));
            let separator = if title.is_empty() { "" } else { ": " };
            let _ = writeln!(out, "- {from} → {to}{separator}{title}");
        }
    }
    out.trim_start().to_owned()
}

fn markdown_topic(sheet: &Sheet, id: TopicId, depth: usize, out: &mut String) {
    let content = sheet.content(id);
    if depth < HEADING_DEPTH {
        let _ = writeln!(
            out,
            "\n{} {}\n",
            "#".repeat(depth + 1),
            markdown_title(content, true)
        );
        let quoted: Vec<String> = quoted(content).collect();
        for line in &quoted {
            let _ = writeln!(out, "> {line}");
        }
        if !quoted.is_empty() {
            out.push('\n');
        }
    } else {
        let indent = "  ".repeat(depth - HEADING_DEPTH);
        let _ = writeln!(out, "{indent}- {}", markdown_title(content, false));
        for line in quoted(content) {
            let _ = writeln!(out, "{indent}  > {line}");
        }
    }
    for child in below(sheet, id) {
        markdown_topic(sheet, child, depth + 1, out);
    }
}

/// Callouts first, then the lines of the note.
fn quoted(content: &Content) -> impl Iterator<Item = String> + '_ {
    let callouts = content.callouts.iter();
    let callouts = callouts.map(|c| format!("{CALLOUT}{}", one_line(&c.title)));
    callouts.chain(content.note.lines().map(str::to_owned))
}

fn markdown_title(content: &Content, heading: bool) -> String {
    let mut title = String::new();
    match content.markers.task {
        Some(done) if !heading => title.push_str(if done { "[x] " } else { "[ ] " }),
        Some(true) => title.push_str("✅ "),
        _ => {}
    }
    for sticker in &content.markers.stickers {
        title.push_str(sticker);
        title.push(' ');
    }
    let pieces = one_line(content.caption());
    let text: String = math::pieces(&pieces)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) => markdown_escape(text),
            Piece::Math(math) => math.source.to_owned(),
        })
        .collect();
    let text = match (content.style.strike, content.style.bold, heading) {
        (true, _, _) if !text.is_empty() => format!("~~{text}~~"),
        (_, Some(true), false) if !text.is_empty() => format!("**{text}**"),
        _ => text,
    };
    let link = content.address().trim();
    if link.is_empty() {
        title.push_str(&text);
    } else {
        let target = link
            .replace(' ', "%20")
            .replace('(', "%28")
            .replace(')', "%29");
        let _ = write!(title, "[{text}]({target})");
    }
    let _ = match (content.start, content.due) {
        (Some(start), Some(due)) => write!(title, " ({start} to {due})"),
        (Some(start), None) => write!(title, " (from {start})"),
        (None, Some(due)) => write!(title, " (due {due})"),
        (None, None) => Ok(()),
    };
    if let Some(priority) = content.markers.priority {
        let _ = write!(title, " (P{priority})");
    }
    for label in &content.labels {
        let _ = write!(title, " `{}`", label.replace('`', "'"));
    }
    title
}

pub(super) fn markdown_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for (index, c) in text.char_indices() {
        let at_start = index == 0 && matches!(c, '#' | '>' | '-' | '+');
        // `\$` means the same in a title and in Markdown.
        let dollar = c == '\\' && text[index + 1..].starts_with('$');
        if dollar {
            escaped.push(c);
            continue;
        }
        if at_start || matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '~') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Mermaid's `mindmap` diagram. It allows a single root.
pub fn mermaid_mindmap(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::from("mindmap\n");
    let mut next = 0;
    mermaid_node(sheet, root, 1, &mut next, &mut out);
    for id in roots(sheet, root).into_iter().skip(1) {
        mermaid_node(sheet, id, 2, &mut next, &mut out);
    }
    out
}

fn mermaid_node(sheet: &Sheet, id: TopicId, depth: usize, next: &mut usize, out: &mut String) {
    let content = sheet.content(id);
    let text = mermaid_text(content);
    let (open, close) = match (depth, content.style.shape) {
        (_, Some(Shape::Hexagon)) => ("{{", "}}"),
        (_, Some(Shape::Rectangle)) => ("[", "]"),
        (1, _) | (_, Some(Shape::Ellipse)) => ("((", "))"),
        (2, _) | (_, Some(Shape::Rounded | Shape::Pill)) => ("(", ")"),
        _ => ("[", "]"),
    };
    let indent = "  ".repeat(depth);
    let _ = writeln!(out, "{indent}n{next}{open}\"{text}\"{close}");
    *next += 1;
    for child in below(sheet, id) {
        mermaid_node(sheet, child, depth + 1, next, out);
    }
}

/// Quoted Mermaid text. Special characters use Mermaid's `#code;` entities.
fn mermaid_text(content: &Content) -> String {
    let title = mermaid_escape(&one_line(content.caption()));
    or_space(mermaid_marks(content) + &title)
}

/// Flowcharts, unlike mind maps, can show formulas between `$$`.
fn mermaid_math(content: &Content) -> String {
    let title = one_line(content.caption());
    let pieces = math::pieces(&title).into_iter().map(|piece| match piece {
        Piece::Text(text) => mermaid_escape(&math::plain(text)),
        Piece::Math(math) => {
            let latex = math.latex.trim().replace('<', "\\lt ");
            let latex = latex.replace('>', "\\gt ").replace('"', "''");
            format!("$${latex}$$")
        }
    });
    or_space(mermaid_marks(content) + &pieces.collect::<String>())
}

fn mermaid_marks(content: &Content) -> String {
    let mut marks: String = content.markers.stickers.join(" ");
    if !marks.is_empty() {
        marks.push(' ');
    }
    match content.markers.task {
        Some(true) => marks.push_str("☑ "),
        Some(false) => marks.push_str("☐ "),
        None => {}
    }
    marks
}

fn mermaid_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for (index, c) in text.char_indices() {
        match c {
            // Two of them would begin a setting such as `%%{init: …}%%`.
            '%' if text[index + 1..].starts_with('%') => escaped.push_str("#37;"),
            '"' => escaped.push_str("#quot;"),
            '#' => escaped.push_str("#35;"),
            '<' => escaped.push_str("#lt;"),
            '>' => escaped.push_str("#gt;"),
            '`' => escaped.push_str("#96;"),
            c => escaped.push(c),
        }
    }
    escaped
}

/// Mermaid does not accept empty text.
fn or_space(text: String) -> String {
    if text.is_empty() {
        " ".to_owned()
    } else {
        text
    }
}

/// A left-to-right Mermaid flowchart, which can also show relationships.
pub fn mermaid_flowchart(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::from("flowchart LR\n");
    let shown = shown(sheet, root);
    for id in &shown {
        let content = sheet.content(*id);
        let text = mermaid_math(content);
        let (open, close) = match content.style.shape {
            Some(Shape::Diamond) => ("{", "}"),
            Some(Shape::Hexagon) => ("{{", "}}"),
            Some(Shape::Rectangle) => ("[", "]"),
            Some(Shape::Pill | Shape::Ellipse) => ("([", "])"),
            _ if *id == root => ("([", "])"),
            _ => ("(", ")"),
        };
        let _ = writeln!(out, "  t{}{open}\"{text}\"{close}", id.0);
    }
    for (from, to) in edges(sheet, &shown) {
        let _ = writeln!(out, "  t{} --> t{}", from.0, to.0);
    }
    for r in visible_relationships(sheet, &shown) {
        let label = mermaid_text(&Content::titled(r.title.clone()));
        if r.title.trim().is_empty() {
            let _ = writeln!(out, "  t{} -.-> t{}", r.from.0, r.to.0);
        } else {
            let _ = writeln!(out, "  t{} -.->|\"{label}\"| t{}", r.from.0, r.to.0);
        }
    }
    for id in &shown {
        if let Some(fill) = sheet.content(*id).style.fill {
            let text = fill.readable_text().rgb_hex();
            let _ = writeln!(
                out,
                "  style t{} fill:{},color:{text}",
                id.0,
                fill.rgb_hex()
            );
        }
    }
    out
}

fn shown(sheet: &Sheet, root: TopicId) -> Vec<TopicId> {
    let roots = roots(sheet, root);
    roots.into_iter().flat_map(|id| sheet.subtree(id)).collect()
}

fn edges(sheet: &Sheet, shown: &[TopicId]) -> Vec<(TopicId, TopicId)> {
    let link = |id: &TopicId| below(sheet, *id).into_iter().map(|c| (*id, c)).collect();
    shown.iter().flat_map(|id| -> Vec<_> { link(id) }).collect()
}

fn visible_relationships<'a>(
    sheet: &'a Sheet,
    shown: &[TopicId],
) -> impl Iterator<Item = &'a crate::model::Relationship> {
    let shown: HashSet<TopicId> = shown.iter().copied().collect();
    sheet
        .relationships
        .iter()
        .filter(move |r| shown.contains(&r.from) && shown.contains(&r.to))
}

pub fn plantuml(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::from("@startmindmap\n");
    for id in roots(sheet, root) {
        plantuml_topic(sheet, id, 1, &mut out);
    }
    out.push_str("@endmindmap\n");
    out
}

fn plantuml_topic(sheet: &Sheet, id: TopicId, depth: usize, out: &mut String) {
    let content = sheet.content(id);
    let color = content.style.fill.map(|c| format!("[{}]", c.rgb_hex()));
    let stars = "*".repeat(depth);
    let _ = writeln!(
        out,
        "{stars}{} {}",
        color.unwrap_or_default(),
        one_line(content.caption())
    );
    for child in below(sheet, id) {
        plantuml_topic(sheet, child, depth + 1, out);
    }
}

pub fn graphviz(sheet: &Sheet, root: TopicId) -> String {
    let quote = |text: &str| {
        let text = one_line(text).replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{text}\"")
    };
    let mut out = String::from(
        "digraph mindmap {\n  rankdir=LR;\n  node [shape=box, style=\"rounded,filled\", fillcolor=\"#f4f4f8\"];\n",
    );
    let shown = shown(sheet, root);
    for id in &shown {
        let content = sheet.content(*id);
        let _ = write!(out, "  t{} [label={}", id.0, quote(content.caption()));
        if let Some(fill) = content.style.fill {
            let _ = write!(out, ", fillcolor=\"{}\"", fill.rgb_hex());
        }
        if let Some(link) = web_link(content.address()) {
            let _ = write!(out, ", URL={}", quote(link));
        }
        out.push_str("];\n");
    }
    for (from, to) in edges(sheet, &shown) {
        let _ = writeln!(out, "  t{} -> t{};", from.0, to.0);
    }
    for r in visible_relationships(sheet, &shown) {
        let _ = writeln!(
            out,
            "  t{} -> t{} [style=dashed, constraint=false, label={}];",
            r.from.0,
            r.to.0,
            quote(&r.title)
        );
    }
    out.push_str("}\n");
    out
}

/// Tab-indented text, which most mind map tools can paste as a tree.
pub fn plain_text(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::new();
    let mut depths: HashMap<TopicId, usize> = HashMap::new();
    for id in shown(sheet, root) {
        let parent = sheet.topic(id).parent;
        let depth = parent
            .and_then(|p| depths.get(&p))
            .map_or(0, |depth| depth + 1);
        depths.insert(id, depth);
        let title = one_line(sheet.content(id).caption());
        let _ = writeln!(out, "{}{title}", "\t".repeat(depth));
    }
    out
}

pub fn csv(sheet: &Sheet, root: TopicId) -> String {
    let field = |text: &str| {
        // A leading formula character would run as a formula in a spreadsheet.
        let risky = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
        let text = if risky {
            format!("'{text}")
        } else {
            text.to_owned()
        };
        if text.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text
        }
    };
    let mut out =
        String::from("id,parent,level,title,labels,priority,progress,task,start,due,link,note\n");
    for id in shown(sheet, root) {
        let topic = sheet.topic(id);
        let content = &topic.content;
        let number = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_default();
        let day = |date: Option<Date>| date.map(|d| d.to_string()).unwrap_or_default();
        let markers = &content.markers;
        let task = match markers.task {
            Some(true) => "done",
            Some(false) => "todo",
            None => "",
        };
        let row = [
            id.0.to_string(),
            number(topic.parent.map(|p| p.0)),
            sheet.depth(id).to_string(),
            field(content.caption()),
            field(&content.labels.join("; ")),
            number(markers.priority.map(u64::from)),
            markers
                .progress
                .map(|p| format!("{}%", u32::from(p) * 100 / 8))
                .unwrap_or_default(),
            task.to_owned(),
            day(content.start),
            day(content.due),
            field(content.address()),
            field(&note::plain(&content.note)),
        ];
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}
