//! `erDiagram`.

use anyhow::{Result, ensure};

use super::Line;
use super::lines::{Writer, between, word};
use super::read::Reader;
use super::scan::Statement;
use super::text::{decode, encode};
use crate::diagram::{Connector, Kind, LineKind, Mark, Row};

/// Cardinalities as they are written at the left and right end, and in words.
const ENDS: [(&str, &str, Mark); 4] = [
    ("||", "||", Mark::One),
    ("|o", "o|", Mark::ZeroOrOne),
    ("}|", "|{", Mark::OneOrMore),
    ("}o", "o{", Mark::ZeroOrMore),
];

const WORDS: [(&str, Mark); 14] = [
    ("one or zero", Mark::ZeroOrOne),
    ("zero or one", Mark::ZeroOrOne),
    ("one or more", Mark::OneOrMore),
    ("one or many", Mark::OneOrMore),
    ("many(1)", Mark::OneOrMore),
    ("1+", Mark::OneOrMore),
    ("zero or more", Mark::ZeroOrMore),
    ("zero or many", Mark::ZeroOrMore),
    ("many(0)", Mark::ZeroOrMore),
    ("0+", Mark::ZeroOrMore),
    ("only one", Mark::One),
    ("many", Mark::ZeroOrMore),
    ("one", Mark::One),
    ("1", Mark::One),
];

impl Reader {
    pub fn entity_line(&mut self, line: &Statement) -> Result<()> {
        if let Some((entity, _)) = self.record {
            let (rows, end) = match line.text.strip_suffix('}') {
                Some(rows) => (rows.trim(), true),
                None => (line.text, false),
            };
            self.attribute(entity, rows);
            if end {
                self.record = None;
            }
            return self.too_large();
        }
        if self.common(line)? {
            return Ok(());
        }
        if let Some(rest) = line.text.strip_prefix("class ") {
            self.assign_class(rest);
            return Ok(());
        }
        let (from, rest) = self.entity(line.text);
        let Some(from) = from else {
            self.skip(line);
            return Ok(());
        };
        if let Some(rest) = rest.strip_prefix('{') {
            match rest.trim_end().strip_suffix('}') {
                Some(row) => self.attribute(from, row.trim()),
                None => {
                    self.record = Some((from, line.number));
                    self.attribute(from, rest.trim());
                }
            }
            return Ok(());
        }
        if rest.is_empty() {
            return Ok(());
        }
        let Some((style, rest)) = relation(rest) else {
            self.skip(line);
            return Ok(());
        };
        let (to, rest) = self.entity(rest);
        ensure!(to.is_some(), "an entity was expected at the end");
        let title = rest.strip_prefix(':').unwrap_or_default();
        self.chart.lines.push(Line {
            from,
            to: to.unwrap_or(from),
            title: decode(title),
            style,
            ..Line::default()
        });
        self.too_large()
    }

    /// `NAME`, `"A name"` or `name[Title]`, and what follows.
    fn entity<'a>(&mut self, text: &'a str) -> (Option<usize>, &'a str) {
        let quoted = between(text, "\"", "\"");
        let (name, mut rest) =
            quoted.unwrap_or_else(|| word(text, &["{", "[", ":", "||", "|o", "}|", "}o"]));
        if name.is_empty() {
            return (None, text);
        }
        let index = self.step(name);
        if let Some(inner) = rest.strip_prefix('[') {
            let inner = inner.trim_start();
            let title = between(inner, "\"", "\"")
                .and_then(|(title, rest)| Some((title, rest.strip_prefix(']')?)))
                .or_else(|| inner.split_once(']'));
            if let Some((title, after)) = title {
                self.chart.steps[index].title = Some(decode(title));
                rest = after.trim_start();
            }
        }
        (Some(index), self.class_of(index, rest))
    }

    fn attribute(&mut self, entity: usize, text: &str) {
        let mut row = Row::parse(Kind::Entity, text);
        if !row.name.is_empty() {
            row.comment = decode(&row.comment).replace('\n', " ");
            self.chart.steps[entity].rows.push(row);
        }
    }
}

/// `||--o{` or `one to zero or more`, and what follows.
fn relation(text: &str) -> Option<(Connector, &str)> {
    let (start, rest) = ENDS
        .iter()
        .find_map(|(left, _, mark)| Some((*mark, text.strip_prefix(left)?)))
        .or_else(|| in_words(text))?;
    let lines = [
        ("--", LineKind::Solid),
        ("..", LineKind::Dashed),
        (".-", LineKind::Dashed),
        ("-.", LineKind::Dashed),
        ("to ", LineKind::Solid),
        ("optionally to ", LineKind::Dashed),
    ];
    let (line, rest) = lines
        .iter()
        .find_map(|(sign, line)| Some((*line, rest.strip_prefix(sign)?.trim_start())))?;
    let (end, rest) = ENDS
        .iter()
        .find_map(|(_, right, mark)| Some((*mark, rest.strip_prefix(right)?)))
        .or_else(|| in_words(rest))?;
    let style = Connector {
        line,
        start,
        end,
        ..Connector::default()
    };
    Some((style, rest.trim_start()))
}

fn in_words(text: &str) -> Option<(Mark, &str)> {
    let ends = |rest: &str| rest.starts_with(char::is_whitespace);
    WORDS.iter().find_map(|(words, mark)| {
        let rest = text.strip_prefix(words).filter(|rest| ends(rest))?;
        Some((*mark, rest.trim_start()))
    })
}

pub fn write(mut writer: Writer) -> String {
    let sheet = writer.sheet;
    for id in writer.shown() {
        let content = sheet.content(id);
        let title = encode(content.caption().trim());
        let head = format!("n{}[\"{title}\"]", id.0);
        if content.rows.is_empty() {
            writer.line(1, &head);
            continue;
        }
        writer.line(1, &format!("{head} {{"));
        for row in &content.rows {
            writer.line(2, &attribute(row));
        }
        writer.line(1, "}");
    }
    for line in writer.connectors() {
        if sheet.is_group(line.from) || sheet.is_group(line.to) {
            continue;
        }
        let sign = |mark: Mark| ENDS.iter().find(|(.., known)| *known == mark);
        let start = sign(line.style.start).map_or("||", |(left, ..)| left);
        let end = sign(line.style.end).map_or("||", |(_, right, _)| right);
        let body = match line.style.line {
            LineKind::Dashed => "..",
            _ => "--",
        };
        // The text may be empty but not missing.
        let title = match line.title.trim() {
            "" => String::new(),
            title => encode(title),
        };
        let (from, to) = (line.from.0, line.to.0);
        let line = format!("n{from} {start}{body}{end} n{to} : \"{title}\"");
        writer.line(1, &line);
    }
    writer.finish()
}

fn attribute(row: &Row) -> String {
    let row = Row {
        kind: plain_word(&row.kind, "string"),
        name: plain_word(&row.name, "_"),
        comment: match row.comment.trim() {
            "" => String::new(),
            comment => encode(comment),
        },
        ..row.clone()
    };
    row.text(Kind::Entity)
}

/// Types and names can have few signs in Mermaid.
fn plain_word(word: &str, empty: &str) -> String {
    let is_plain = |c: char| c.is_alphanumeric() || "_-.()[],*".contains(c);
    let mut plain: String = word
        .chars()
        .map(|c| if is_plain(c) { c } else { '_' })
        .collect();
    // Commas are only possible in brackets, as in `decimal(10,2)`.
    if !plain.contains('(') {
        plain = plain.replace(',', "_");
    }
    if word.ends_with('?') {
        plain.pop();
        plain.push('?');
    }
    if plain.is_empty() {
        return empty.to_owned();
    }
    if !plain.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '*') {
        plain.insert(0, '_');
    }
    plain
}
