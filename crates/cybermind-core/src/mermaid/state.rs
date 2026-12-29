//! `stateDiagram-v2`.

use anyhow::{Result, ensure};

use super::Line;
use super::lines::{Writer, between, word};
use super::read::Reader;
use super::scan::Statement;
use super::text::{decode, encode_strictly};
use crate::diagram::{Connector, Kind};
use crate::model::{Relationship, Shape, TopicId};

const STOPS: [&str; 8] = ["-->", ":", ";", "{", "}", "\"", "<<", "[["];

impl Reader {
    pub fn state_line(&mut self, line: &Statement) -> Result<()> {
        if let Some(note) = self.note {
            if line.text == "end note" {
                self.note = None;
            } else {
                self.describe(note, line.text);
            }
            return Ok(());
        }
        if self.common(line)? {
            return Ok(());
        }
        // Mostly there is one, but `A --> B; B --> C` is allowed too.
        let mut text = line.text;
        while !text.is_empty() {
            text = self.state_statement(text, line)?;
        }
        self.too_large()
    }

    /// Reads a statement and returns what follows it.
    fn state_statement<'a>(&mut self, text: &'a str, line: &Statement) -> Result<&'a str> {
        let (first, rest) = word(text, &STOPS);
        let is_name = rest.starts_with("-->") || rest.starts_with(':');
        match first {
            "" if text.starts_with(';') => return Ok(text[1..].trim_start()),
            "" if text.starts_with("}") => {
                ensure!(self.open.pop().is_some(), "\"}}\" without a state before");
                return Ok(text[1..].trim_start());
            }
            "" => self.skip(line),
            "class" if !is_name => self.assign_class(rest),
            "note" if !is_name => return self.state_note(rest, line),
            "state" if !is_name => return self.state(rest, line),
            // Concurrent regions.
            "--" | "hide" | "scale" => self.skip(line),
            _ => return self.transition(text, line),
        }
        Ok("")
    }

    /// `A --> B : text`, `A : description` or just `A`.
    fn transition<'a>(&mut self, text: &'a str, line: &Statement) -> Result<&'a str> {
        let (name, rest) = word(text, &STOPS);
        if !rest.starts_with("-->") {
            let index = self.mention_state(name);
            let rest = self.class_of(index, rest);
            if let Some(rest) = rest.strip_prefix("-->") {
                return self.arrive(index, rest, line);
            }
            if let Some(description) = rest.strip_prefix(':') {
                let (description, rest) = statement_end(description);
                self.describe(index, description);
                return Ok(rest);
            }
            if !rest.is_empty() && !rest.starts_with([';', '}']) {
                self.skip(line);
                return Ok("");
            }
            return Ok(rest);
        }
        let from = match name {
            "[*]" => self.point(Shape::Start),
            _ => self.mention_state(name),
        };
        self.arrive(from, &rest[3..], line)
    }

    fn arrive<'a>(&mut self, from: usize, text: &'a str, line: &Statement) -> Result<&'a str> {
        let (name, rest) = word(text.trim_start(), &STOPS);
        ensure!(!name.is_empty(), "a state was expected after \"-->\"");
        let to = match name {
            "[*]" => self.point(Shape::End),
            _ => self.mention_state(name),
        };
        let rest = self.class_of(to, rest);
        let is_known = rest.is_empty() || rest.starts_with([':', ';', '}']);
        let (title, rest) = match rest.strip_prefix(':') {
            Some(title) => statement_end(title),
            None => ("", rest),
        };
        self.chart.lines.push(Line {
            from,
            to,
            title: decode(title),
            style: Kind::State.connector(),
            ..Line::default()
        });
        if !is_known {
            self.skip(line);
            return Ok("");
        }
        Ok(rest)
    }

    /// Where the states around this line begin or end.
    fn point(&mut self, shape: Shape) -> usize {
        let group = self.open.last().map(|(group, _)| *group);
        let index = self.step(&format!("[*] {shape:?} {group:?}"));
        self.enter(index);
        self.chart.steps[index].shape = Some(shape);
        index
    }

    /// A state belongs to where it is mentioned first.
    fn mention_state(&mut self, name: &str) -> usize {
        let count = self.chart.steps.len();
        let index = self.step(name);
        if index == count {
            self.enter(index);
        }
        index
    }

    /// Further descriptions are further lines.
    fn describe(&mut self, index: usize, text: &str) {
        let title = &mut self.chart.steps[index].title;
        let text = decode(text);
        *title = Some(match title.take() {
            Some(before) if !before.is_empty() => format!("{before}\n{text}"),
            _ => text,
        });
    }

    /// After `state`: `"Title" as name {`, `name {`, `name <<choice>>`.
    fn state<'a>(&mut self, text: &'a str, line: &Statement) -> Result<&'a str> {
        let (title, rest) = match between(text, "\"", "\"") {
            Some((title, rest)) => {
                let rest = rest.strip_prefix("as ");
                let rest = rest.map(str::trim_start);
                (Some(title), rest.unwrap_or_default())
            }
            None => (None, text),
        };
        let (name, rest) = word(rest, &STOPS);
        if name.is_empty() {
            self.skip(line);
            return Ok("");
        }
        let kind = between(rest, "<<", ">>").or_else(|| between(rest, "[[", "]]"));
        if let Some((kind, rest)) = kind {
            let index = self.mention_state(name);
            let step = &mut self.chart.steps[index];
            match kind.trim() {
                "choice" => step.shape = Some(Shape::Diamond),
                "fork" | "join" => step.shape = Some(Shape::Bar),
                _ => self.skip(line),
            }
            self.chart.steps[index].title.get_or_insert_default();
            return Ok(rest);
        }
        if rest.starts_with(':') && !rest.starts_with(":::") {
            return self.transition(&text[text.len() - rest.len() - name.len()..], line);
        }
        if let Some(rest) = rest.strip_prefix('{') {
            self.open_group(name, title.map(decode), line.number)?;
            return Ok(rest.trim_start());
        }
        let index = self.mention_state(name);
        let step = &mut self.chart.steps[index];
        step.title = title.map(decode).or(step.title.take());
        let rest = self.class_of(index, rest);
        Ok(match rest.strip_prefix('{') {
            Some(rest) => {
                self.open_group(name, None, line.number)?;
                rest.trim_start()
            }
            None => rest,
        })
    }

    /// After `note`: `right of name : text`, or lines until `end note`, or
    /// `"text" as name`.
    fn state_note<'a>(&mut self, text: &'a str, line: &Statement) -> Result<&'a str> {
        let index = self.step(&format!("note {}", line.number));
        let step = &mut self.chart.steps[index];
        step.shape = Some(Shape::Note);
        step.title = Some(String::new());
        self.enter(index);
        if let Some((title, _)) = between(text, "\"", "\"") {
            self.describe(index, title);
            return Ok("");
        }
        let side = ["right of ", "left of "];
        let Some(rest) = side.iter().find_map(|side| text.strip_prefix(side)) else {
            self.describe(index, text);
            return Ok("");
        };
        let (name, rest) = word(rest.trim_start(), &STOPS);
        let subject = self.mention_state(name);
        self.chart.lines.push(Line {
            from: index,
            to: subject,
            style: Connector::REMARK,
            ..Line::default()
        });
        match rest.strip_prefix(':') {
            Some(title) => self.describe(index, title),
            None => self.note = Some(index),
        }
        Ok("")
    }
}

/// Splits after a text that goes to the end of the statement.
fn statement_end(text: &str) -> (&str, &str) {
    let mut start = 0;
    while let Some(at) = text[start..].find(';').map(|at| start + at) {
        // It may be the end of a code such as `#59;`.
        let code = text[..at].rfind(['#', '&']);
        let is_code = code.is_some_and(|code| {
            let name = &text[code + 1..at];
            !name.is_empty() && name.len() < 9 && name.chars().all(char::is_alphanumeric)
        });
        if !is_code {
            return (&text[..at], text[at + 1..].trim_start());
        }
        start = at + 1;
    }
    (text, "")
}

/// Writes states, and the transitions of a composite state inside of it.
pub fn write(mut writer: Writer) -> String {
    group(&mut writer, None, 1);
    writer.finish()
}

fn group(writer: &mut Writer, group_id: Option<TopicId>, depth: usize) {
    let sheet = writer.sheet;
    let scope = group_id.unwrap_or(sheet.root);
    let members = writer.members(scope);
    for id in &members {
        let title = encode_strictly(sheet.content(*id).caption().trim());
        let name = format!("n{}", id.0);
        // A composite state without states is not valid.
        if !writer.members(*id).is_empty() {
            writer.line(depth, &format!("state \"{title}\" as {name} {{"));
            group(writer, Some(*id), depth + 1);
            writer.line(depth, "}");
            continue;
        }
        let kind = match sheet.shape_of(*id) {
            Shape::Start | Shape::End | Shape::Note => continue,
            Shape::Diamond => "choice",
            Shape::Bar if is_join(writer, *id) => "join",
            Shape::Bar => "fork",
            _ => {
                writer.line(depth, &format!("state \"{title}\" as {name}"));
                continue;
            }
        };
        writer.line(depth, &format!("state {name} <<{kind}>>"));
        // Mermaid keeps this text but does not show it.
        if !title.trim().is_empty() {
            writer.line(depth, &format!("{name} : {title}"));
        }
    }
    for line in writer.connectors() {
        if scope_of(writer, line) == scope {
            let name = |id: TopicId| match sheet.shape_of(id) {
                Shape::Start | Shape::End => "[*]".to_owned(),
                _ => format!("n{}", id.0),
            };
            let title = match line.title.trim() {
                "" => String::new(),
                title => format!(" : {}", encode_strictly(title)),
            };
            let (from, to) = (name(line.from), name(line.to));
            writer.line(depth, &format!("{from} --> {to}{title}"));
        }
    }
    let notes = writer.shown().into_iter().filter(|id| writer.is_note(*id));
    for note in notes.collect::<Vec<_>>() {
        let subject = writer.subject(note);
        if writer.around(subject.unwrap_or(note)).first() != Some(&scope) {
            continue;
        }
        let title = encode_strictly(sheet.content(note).caption().trim());
        let text = match subject {
            Some(id) => format!("note right of n{} : {title}", id.0),
            None => format!("note \"{title}\" as n{}", note.0),
        };
        writer.line(depth, &text);
    }
}

fn is_join(writer: &Writer, bar: TopicId) -> bool {
    let lines = writer.connectors();
    let arriving = lines.iter().filter(|line| line.to == bar).count();
    let leaving = lines.iter().filter(|line| line.from == bar).count();
    arriving > leaving
}

/// The innermost state around a transition. Points belong to where they are.
fn scope_of(writer: &Writer, line: &Relationship) -> TopicId {
    let is_point = |id: TopicId| {
        let shape = writer.sheet.shape_of(id);
        matches!(shape, Shape::Start | Shape::End)
    };
    let from = writer.around(line.from);
    let to = writer.around(line.to);
    let own = if is_point(line.from) {
        from.first()
    } else if is_point(line.to) {
        to.first()
    } else {
        from.iter().find(|group| to.contains(group))
    };
    own.copied().unwrap_or(writer.sheet.root)
}
