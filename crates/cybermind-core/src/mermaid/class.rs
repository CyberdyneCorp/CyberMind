//! `classDiagram`.

use anyhow::{Result, ensure};

use super::Line;
use super::lines::{Writer, between, word};
use super::read::Reader;
use super::scan::Statement;
use super::text::{decode, encode, encode_strictly, push_code};
use crate::diagram::{Connector, Kind, LineKind, Mark, Row};
use crate::model::{Shape, TopicId};

/// Signs at the left and right end of a line.
const ENDS: [(&str, &str, Mark); 5] = [
    ("<|", "|>", Mark::Triangle),
    ("*", "*", Mark::Diamond),
    ("o", "o", Mark::HollowDiamond),
    ("<", ">", Mark::Arrow),
    ("()", "()", Mark::Circle),
];

impl Reader {
    pub fn class_line(&mut self, line: &Statement) -> Result<()> {
        if let Some((class, _)) = self.record {
            match line.text.strip_suffix('}') {
                Some(last) => {
                    self.member(class, last);
                    self.record = None;
                }
                None => self.member(class, line.text),
            }
            return self.too_large();
        }
        if self.common(line)? {
            return Ok(());
        }
        if line.text == "}" {
            ensure!(self.open.pop().is_some(), "\"}}\" without a namespace");
            return Ok(());
        }
        let (first, rest) = word(line.text, &[]);
        match first {
            "class" => self.class(rest, line)?,
            "namespace" => {
                let (name, rest) = word(rest, &["{", "["]);
                let title = between(rest, "[\"", "\"]").map(|(title, _)| decode(title));
                self.open_group(name, title, line.number)?;
            }
            "note" => self.class_note(rest),
            "cssClass" => match between(rest, "\"", "\"") {
                Some((names, class)) => self.assign_class(&format!("{names} {class}")),
                None => self.skip(line),
            },
            _ => {
                if let Some((stereotype, rest)) = between(line.text, "<<", ">>") {
                    let class = self.named_class(rest).0;
                    self.stereotype(class, stereotype);
                } else {
                    self.relation(line);
                }
            }
        }
        self.too_large()
    }

    /// A name with an optional generic type, and what follows.
    fn named_class<'a>(&mut self, text: &'a str) -> (Option<usize>, &'a str) {
        let (name, rest) = between(text, "`", "`").unwrap_or_else(|| plain_name(text));
        if name.is_empty() {
            return (None, text);
        }
        let index = self.step(name);
        self.enter(index);
        if let Some(inner) = rest.strip_prefix('~') {
            // `Map~K, List~V~~` ends at the last sign before a space.
            let space = inner.find("~ ").or(inner.find("~{")).or(inner.find("~["));
            let end = space.unwrap_or(inner.trim_end().len().saturating_sub(1));
            if inner[end..].starts_with('~') {
                let title = &mut self.chart.steps[index].title;
                title.get_or_insert(format!("{name}<{}>", generics(&inner[..end])));
                return (Some(index), inner[end + 1..].trim_start());
            }
        }
        (Some(index), rest)
    }

    /// After `class`: `Name["Title"]:::style <<interface>> {`.
    fn class(&mut self, text: &str, line: &Statement) -> Result<()> {
        let (index, mut rest) = self.named_class(text);
        let Some(index) = index else {
            self.skip(line);
            return Ok(());
        };
        if let Some((title, after)) = between(rest, "[\"", "\"]") {
            self.chart.steps[index].title = Some(decode(title));
            rest = after;
        }
        rest = self.class_of(index, rest);
        if let Some((stereotype, after)) = between(rest, "<<", ">>") {
            self.stereotype(Some(index), stereotype);
            rest = after;
        }
        match rest.strip_prefix('{') {
            Some(inner) => match inner.trim_end().strip_suffix('}') {
                Some(member) => self.member(index, member),
                None => {
                    self.record = Some((index, line.number));
                    self.member(index, inner);
                }
            },
            None if !rest.is_empty() => self.skip(line),
            None => {}
        }
        Ok(())
    }

    fn stereotype(&mut self, class: Option<usize>, text: &str) {
        if let Some(class) = class {
            self.chart.steps[class].stereotype = decode(text);
        }
    }

    /// A line in the braces of a class.
    fn member(&mut self, class: usize, text: &str) {
        let text = text.trim();
        if let Some((stereotype, _)) = between(text, "<<", ">>") {
            return self.stereotype(Some(class), stereotype);
        }
        let mut row = Row::parse(Kind::Class, text);
        row.name = decode(&generics(&row.name)).replace('\n', " ");
        if !row.name.is_empty() {
            self.chart.steps[class].rows.push(row);
        }
    }

    /// `A "1" *-- "many" B : text`, or `A : member`.
    fn relation(&mut self, line: &Statement) {
        let read = |reader: &mut Reader| -> Option<()> {
            let (from, rest) = reader.named_class(line.text);
            let from = from?;
            if let Some(member) = rest.strip_prefix(':') {
                reader.member(from, member);
                return Some(());
            }
            if rest.is_empty() {
                return Some(());
            }
            let (start, rest) = between(rest, "\"", "\"").unwrap_or(("", rest));
            let (style, rest) = connector(rest)?;
            let (end, rest) = between(rest, "\"", "\"").unwrap_or(("", rest));
            let (to, rest) = reader.named_class(rest);
            let title = rest.strip_prefix(':').unwrap_or_default();
            reader.chart.lines.push(Line {
                from,
                to: to?,
                title: decode(title),
                style,
                start: decode(start),
                end: decode(end),
            });
            Some(())
        };
        if read(self).is_none() {
            self.skip(line);
        }
    }

    /// After `note`: `for Name "text"` or `"text"`.
    fn class_note(&mut self, text: &str) {
        let index = self.step(&format!("note {}", self.chart.steps.len()));
        let subject = text.strip_prefix("for ").map(str::trim_start);
        let (subject, text) = match subject {
            Some(rest) => self.named_class(rest),
            None => (None, text),
        };
        self.enter(index);
        let group = subject.map(|subject| self.chart.steps[subject].group);
        let step = &mut self.chart.steps[index];
        step.shape = Some(Shape::Note);
        step.title = Some(decode(text));
        step.group = group.unwrap_or(step.group);
        if let Some(subject) = subject {
            self.chart.lines.push(Line {
                from: index,
                to: subject,
                style: Connector::REMARK,
                ..Line::default()
            });
        }
    }
}

/// Letters, digits, `_` and single `-` or `.`.
fn plain_name(text: &str) -> (&str, &str) {
    let mut end = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|(_, c)| *c);
        let inside = at > 0 && next.is_some_and(char::is_alphanumeric);
        if !(c.is_alphanumeric() || c == '_' || (matches!(c, '-' | '.') && inside)) {
            break;
        }
        end = at + c.len_utf8();
    }
    let (name, rest) = text.split_at(end);
    (name, rest.trim_start())
}

/// `<|--`, `..>` and so on, and what follows.
fn connector(text: &str) -> Option<(Connector, &str)> {
    let left = ENDS
        .iter()
        .find_map(|(sign, _, mark)| Some((*mark, text.strip_prefix(sign)?)));
    let (start, rest) = left.unwrap_or((Mark::None, text));
    let (line, rest) = match rest.strip_prefix("--") {
        Some(rest) => (LineKind::Solid, rest),
        None => (LineKind::Dashed, rest.strip_prefix("..")?),
    };
    let right = ENDS.iter().find_map(|(_, sign, mark)| {
        let after = rest.strip_prefix(sign)?;
        // `--order` leads to a class.
        let is_name = *sign == "o" && after.starts_with(|c: char| c.is_alphanumeric());
        (!is_name).then_some((*mark, after))
    });
    let (end, rest) = right.unwrap_or((Mark::None, rest));
    let style = Connector {
        line,
        start,
        end,
        ..Connector::default()
    };
    Some((style, rest.trim_start()))
}

/// Turns `List~int~` into `List<int>`.
fn generics(text: &str) -> String {
    let mut out = String::new();
    let mut open = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '~' {
            out.push(c);
            continue;
        }
        let after_name = out.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let begins = chars.peek().is_some_and(|c| c.is_alphanumeric());
        if after_name && begins {
            open.push(out.len());
            out.push('<');
        } else if open.pop().is_some() {
            out.push('>');
        } else {
            out.push('~');
        }
    }
    // Signs that nothing closes stay as they were.
    for at in open {
        out.replace_range(at..=at, "~");
    }
    out
}

/// A member with generic types in Mermaid's notation and codes for the rest.
fn member(row: &Row) -> String {
    let text = &row.name;
    let mut open = 0;
    let mut name = String::new();
    for (at, c) in text.char_indices() {
        let after = text[at + c.len_utf8()..].chars().next();
        let before = text[..at].chars().next_back();
        let is_name = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        match c {
            '<' if is_name(before) && is_name(after) && closes(&text[at..]) => {
                open += 1;
                name.push('~');
            }
            '>' if open > 0 => {
                open -= 1;
                name.push('~');
            }
            '<' | '>' | '{' | '}' | '#' | '&' | '"' | '~' => push_code(&mut name, c),
            c if c.is_control() => name.push(' '),
            c => name.push(c),
        }
    }
    let row = Row {
        name,
        ..row.clone()
    };
    row.text(Kind::Class)
}

/// Whether the bracket that text begins with has an end.
fn closes(text: &str) -> bool {
    let mut depth = 0;
    text.chars().any(|c| {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ => {}
        }
        depth == 0
    })
}

pub fn write(mut writer: Writer) -> String {
    group(&mut writer, None, 1);
    let sheet = writer.sheet;
    for line in writer.connectors() {
        if sheet.is_group(line.from) || sheet.is_group(line.to) {
            continue;
        }
        let sign = |mark: Mark| ENDS.iter().find(|(.., known)| *known == mark);
        let start = sign(line.style.start).map_or("", |(left, ..)| left);
        let end = sign(line.style.end).map_or("", |(_, right, _)| right);
        let body = match line.style.line {
            LineKind::Dashed => "..",
            _ => "--",
        };
        let text = |text: &str| match text.trim() {
            "" => String::new(),
            text => format!("\"{}\" ", encode(text)),
        };
        let title = match line.title.trim() {
            "" => String::new(),
            title => format!(" : {}", encode_strictly(title)),
        };
        let (from, to) = (line.from.0, line.to.0);
        let (first, second) = (text(&line.start), text(&line.end));
        let line = format!("n{from} {first}{start}{body}{end} {second}n{to}{title}");
        writer.line(1, &line);
    }
    let notes = writer.shown().into_iter().filter(|id| writer.is_note(*id));
    for note in notes.collect::<Vec<_>>() {
        let title = encode(sheet.content(note).caption().trim());
        let about = match writer.subject(note) {
            Some(class) => format!("for n{} ", class.0),
            None => String::new(),
        };
        writer.line(1, &format!("note {about}\"{title}\""));
    }
    writer.finish()
}

fn group(writer: &mut Writer, group_id: Option<TopicId>, depth: usize) {
    let sheet = writer.sheet;
    for id in writer.members(group_id.unwrap_or(sheet.root)) {
        let content = sheet.content(id);
        let title = encode(content.caption().trim());
        if writer.is_note(id) {
            continue;
        }
        if sheet.is_group(id) {
            // Mermaid accepts no empty namespaces, and no notes in them.
            let classes = writer.members(id).into_iter();
            if classes.filter(|id| !writer.is_note(*id)).count() > 0 {
                writer.line(depth, &format!("namespace n{}[\"{title}\"] {{", id.0));
                group(writer, Some(id), depth + 1);
                writer.line(depth, "}");
            }
            continue;
        }
        let head = format!("class n{}[\"{title}\"]", id.0);
        let stereotype = content.stereotype.trim();
        if content.rows.is_empty() && stereotype.is_empty() {
            writer.line(depth, &head);
            continue;
        }
        writer.line(depth, &format!("{head} {{"));
        if !stereotype.is_empty() {
            let stereotype = encode_strictly(stereotype).replace("<br/>", " ");
            writer.line(depth + 1, &format!("<<{stereotype}>>"));
        }
        for row in &content.rows {
            writer.line(depth + 1, &member(row));
        }
        writer.line(depth, "}");
    }
}
