//! `sequenceDiagram`.

use anyhow::{Result, bail, ensure};

use super::lines::{Writer, lines, word};
use super::read::Reader;
use super::scan::Statement;
use super::text::{decode_unquoted, encode_strictly};
use crate::diagram::sequence::MAX_DEPTH;
use crate::diagram::{Fragment, Message, Part, Side};
use crate::model::{Shape, TopicId};

/// Every arrow, those that begin like others first, with the kind of message
/// that is nearest to it. Only the ones of `Message` are read without a remark.
const ARROWS: [(&str, Message); 18] = [
    ("<<-->>", Message::Reply),
    ("<<->>", Message::Call),
    ("-->>", Message::Reply),
    ("->>", Message::Call),
    ("--|\\", Message::Reply),
    ("--|/", Message::Reply),
    ("--\\\\", Message::Reply),
    ("--//", Message::Reply),
    ("-->", Message::Reply),
    ("--x", Message::Lost),
    ("--)", Message::Asynchronous),
    ("-|\\", Message::Call),
    ("-|/", Message::Call),
    ("-\\\\", Message::Call),
    ("-//", Message::Call),
    ("->", Message::Call),
    ("-x", Message::Lost),
    ("-)", Message::Asynchronous),
];

fn arrow(kind: Message) -> &'static str {
    match kind {
        Message::Call => "->>",
        Message::Reply => "-->>",
        Message::Asynchronous => "-)",
        Message::Lost => "-x",
    }
}

/// The first arrow of a line, with what is before and after it.
fn split_at_arrow(text: &str) -> Option<(&str, &'static str, Message, &str)> {
    let found = text.char_indices().find_map(|(at, _)| {
        let mut arrows = ARROWS.iter();
        let (sign, kind) = arrows.find(|(sign, _)| text[at..].starts_with(sign))?;
        Some((at, *sign, *kind))
    });
    let (at, sign, kind) = found?;
    Some((&text[..at], sign, kind, &text[at + sign.len()..]))
}

/// Lines split at semicolons, without comments at their end.
pub fn statements(text: &str) -> Vec<Statement<'_>> {
    let mut found = Vec::new();
    for line in lines(text) {
        let mut start = 0;
        let mut end = line.text.len();
        let mut code = 0;
        let mut push = |from: usize, to: usize| {
            let text = line.text[from..to].trim();
            if !text.is_empty() {
                let number = line.number;
                found.push(Statement { number, text });
            }
        };
        for (at, c) in line.text.char_indices() {
            match c {
                '#' => match code_length(&line.text[at..]) {
                    Some(length) => code = at + length,
                    None => {
                        end = at;
                        break;
                    }
                },
                ';' if at >= code => {
                    push(start, at);
                    start = at + 1;
                }
                _ => {}
            }
        }
        push(start, end);
    }
    found
}

/// Length of a code such as `#59;` at the beginning of a text.
fn code_length(text: &str) -> Option<usize> {
    let (name, _) = text[1..].split_once(';')?;
    let is_name = |name: &str| !name.is_empty() && name.chars().all(char::is_alphanumeric);
    is_name(name).then_some(name.len() + 2)
}

/// Text after a colon or keyword.
fn title(text: &str) -> String {
    let text = text.trim();
    let wrapping = ["wrap:", "nowrap:"];
    let bare = wrapping.iter().find_map(|prefix| text.strip_prefix(prefix));
    decode_unquoted(bare.unwrap_or(text))
}

fn fragment(word: &str) -> Option<Fragment> {
    let mut all = Fragment::ALL.into_iter();
    all.find(|kind| kind.keyword() == word)
}

impl Reader {
    pub fn sequence_line(&mut self, line: &Statement) -> Result<()> {
        if self.describing {
            self.describing = !line.text.ends_with('}');
            return Ok(());
        }
        let (first, rest) = word(line.text, &[":"]);
        let first = first.to_lowercase();
        if let Some(kind) = fragment(&first) {
            let index = self.part(Part::Fragment { kind }, title(rest));
            return self.open_block(Some(index), line);
        }
        match first.as_str() {
            "participant" | "actor" => self.participant(&first, rest, line),
            "create" => {
                let (what, rest) = word(rest, &[]);
                self.participant(&what.to_lowercase(), rest, line);
                self.skip(line);
            }
            "autonumber" => self.numbering(rest, line),
            "activate" => self.activate(rest),
            "deactivate" => self.deactivate(rest, line),
            "note" => self.remark(rest, line)?,
            "par_over" => {
                self.skip(line);
                let kind = Fragment::Parallel;
                let index = self.part(Part::Fragment { kind }, title(rest));
                self.open_block(Some(index), line)?;
            }
            // What is in them belongs to what is around them.
            "critical" | "rect" | "box" => {
                self.skip(line);
                self.open_block(None, line)?;
            }
            "else" => self.branch(Fragment::Alternative, rest)?,
            "and" => self.branch(Fragment::Parallel, rest)?,
            "end" => ensure!(self.blocks.pop().is_some(), "\"end\" without a beginning"),
            "option" | "destroy" | "title" | "acctitle" | "accdescr" | "link" | "links"
            | "properties" | "details" => {
                self.describing = rest.starts_with('{') && !rest.ends_with('}');
                self.skip(line);
            }
            _ => self.message(line),
        }
        self.too_large()
    }

    /// Adds a step to the innermost fragment.
    fn part(&mut self, part: Part<usize>, title: String) -> usize {
        let group = self.blocks.iter().rev().find_map(|(group, _)| *group);
        self.unnamed(super::Step {
            title: Some(title),
            group,
            part: Some(part),
            ..super::Step::default()
        })
    }

    fn open_block(&mut self, group: Option<usize>, line: &Statement) -> Result<()> {
        ensure!(
            self.blocks.len() < MAX_DEPTH,
            "fragments are nested too deeply"
        );
        self.blocks.push((group, line.number));
        self.too_large()
    }

    fn branch(&mut self, expected: Fragment, rest: &str) -> Result<()> {
        let around = self.blocks.last().and_then(|(group, _)| *group);
        let part = around.and_then(|group| self.chart.steps[group].part);
        if part != Some(Part::Fragment { kind: expected }) {
            bail!("a branch outside of \"{}\"", expected.keyword());
        }
        self.part(Part::Branch, title(rest));
        Ok(())
    }

    /// `A`, `A as Title` or `A@{ … } as Title`.
    fn participant(&mut self, kind: &str, text: &str, line: &Statement) {
        let (text, settings) = match text.split_once("@{") {
            Some((name, rest)) => {
                self.skip(line);
                (name, rest.split_once('}').map_or("", |(_, rest)| rest))
            }
            None => (text, ""),
        };
        let whole = format!("{text}{settings} ");
        let (name, alias) = match whole.split_once(" as ") {
            Some((name, alias)) => (name.trim(), Some(title(alias))),
            None => (whole.trim(), None),
        };
        if name.is_empty() || name.contains(':') {
            return self.skip(line);
        }
        let index = self.step(name);
        let step = &mut self.chart.steps[index];
        step.title = alias.or(step.title.take());
        let is_actor = kind == "actor";
        step.shape = is_actor.then_some(Shape::Actor).or(step.shape);
    }

    fn numbering(&mut self, rest: &str, line: &Statement) {
        let is_off = rest.eq_ignore_ascii_case("off");
        // Messages have numbers everywhere or nowhere.
        if is_off && !self.chart.numbered {
            return;
        }
        self.chart.numbered = true;
        if !rest.is_empty() {
            self.skip(line);
        }
    }

    fn activate(&mut self, name: &str) {
        let who = self.step(name.trim());
        *self.active.entry(who).or_default() += 1;
        self.part(Part::Activate { who }, String::new());
    }

    fn deactivate(&mut self, name: &str, line: &Statement) {
        let who = self.step(name.trim());
        match self.active.get_mut(&who).filter(|count| **count > 0) {
            Some(count) => {
                *count -= 1;
                self.part(Part::Deactivate { who }, String::new());
            }
            None => self.skip(line),
        }
    }

    /// After `note`: `left of A: text`, `right of A: text`, `over A,B: text`.
    fn remark(&mut self, rest: &str, line: &Statement) -> Result<()> {
        let (place, text) = rest.split_once(':').unwrap_or((rest, ""));
        let (side, names) = word(place, &[]);
        let side = match side.to_lowercase().as_str() {
            "left" => Side::Left,
            "right" => Side::Right,
            "over" => Side::Over,
            _ => {
                self.skip(line);
                return Ok(());
            }
        };
        let names = match side {
            Side::Over => names,
            _ => word(names, &[]).1,
        };
        let names: Vec<&str> = names.split(',').map(str::trim).collect();
        let (from, to) = match names[..] {
            [one] => (one, one),
            [one, other] if side == Side::Over => (one, other),
            _ => bail!("a note is at one participant or over two"),
        };
        ensure!(!from.is_empty() && !to.is_empty(), "a note without a place");
        let (from, to) = (self.step(from), self.step(to));
        self.part(Part::Note { side, from, to }, title(text));
        Ok(())
    }

    /// `A->>B: text`, with `+` or `-` before the second name.
    fn message(&mut self, line: &Statement) {
        let Some((from, sign, kind, rest)) = split_at_arrow(line.text) else {
            return self.skip(line);
        };
        let (to, text) = rest.split_once(':').unwrap_or((rest, ""));
        let (from, to) = (from.trim(), to.trim());
        // The marks of connections in the middle of lifelines.
        let (bare_from, bare_to) = (from.trim_end_matches("()"), to.trim_start_matches("()"));
        let is_central = bare_from != from || bare_to != to;
        let (sender, receiver) = (bare_from.trim(), bare_to.trim());
        let name = receiver.trim_start_matches(['+', '-']).trim();
        let is_name = |name: &str| !name.is_empty() && split_at_arrow(name).is_none();
        if !is_name(sender) || !is_name(name) || sender.contains(':') {
            return self.skip(line);
        }
        if is_central || arrow(kind) != sign {
            let note = format!("Line {}: the arrow \"{sign}\"", line.number);
            self.chart.skipped.push(note);
        }
        let (from, to) = (self.step(sender), self.step(name));
        self.part(Part::Message { kind, from, to }, title(text));
        if receiver.starts_with('+') {
            self.activate(name);
        } else if receiver.starts_with('-') {
            self.deactivate(sender, line);
        }
    }
}

pub fn write(mut writer: Writer) -> String {
    let sheet = writer.sheet;
    if sheet.diagram.unwrap_or_default().numbered {
        writer.line(1, "autonumber");
    }
    // Steps need their participants, also if only the steps are written.
    let steps = writer.shown().into_iter();
    let ends = steps.filter_map(|id| sheet.part(id)?.ends());
    let needed: Vec<TopicId> = ends.flat_map(|(from, to)| [from, to]).collect();
    for id in sheet.participants() {
        if writer.has(id) || needed.contains(&id) {
            let word = match sheet.shape_of(id) {
                Shape::Actor => "actor",
                _ => "participant",
            };
            let title = match encode_strictly(sheet.content(id).caption().trim()) {
                title if title.trim().is_empty() => "#32;".to_owned(),
                title => title,
            };
            writer.line(1, &format!("{word} n{} as {title}", id.0));
        }
    }
    write_steps(&mut writer, sheet.root, 1, &mut Vec::new());
    writer.out
}

fn place(side: Side, from: TopicId, to: TopicId) -> String {
    match side {
        Side::Left => format!("left of n{}", from.0),
        Side::Right => format!("right of n{}", from.0),
        Side::Over if from == to => format!("over n{}", from.0),
        Side::Over => format!("over n{},n{}", from.0, to.0),
    }
}

/// `active` has every participant as often as it is active, because Mermaid
/// refuses the end of what has not begun. That only happens if a part of a
/// sheet is written.
fn write_steps(writer: &mut Writer, parent: TopicId, depth: usize, active: &mut Vec<TopicId>) {
    for id in writer.members(parent) {
        let content = writer.sheet.content(id);
        let Some(part) = content.part else { continue };
        let text = encode_strictly(content.caption().trim());
        let line = match part {
            Part::Message { kind, from, to } => {
                format!("n{}{}n{}: {text}", from.0, arrow(kind), to.0)
            }
            Part::Note { side, from, to } => format!("note {}: {text}", place(side, from, to)),
            Part::Activate { who } => {
                active.push(who);
                format!("activate n{}", who.0)
            }
            Part::Deactivate { who } => {
                let Some(at) = active.iter().position(|other| *other == who) else {
                    continue;
                };
                active.swap_remove(at);
                format!("deactivate n{}", who.0)
            }
            Part::Fragment { kind } => format!("{} {text}", kind.keyword()),
            Part::Branch => match writer.sheet.fragment(parent) {
                Some(Fragment::Parallel) => format!("and {text}"),
                Some(Fragment::Alternative) => format!("else {text}"),
                _ => continue,
            },
        };
        if part == Part::Branch {
            writer.line(depth - 1, line.trim_end());
        } else {
            writer.line(depth, line.trim_end());
        }
        if matches!(part, Part::Fragment { .. }) {
            write_steps(writer, id, depth + 1, active);
            writer.line(depth, "end");
        }
    }
}
