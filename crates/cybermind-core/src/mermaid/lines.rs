//! What the dialects with one statement per line have in common.

use std::collections::HashSet;
use std::fmt::Write;

use anyhow::Result;

use super::Colors;
use super::read::{Reader, direction};
use super::scan::Statement;
use super::write::direction_code;
use crate::diagram::Direction;
use crate::model::{Relationship, Shape, Sheet, TopicId};

/// Lines without comments and empty ones.
pub fn lines(text: &str) -> Vec<Statement<'_>> {
    let lines = text.split('\n').enumerate();
    let lines = lines.map(|(index, line)| Statement {
        number: index + 1,
        text: line.trim(),
    });
    lines
        .filter(|line| !line.text.is_empty() && !line.text.starts_with("%%"))
        .collect()
}

/// The first word, which ends at a space or one of `stops`, and what follows.
pub fn word<'a>(text: &'a str, stops: &[&str]) -> (&'a str, &'a str) {
    let ends = |at: usize, c: char| {
        c.is_whitespace() || stops.iter().any(|stop| text[at..].starts_with(stop))
    };
    let end = text.char_indices().find(|(at, c)| ends(*at, *c));
    let (word, rest) = text.split_at(end.map_or(text.len(), |(at, _)| at));
    (word, rest.trim_start())
}

/// What is between a sign and the next one, and what follows.
pub fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    let (inner, rest) = text.strip_prefix(open)?.split_once(close)?;
    Some((inner, rest.trim_start()))
}

impl Reader {
    /// Statements that all of these dialects have. Returns whether it was one.
    pub fn common(&mut self, line: &Statement) -> Result<bool> {
        let (word, rest) = word(line.text, &["-->"]);
        if rest.starts_with("-->") {
            return Ok(false);
        }
        match word {
            "direction" if self.open.is_empty() => match direction(rest) {
                Some(direction) => self.chart.direction = direction,
                None => self.skip(line),
            },
            "classDef" => self.define_class(rest),
            "style" => self.style(rest),
            "direction" | "click" | "callback" | "link" | "accTitle" | "accDescr" | "title"
            | "accTitle:" | "accDescr:" => self.skip(line),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Gives a step the class after `:::`, and returns what follows.
    pub fn class_of<'a>(&mut self, step: usize, text: &'a str) -> &'a str {
        let Some(rest) = text.strip_prefix(":::") else {
            return text;
        };
        let (class, rest) = word(rest, &["{", ":", ";", "-->"]);
        self.members.push((step, class.to_owned()));
        rest
    }
}

/// The part of a diagram that is written, and the text so far.
pub struct Writer<'a> {
    pub sheet: &'a Sheet,
    only: Option<HashSet<TopicId>>,
    pub out: String,
}

impl<'a> Writer<'a> {
    pub fn new(name: &str, sheet: &'a Sheet, only: Option<HashSet<TopicId>>) -> Writer<'a> {
        let direction = sheet.diagram.unwrap_or_default().direction;
        let mut writer = Writer::plain(name, sheet, only);
        // An empty class diagram is no valid text.
        if direction != Direction::Down || sheet.shapes().is_empty() {
            let code = direction_code(direction).replace("TD", "TB");
            writer.line(1, &format!("direction {code}"));
        }
        writer
    }

    /// Without the direction, which not every dialect has.
    pub fn plain(name: &str, sheet: &'a Sheet, only: Option<HashSet<TopicId>>) -> Writer<'a> {
        Writer {
            sheet,
            only,
            out: format!("{name}\n"),
        }
    }

    pub fn line(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "  ".repeat(depth));
    }

    pub fn has(&self, id: TopicId) -> bool {
        id != self.sheet.root && self.only.as_ref().is_none_or(|only| only.contains(&id))
    }

    /// What is written in a group. Members of groups that are left out move up.
    pub fn members(&self, group: TopicId) -> Vec<TopicId> {
        let children = self.sheet.topic(group).children.iter();
        let members = children.flat_map(|id| match self.has(*id) {
            true => vec![*id],
            false => self.members(*id),
        });
        members.collect()
    }

    /// The groups around a shape that are written, and the hidden root.
    pub fn around(&self, id: TopicId) -> Vec<TopicId> {
        let mut around = self.sheet.ancestors(id);
        around.retain(|id| *id == self.sheet.root || self.has(*id));
        around
    }

    pub fn is_note(&self, id: TopicId) -> bool {
        self.sheet.shape_of(id) == Shape::Note
    }

    /// Connectors to write, without those that join notes.
    pub fn connectors(&self) -> Vec<&'a Relationship> {
        let lines = self.sheet.relationships.iter();
        lines
            .filter(|line| self.has(line.from) && self.has(line.to))
            .filter(|line| !self.is_note(line.from) && !self.is_note(line.to))
            .collect()
    }

    /// What a note is about.
    pub fn subject(&self, note: TopicId) -> Option<TopicId> {
        let mut lines = self.sheet.relationships.iter();
        lines.find_map(|line| {
            let other = match note {
                note if note == line.from => line.to,
                note if note == line.to => line.from,
                _ => return None,
            };
            let is_subject = self.has(other)
                && !self.is_note(other)
                && !self.sheet.shape_of(other).is_sign()
                && !self.sheet.is_group(other);
            is_subject.then_some(other)
        })
    }

    pub fn shown(&self) -> Vec<TopicId> {
        let mut shapes = self.sheet.shapes();
        shapes.retain(|id| self.has(*id));
        shapes
    }

    /// Ends the text with colours.
    pub fn finish(mut self) -> String {
        for id in self.shown() {
            let css = Colors::of(self.sheet.content(id)).css();
            if !css.is_empty() && !self.is_note(id) && !self.sheet.shape_of(id).is_sign() {
                self.line(1, &format!("style n{} {css}", id.0));
            }
        }
        self.out
    }
}
