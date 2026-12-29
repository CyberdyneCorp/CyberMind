use std::fmt::Write;

use super::parse::{Kind, Span, escape, parse};
use crate::export::{web_link, xml_escape};

/// Turns a note into HTML. `formula` writes a formula, given with its dollar
/// signs.
pub fn to_html(note: &str, formula: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    // Tags of the lists that are open, from the outside in.
    let mut open: Vec<&str> = Vec::new();
    for block in parse(note) {
        let content: String = block.spans.iter().map(|s| span_html(s, &formula)).collect();
        let list = match block.kind {
            Kind::Bullet(depth) => Some((depth, "ul")),
            Kind::Number(depth, _) => Some((depth, "ol")),
            _ => None,
        };
        lists(list, &mut open, &mut out);
        let _ = match block.kind {
            Kind::Bullet(_) | Kind::Number(..) => write!(out, "<li>{content}"),
            Kind::Heading(level) => write!(out, "<h{level}>{content}</h{level}>"),
            Kind::Quote => write!(out, "<blockquote>{content}</blockquote>"),
            Kind::Code => write!(out, "<pre>{content}</pre>"),
            Kind::Paragraph if content.is_empty() => write!(out, "<p><br/></p>"),
            Kind::Paragraph => write!(out, "<p>{content}</p>"),
        };
    }
    lists(None, &mut open, &mut out);
    out
}

/// Opens and closes lists so that an item of `next` can follow.
fn lists(next: Option<(usize, &'static str)>, open: &mut Vec<&'static str>, out: &mut String) {
    let depth = next.map_or(0, |(depth, _)| (depth + 1).min(open.len() + 1));
    while open.len() > depth {
        let _ = write!(out, "</li></{}>", open.pop().unwrap_or("ul"));
    }
    let Some((_, tag)) = next else { return };
    if open.len() < depth {
        open.push(tag);
        let _ = write!(out, "<{tag}>");
    } else if open.last() == Some(&tag) {
        out.push_str("</li>");
    } else {
        let _ = write!(out, "</li></{}><{tag}>", open.pop().unwrap_or("ul"));
        open.push(tag);
    }
}

fn span_html(span: &Span, formula: &impl Fn(&str) -> String) -> String {
    let mut html = if span.math {
        formula(&span.content)
    } else {
        xml_escape(&span.content)
    };
    let style = span.style;
    for (on, tag) in [
        (style.code, "code"),
        (style.strike, "s"),
        (style.italic, "em"),
        (style.bold, "strong"),
    ] {
        if on {
            html = format!("<{tag}>{html}</{tag}>");
        }
    }
    match span.link.as_deref().and_then(web_link) {
        Some(link) => {
            let link = xml_escape(link);
            format!("<a href=\"{link}\" rel=\"noopener\">{html}</a>")
        }
        None => html,
    }
}

/// Markdown for the HTML of a note. Unknown tags are skipped, their text stays.
pub fn from_html(html: &str) -> String {
    let mut writer = Writer::default();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        writer.text(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        writer.tag(&rest[start + 1..start + end]);
        rest = &rest[start + end + 1..];
    }
    writer.text(rest);
    writer.end_line();
    writer.finish()
}

#[derive(Default)]
struct Writer {
    lines: Vec<String>,
    line: String,
    /// What the line starts with, such as `- `.
    prefix: String,
    /// Open lists; numbered ones with the number of their last item.
    lists: Vec<Option<u32>>,
    /// Targets of open links.
    links: Vec<String>,
    /// Marks that were opened, with the length of the line at that time.
    marks: Vec<(&'static str, usize)>,
    hidden: usize,
}

impl Writer {
    fn text(&mut self, html: &str) {
        if self.hidden > 0 {
            return;
        }
        let text = unescape(html).replace(['\n', '\r', '\t'], " ");
        if self.line.is_empty() && text.trim().is_empty() {
            return;
        }
        let start = self.line.is_empty();
        let text = if start { text.trim_start() } else { &text };
        // Only a line that begins here can look like a list or a heading.
        if start && self.prefix.is_empty() {
            self.line.push_str(&escape(text));
        } else {
            let escaped = escape(&format!("x{text}"));
            self.line.push_str(&escaped[1..]);
        }
    }

    fn tag(&mut self, tag: &str) {
        let closing = tag.starts_with('/');
        let body = tag.trim_start_matches('/').trim_end_matches('/');
        let name = body.split_whitespace().next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "style" | "script" | "head" => {
                self.hidden = if closing {
                    self.hidden.saturating_sub(1)
                } else {
                    self.hidden + 1
                };
            }
            "strong" | "b" => self.mark("**", closing),
            "em" | "i" => self.mark("*", closing),
            "s" | "strike" | "del" => self.mark("~~", closing),
            "a" => self.link(body, closing),
            // Alone in a paragraph it is an empty line.
            "br" if self.line.is_empty() && self.prefix.is_empty() => {
                self.lines.push(String::new());
            }
            "br" => self.end_line(),
            "ul" | "ol" => {
                self.end_line();
                if closing {
                    self.lists.pop();
                } else {
                    self.lists.push((name == "ol").then_some(0));
                }
            }
            "li" => {
                self.end_line();
                if !closing {
                    self.item();
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.end_line();
                if !closing {
                    let level = usize::from(name.as_bytes()[1] - b'0');
                    self.prefix = "#".repeat(level) + " ";
                }
            }
            "blockquote" => {
                self.end_line();
                if !closing {
                    self.prefix = "> ".to_owned();
                }
            }
            "p" | "div" | "pre" | "tr" => self.end_line(),
            _ => {}
        }
    }

    fn item(&mut self) {
        let indent = "  ".repeat(self.lists.len().saturating_sub(1));
        let bullet = match self.lists.last_mut() {
            Some(Some(number)) => {
                *number += 1;
                format!("{number}. ")
            }
            _ => "- ".to_owned(),
        };
        self.prefix = indent + &bullet;
    }

    fn mark(&mut self, mark: &'static str, closing: bool) {
        if !closing {
            self.marks.push((mark, self.line.len()));
            self.line.push_str(mark);
            return;
        }
        let Some(open) = self.marks.iter().rposition(|(other, _)| *other == mark) else {
            return;
        };
        let (_, start) = self.marks.remove(open);
        self.close(mark, start);
    }

    /// Ends a mark. Markdown allows no space just inside of one.
    fn close(&mut self, mark: &str, start: usize) {
        let inside = self.line[(start + mark.len()).min(self.line.len())..].to_owned();
        self.line.truncate(start);
        let words = inside.trim();
        if words.is_empty() {
            self.line.push_str(&inside);
            return;
        }
        let (before, after) = inside.split_once(words).unwrap_or_default();
        self.line
            .push_str(&format!("{before}{mark}{words}{mark}{after}"));
    }

    fn link(&mut self, tag: &str, closing: bool) {
        if closing {
            if let Some(target) = self.links.pop().filter(|t| !t.is_empty()) {
                self.line.push_str(&format!("]({target})"));
            }
            return;
        }
        let target = attribute(tag, "href").unwrap_or_default();
        let target = target.replace(' ', "%20").replace(')', "%29");
        if !target.is_empty() {
            self.line.push('[');
        }
        self.links.push(target);
    }

    /// Formatting that goes on is ended and begun again on the next line.
    fn end_line(&mut self) {
        let marks = std::mem::take(&mut self.marks);
        for (mark, start) in marks.iter().rev() {
            self.close(mark, *start);
        }
        let line = std::mem::take(&mut self.line);
        if !line.trim().is_empty() {
            let prefix = std::mem::take(&mut self.prefix);
            self.lines.push(prefix + line.trim());
        }
        for (mark, _) in marks {
            self.mark(mark, false);
        }
    }

    fn finish(self) -> String {
        self.lines.join("\n").trim_end().to_owned()
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.to_ascii_lowercase().find(&format!("{name}="))? + name.len() + 1;
    let value = tag.get(start..)?;
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
    let value = match quote {
        Some(quote) => value[1..].split(quote).next()?,
        None => value.split_whitespace().next()?,
    };
    Some(unescape(value))
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(';').filter(|end| *end < 10);
        let c = end.and_then(|end| entity(&rest[1..end]));
        match (c, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}
