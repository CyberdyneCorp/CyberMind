use super::OutlineBuilder;
use super::text::indentation;
use crate::date::Date;
use crate::export::CALLOUT;
use crate::math::{self, Piece};
use crate::model::{Callout, Content, TopicTree};

/// Lists nest below headings, so their levels start after the deepest heading.
const LIST_LEVEL: usize = 10;

/// Headings and nested lists become topics; quotes and paragraphs become notes.
pub fn markdown(text: &str, title: &str) -> TopicTree {
    let mut outline = OutlineBuilder::new();
    let mut in_code = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if trimmed.is_empty() || (!in_code && is_rule(trimmed)) {
            continue;
        }
        if !in_code {
            if let Some((level, heading)) = heading(trimmed) {
                outline.push(level, topic(heading));
                continue;
            }
            if let Some(item) = list_item(trimmed) {
                outline.push(LIST_LEVEL + indentation(line), topic(item));
                continue;
            }
        }
        // Lists in notes need their indentation.
        let quoted = trimmed.strip_prefix('>');
        let note = quoted.map_or(trimmed, |q| q.strip_prefix(' ').unwrap_or(q));
        match outline.last() {
            Some(topic) if note.starts_with(CALLOUT) => {
                let title = note[CALLOUT.len()..].to_owned();
                let callout = Callout {
                    title,
                    original: None,
                };
                topic.content.callouts.push(callout);
            }
            Some(topic) => {
                if !topic.content.note.is_empty() {
                    topic.content.note.push('\n');
                }
                topic.content.note.push_str(note);
            }
            None => outline.push(LIST_LEVEL, topic(note)),
        }
    }
    outline.finish(title)
}

fn is_rule(line: &str) -> bool {
    let line = line.replace(' ', "");
    line.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|c| line.replace(c, "").is_empty())
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    let rest = line[level..].strip_prefix(' ')?;
    (1..=6)
        .contains(&level)
        .then(|| (level, rest.trim().trim_end_matches('#').trim_end()))
}

fn list_item(line: &str) -> Option<&str> {
    if let Some(rest) = ["- ", "* ", "+ "].iter().find_map(|b| line.strip_prefix(b)) {
        return Some(rest);
    }
    numbered(line).map(|(_, rest)| rest)
}

/// `1. text` or `1) text`.
pub(crate) fn numbered(line: &str) -> Option<(u32, &str)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let number = line[..digits].parse().ok()?;
    let rest = &line[digits..];
    let rest = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((number, rest))
}

fn topic(text: &str) -> TopicTree {
    let mut content = Content::default();
    let mut text = text.trim();
    for (prefix, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
        if let Some(rest) = text.strip_prefix(prefix) {
            content.markers.task = Some(done);
            text = rest;
        }
    }
    let mut text = text.to_owned();
    while let Some(before) = trailing_fact(&text, &mut content) {
        text = before;
    }
    if let Some((label, target)) = whole_link(&text) {
        content.set_address(target);
        text = label;
    }
    if let Some(inner) = wrapped(&text, "**") {
        content.style.bold = Some(true);
        text = inner;
    } else if let Some(inner) = wrapped(&text, "~~") {
        content.style.strike = true;
        text = inner;
    }
    content.title = title(&text);
    TopicTree {
        content,
        ..Default::default()
    }
}

/// Plain text, but formulas keep their backslashes and stars.
fn title(text: &str) -> String {
    let pieces = math::pieces(text);
    let words = pieces.iter().filter_map(|piece| match piece {
        Piece::Text(text) => Some(*text),
        Piece::Math(_) => None,
    });
    let words: String = words.collect();
    // Titles have one style, so emphasis on some words becomes plain text.
    let paired = |mark: &&str| words.matches(mark).count().is_multiple_of(2);
    let marks: Vec<&str> = ["**", "~~"].into_iter().filter(paired).collect();
    let plain = |text: &str| {
        let without = |text: String, mark: &&str| text.replace(mark, "");
        unescape(&marks.iter().fold(text.to_owned(), without))
    };
    let piece = |piece| match piece {
        Piece::Text(text) => plain(text),
        Piece::Math(math) => math.source.to_owned(),
    };
    pieces.into_iter().map(piece).collect()
}

/// Takes a label, the priority or the dates off the end of a line. They can
/// come in any order.
fn trailing_fact(text: &str, content: &mut Content) -> Option<String> {
    if let Some((before, label)) = trailing_label(text) {
        content.labels.insert(0, label);
        return Some(before);
    }
    if let Some((before, priority)) = trailing_priority(text)
        && content.markers.priority.is_none()
    {
        content.markers.priority = Some(priority);
        return Some(before);
    }
    let (before, start, due) = trailing_dates(text).filter(|_| !content.has_dates())?;
    (content.start, content.due) = (start, due);
    Some(before)
}

/// `title `label`` at the end of a line.
fn trailing_label(text: &str) -> Option<(String, String)> {
    let inner = text.strip_suffix('`')?;
    let (before, label) = inner.rsplit_once(" `")?;
    (!label.is_empty() && !label.contains('`') && !before.is_empty())
        .then(|| (before.trim_end().to_owned(), label.to_owned()))
}

/// The `(P1)` our own exporter writes.
fn trailing_priority(text: &str) -> Option<(String, u8)> {
    let (before, digit) = text.strip_suffix(')')?.rsplit_once(" (P")?;
    let priority = digit.parse().ok().filter(|p| (1..=7).contains(p))?;
    Some((before.to_owned(), priority))
}

/// `(2026-01-05 to 2026-01-09)`, `(from 2026-01-05)` or `(due 2026-01-09)`.
fn trailing_dates(text: &str) -> Option<(String, Option<Date>, Option<Date>)> {
    let (before, dates) = text.strip_suffix(')')?.rsplit_once(" (")?;
    let (start, due) = if let Some(due) = dates.strip_prefix("due ") {
        (None, Some(due.parse().ok()?))
    } else if let Some(start) = dates.strip_prefix("from ") {
        (Some(start.parse().ok()?), None)
    } else {
        let (start, due) = dates.split_once(" to ")?;
        (Some(start.parse().ok()?), Some(due.parse().ok()?))
    };
    Some((before.trim_end().to_owned(), start, due))
}

fn whole_link(text: &str) -> Option<(String, String)> {
    let (label, target) = text
        .strip_prefix('[')?
        .strip_suffix(')')?
        .split_once("](")?;
    (!label.contains(']') || label.contains("\\]")).then(|| (label.to_owned(), target.to_owned()))
}

fn wrapped(text: &str, mark: &str) -> Option<String> {
    let inner = text.strip_prefix(mark)?.strip_suffix(mark)?;
    (!inner.is_empty() && !inner.contains(mark)).then(|| inner.to_owned())
}

fn unescape(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            // Also an escape in titles.
            ('\\', Some('$')) => plain.push(c),
            ('\\', Some(next)) if next.is_ascii_punctuation() => {
                plain.push(*next);
                chars.next();
            }
            _ => plain.push(c),
        }
    }
    plain
}
