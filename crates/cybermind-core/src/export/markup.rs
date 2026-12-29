//! XML and HTML outlines.

use std::fmt::Write;

use super::image::{formula, svg};
use super::{below, one_line, render, roots, web_link, xml_escape};
use crate::date;
use crate::math::{self, Formula, Piece};
use crate::model::{Sheet, TopicId};
use crate::note;
use crate::target::Target;

pub fn opml(sheet: &Sheet, root: TopicId) -> String {
    let title = xml_escape(&one_line(sheet.content(root).caption()));
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head><title>{title}</title></head>\n  <body>\n"
    );
    for id in roots(sheet, root) {
        opml_topic(sheet, id, 2, &mut out);
    }
    out.push_str("  </body>\n</opml>\n");
    out
}

fn opml_topic(sheet: &Sheet, id: TopicId, depth: usize, out: &mut String) {
    let content = sheet.content(id);
    let indent = "  ".repeat(depth);
    let _ = write!(
        out,
        "{indent}<outline text=\"{}\"",
        xml_escape(content.caption())
    );
    if !content.note.is_empty() {
        let _ = write!(out, " _note=\"{}\"", xml_escape(&content.note));
    }
    if !content.address().is_empty() {
        let address = xml_escape(content.address());
        let _ = write!(out, " type=\"link\" url=\"{address}\"");
    }
    if let Some(done) = content.markers.task {
        let _ = write!(
            out,
            " _status=\"{}\"",
            if done { "checked" } else { "unchecked" }
        );
    }
    let children = below(sheet, id);
    if children.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for child in children {
        opml_topic(sheet, child, depth + 1, out);
    }
    let _ = writeln!(out, "{indent}</outline>");
}

/// The `.mm` format of FreeMind and Freeplane. It has one root node.
pub fn freemind(sheet: &Sheet, root: TopicId) -> String {
    let mut out = String::from("<map version=\"1.0.1\">\n");
    freemind_topic(sheet, root, root, 0, &mut out);
    out.push_str("</map>\n");
    out
}

fn freemind_topic(sheet: &Sheet, id: TopicId, root: TopicId, depth: usize, out: &mut String) {
    let content = sheet.content(id);
    let indent = "  ".repeat(depth);
    let _ = write!(
        out,
        "{indent}<node ID=\"ID_{}\" TEXT=\"{}\"",
        id.0,
        xml_escape(content.caption())
    );
    if content.collapsed {
        out.push_str(" FOLDED=\"true\"");
    }
    if let Some(text) = content.style.text {
        let _ = write!(out, " COLOR=\"{}\"", text.rgb_hex());
    }
    if let Some(fill) = content.style.fill {
        let _ = write!(out, " BACKGROUND_COLOR=\"{}\"", fill.rgb_hex());
    }
    // Freeplane writes links between topics like this.
    let link = match &content.link {
        Some(Target::Topic { topic }) => format!("#ID_{}", topic.0),
        _ => content.address().to_owned(),
    };
    if !link.is_empty() {
        let _ = write!(out, " LINK=\"{}\"", xml_escape(&link));
    }
    out.push_str(">\n");
    if let Some(priority) = content.markers.priority {
        let _ = writeln!(out, "{indent}  <icon BUILTIN=\"full-{priority}\"/>");
    }
    match content.markers.task {
        Some(true) => {
            let _ = writeln!(out, "{indent}  <icon BUILTIN=\"button_ok\"/>");
        }
        Some(false) => {
            let _ = writeln!(out, "{indent}  <icon BUILTIN=\"unchecked\"/>");
        }
        None => {}
    }
    if !content.note.is_empty() {
        let paragraphs = note::to_html(&content.note, xml_escape);
        let _ = writeln!(
            out,
            "{indent}  <richcontent TYPE=\"NOTE\"><html><head/><body>{paragraphs}</body></html></richcontent>"
        );
    }
    for r in sheet.relationships.iter().filter(|r| r.from == id) {
        let _ = writeln!(
            out,
            "{indent}  <arrowlink DESTINATION=\"ID_{}\" MIDDLE_LABEL=\"{}\"/>",
            r.to.0,
            xml_escape(&r.title)
        );
    }
    let floating = roots(sheet, root)
        .into_iter()
        .skip(1)
        .filter(|_| id == root);
    for child in below(sheet, id).into_iter().chain(floating) {
        freemind_topic(sheet, child, root, depth + 1, out);
    }
    let _ = writeln!(out, "{indent}</node>");
}

/// A single self-contained page with a collapsible outline and no scripts.
pub fn html(sheet: &Sheet, root: TopicId) -> String {
    let theme = sheet.look();
    let title = xml_escape(&one_line(sheet.content(root).caption()));
    let mut out = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
body {{ margin: 0 auto; max-width: 52rem; padding: 2.5rem 1.25rem; background: {background}; color: {text}; font: 16px/1.55 "IBM Plex Sans", system-ui, sans-serif; }}
h1 {{ color: {accent}; }}
ul {{ list-style: none; margin: 0; padding-left: 1.25rem; border-left: 2px solid {accent}33; }}
li {{ margin: .3rem 0; }}
summary {{ cursor: pointer; }}
blockquote {{ margin: .25rem 0 .5rem; padding-left: .75rem; opacity: .75; }}
pre {{ white-space: pre-wrap; }}
blockquote > :first-child {{ margin-top: 0; }}
blockquote ul, blockquote ol {{ list-style: revert; border: 0; padding-left: 1.5rem; }}
blockquote p, blockquote pre {{ margin: 0; }}
.callout {{ padding: .1rem .5rem; border-radius: .6rem; border: 1px solid {accent}88; font-size: .85rem; }}
.label {{ font-size: .75rem; padding: .1rem .4rem; border-radius: .3rem; background: {accent}22; }}
.done {{ text-decoration: line-through; opacity: .65; }}
a {{ color: {accent}; }}
figure {{ margin: 1rem 0; }}
figure > svg {{ max-width: 100%; height: auto; }}
img {{ display: block; max-width: 100%; height: auto; margin: .3rem 0; border-radius: .3rem; }}
</style>
</head>
<body>
"#,
        background = theme.background.rgb_hex(),
        text = theme.text.rgb_hex(),
        accent = theme.branches[0].rgb_hex(),
    );
    for (index, id) in roots(sheet, root).into_iter().enumerate() {
        let level = if index == 0 { "h1" } else { "h2" };
        let _ = writeln!(out, "<{level}>{}</{level}>", html_title(sheet, id));
        html_note(sheet, id, &mut out);
        if sheet.is_diagram() {
            let _ = writeln!(out, "<figure>{}</figure>", svg(&render(sheet, None)));
        }
        html_children(sheet, id, &mut out);
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn html_children(sheet: &Sheet, id: TopicId, out: &mut String) {
    let children = below(sheet, id);
    if children.is_empty() {
        return;
    }
    out.push_str("<ul>\n");
    for child in children {
        let title = html_title(sheet, child);
        if below(sheet, child).is_empty() {
            let _ = write!(out, "<li>{title}");
            html_note(sheet, child, out);
        } else {
            let open = if sheet.content(child).collapsed {
                ""
            } else {
                " open"
            };
            let _ = write!(out, "<li><details{open}><summary>{title}</summary>");
            html_note(sheet, child, out);
            html_children(sheet, child, out);
            out.push_str("</details>");
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ul>\n");
}

fn html_title(sheet: &Sheet, id: TopicId) -> String {
    let content = sheet.content(id);
    let mut title = String::new();
    if let Some(picture) = &content.image {
        let _ = write!(
            title,
            "<img src=\"{}\" width=\"{:.0}\" height=\"{:.0}\" alt=\"\">",
            picture.data_uri(),
            picture.width,
            picture.height
        );
    }
    match content.markers.task {
        Some(true) => title.push_str("☑ "),
        Some(false) => title.push_str("☐ "),
        None => {}
    }
    for sticker in &content.markers.stickers {
        let _ = write!(title, "{} ", xml_escape(sticker));
    }
    let text = html_text(&content.title);
    let text = match &content.link {
        Some(Target::Address(link)) => match web_link(link) {
            Some(link) => {
                let link = xml_escape(link);
                format!("<a href=\"{link}\" rel=\"noopener\">{text}</a>")
            }
            None => text,
        },
        Some(Target::Topic { topic }) => format!("<a href=\"#t{}\">{text}</a>", topic.0),
        Some(Target::File(file)) => format!(
            "<a download=\"{}\" href=\"data:application/octet-stream;base64,{}\">{text}</a>",
            xml_escape(&file.name),
            file.data.base64()
        ),
        // The page has only one sheet.
        Some(Target::Sheet { .. }) | None => text,
    };
    if content.markers.task == Some(true) || content.style.strike {
        let _ = write!(title, "<span class=\"done\">{text}</span>");
    } else {
        title.push_str(&text);
    }
    let dates = date::range_text(content.start, content.due);
    for label in dates.iter().chain(&content.labels) {
        let _ = write!(title, " <span class=\"label\">{}</span>", xml_escape(label));
    }
    for callout in &content.callouts {
        let text = html_text(&callout.title);
        let _ = write!(title, " <span class=\"callout\">{text}</span>");
    }
    format!("<span id=\"t{}\">{title}</span>", id.0)
}

/// Formulas are drawn, so the page needs no scripts or fonts for them.
fn html_text(title: &str) -> String {
    let escape = |text: &str| xml_escape(text).replace("&#10;", "<br>");
    let piece = |piece| match piece {
        Piece::Text(text) => escape(&math::plain(text)),
        Piece::Math(math) => match Formula::new(math) {
            Ok(shape) => formula(&shape, math.latex, (1., "em"), "currentColor"),
            Err(_) => escape(math.source),
        },
    };
    math::pieces(title).into_iter().map(piece).collect()
}

fn html_note(sheet: &Sheet, id: TopicId, out: &mut String) {
    let note = &sheet.content(id).note;
    if !note.is_empty() {
        let note = note::to_html(note, html_text);
        let _ = write!(out, "<blockquote>{note}</blockquote>");
    }
}
