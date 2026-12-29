use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};

use super::lines::lines;
use super::scan::{Link, Mention, Scanner, Statement, properties, shortened, statements};
use super::text::decode;
use super::{Chart, Colors, LANE, Line, Step, sequence};
use crate::color::Color;
use crate::diagram::{Direction, Kind};
use crate::model::Shape;

/// More than anybody can look at, and little enough to lay out.
const MOST: usize = 20_000;

/// The text without a code fence, comments and settings at the top, and the
/// title those settings may have.
fn body(text: &str) -> (usize, &str, Option<String>) {
    let mut at = 0;
    let mut number = 1;
    let mut title = None;
    let mut settings = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if settings {
            settings = trimmed != "---";
            let named = trimmed.strip_prefix("title:");
            title = title.or(named.map(|t| t.trim().trim_matches(['"', '\'']).to_owned()));
        } else if trimmed == "---" {
            settings = true;
        } else if !trimmed.is_empty() && !trimmed.starts_with("%%") && !trimmed.starts_with("```") {
            break;
        }
        at += line.len();
        number += 1;
    }
    let rest = &text[at..];
    let end = rest.find("\n```").unwrap_or(rest.len());
    (number, &rest[..end], title.filter(|t| !t.is_empty()))
}

/// Direction and rest of a line such as `flowchart LR`.
fn header(line: &str) -> Option<(Direction, &str)> {
    let line = line.trim_start();
    let (word, rest) = line.split_at(line.find([' ', '\t', ';', '\n']).unwrap_or(line.len()));
    let is_graph = word == "graph";
    if !is_graph && !matches!(word, "flowchart" | "flowchart-elk") {
        return None;
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    let (word, after) = rest.split_at(rest.find([' ', '\t', ';', '\n']).unwrap_or(rest.len()));
    let direction = match word.trim() {
        "" => return Some((Direction::Down, rest)),
        code => match self::direction(code) {
            Some(direction) => direction,
            // "graph theory" is no diagram.
            None if is_graph => return None,
            None => return Some((Direction::Down, rest)),
        },
    };
    Some((direction, after))
}

/// Whether text begins like a Mermaid diagram that can be read, with or without
/// a code fence.
pub fn is_diagram_text(text: &str) -> bool {
    dialect(body(text).1).is_some()
}

/// The kind of diagram, its direction, and what follows the first word.
fn dialect(text: &str) -> Option<(Kind, Direction, &str)> {
    if let Some((direction, rest)) = header(text) {
        return Some((Kind::Flowchart, direction, rest));
    }
    let (line, rest) = text.split_at(text.find('\n').unwrap_or(text.len()));
    let kind = match line.trim().trim_end_matches(';') {
        "stateDiagram" | "stateDiagram-v2" => Kind::State,
        "erDiagram" => Kind::Entity,
        "classDiagram" | "classDiagram-v2" => Kind::Class,
        "sequenceDiagram" => Kind::Sequence,
        _ => return None,
    };
    Some((kind, Direction::default(), rest))
}

pub(super) fn direction(code: &str) -> Option<Direction> {
    Some(match code {
        "TB" | "TD" | "v" => Direction::Down,
        "BT" | "^" => Direction::Up,
        "LR" | ">" => Direction::Right,
        "RL" | "<" => Direction::Left,
        _ => return None,
    })
}

impl Chart {
    pub fn read(text: &str) -> Result<Chart> {
        let (first, text, title) = body(text);
        let (kind, direction, text) = dialect(text).context(
            "the text does not begin like a Mermaid diagram, for example with \"flowchart TD\"",
        )?;
        let mut reader = Reader {
            chart: Chart {
                kind,
                title,
                direction,
                ..Chart::default()
            },
            ..Reader::default()
        };
        let statements = match kind {
            Kind::Flowchart => statements(text),
            Kind::Sequence => sequence::statements(text),
            _ => lines(text),
        };
        for mut statement in statements {
            statement.number += first - 1;
            let number = statement.number;
            let read = match kind {
                Kind::State => reader.state_line(&statement),
                Kind::Entity => reader.entity_line(&statement),
                Kind::Class => reader.class_line(&statement),
                Kind::Sequence => reader.sequence_line(&statement),
                Kind::Flowchart | Kind::ConceptMap => reader.statement(statement),
            };
            read.with_context(|| format!("line {number} is not valid"))?;
        }
        let open = reader.open.last().or(reader.record.as_ref());
        let open = open.map(|(_, number)| number);
        if let Some(number) = open.or(reader.blocks.last().map(|(_, number)| number)) {
            let end = match kind {
                Kind::Flowchart | Kind::Sequence => "end",
                _ => "}",
            };
            bail!("what begins in line {number} has no \"{end}\"");
        }
        Ok(reader.finish())
    }
}

#[derive(Default)]
pub(super) struct Reader {
    pub chart: Chart,
    names: HashMap<String, usize>,
    /// Groups around the current line, and where they began.
    pub open: Vec<(usize, usize)>,
    /// The entity or class whose rows are read, and where it began.
    pub record: Option<(usize, usize)>,
    /// The note whose lines are read.
    pub note: Option<usize>,
    /// Fragments of a sequence around the current line, and where they began.
    /// Those that are left out have no step.
    pub blocks: Vec<(Option<usize>, usize)>,
    /// How often each participant is active.
    pub active: HashMap<usize, usize>,
    /// Whether a step belongs to a group is decided the first time a group
    /// mentions it.
    is_group: Vec<bool>,
    classes: HashMap<String, Colors>,
    pub members: Vec<(usize, String)>,
    /// Inside of the braces of an `accDescr`.
    pub describing: bool,
}

impl Reader {
    fn statement(&mut self, statement: Statement) -> Result<()> {
        let text = statement.text;
        if self.describing {
            self.describing = !text.ends_with('}');
            return Ok(());
        }
        let end = text.find(|c: char| c.is_whitespace() || c == ':');
        let (word, rest) = text.split_at(end.unwrap_or(text.len()));
        // These words can also be the names of steps.
        let rest = rest.trim();
        let is_step = rest.starts_with(['-', '=', '&', '<', ':']) && !rest.starts_with(": ");
        match word {
            "subgraph" => self.begin(rest, statement.number)?,
            "end" => {
                let closed = self.open.pop();
                ensure!(closed.is_some(), "\"end\" without a subgraph");
            }
            "classDef" if !is_step => self.define_class(rest),
            "class" if !is_step => self.assign_class(rest),
            "style" if !is_step => self.style(rest),
            "click" | "linkStyle" | "direction" | "accTitle" | "accDescr" if !is_step => {
                self.describing = word == "accDescr" && rest.starts_with('{');
                self.describing &= !rest.ends_with('}');
                self.skip(&statement);
            }
            _ => self.chain(&statement)?,
        }
        self.too_large()
    }

    pub fn too_large(&self) -> Result<()> {
        let rows: usize = self.chart.steps.iter().map(|step| step.rows.len()).sum();
        let size = self.chart.steps.len() + self.chart.lines.len() + rows;
        ensure!(size <= MOST, "the diagram is too large");
        Ok(())
    }

    pub fn skip(&mut self, statement: &Statement) {
        let text = shortened(statement.text);
        self.chart
            .skipped
            .push(format!("Line {}: {text}", statement.number));
    }

    // ---- steps and lines -------------------------------------------------

    fn chain(&mut self, statement: &Statement) -> Result<()> {
        let mut scanner = Scanner::new(statement.text);
        let mut from = self.steps(&mut scanner, statement)?;
        while !scanner.is_done() {
            let Some(link) = scanner.link()? else {
                bail!("\"{}\" was not expected", shortened(scanner.rest()));
            };
            let to = self.steps(&mut scanner, statement)?;
            if link.invisible {
                self.skip(statement);
            } else {
                self.join(&from, &to, &link)?;
            }
            from = to;
        }
        Ok(())
    }

    fn join(&mut self, from: &[usize], to: &[usize], link: &Link) -> Result<()> {
        ensure!(from.len() * to.len() <= MOST, "the diagram is too large");
        for from in from {
            for to in to {
                self.chart.lines.push(Line {
                    from: *from,
                    to: *to,
                    title: link.title.clone(),
                    style: link.style,
                    ..Line::default()
                });
            }
        }
        Ok(())
    }

    /// One step, or several with `&` between them.
    fn steps(&mut self, scanner: &mut Scanner, statement: &Statement) -> Result<Vec<usize>> {
        let mut found = Vec::new();
        loop {
            let mention = scanner.mention()?;
            if let Some(shape) = &mention.unknown {
                let note = format!("Line {}: the shape \"{shape}\"", statement.number);
                self.chart.skipped.push(note);
            }
            found.push(self.mention(mention));
            if !scanner.and() {
                return Ok(found);
            }
        }
    }

    fn mention(&mut self, mention: Mention) -> usize {
        let index = self.step(mention.name);
        self.enter(index);
        let step = &mut self.chart.steps[index];
        step.title = mention.title.or(step.title.take());
        step.shape = mention.shape.or(step.shape);
        if let Some(class) = mention.class {
            self.members.push((index, class.to_owned()));
        }
        index
    }

    pub fn step(&mut self, name: &str) -> usize {
        if let Some(index) = self.names.get(name) {
            return *index;
        }
        let index = self.unnamed(Step {
            name: name.to_owned(),
            ..Step::default()
        });
        self.names.insert(name.to_owned(), index);
        index
    }

    /// Adds a step that nothing refers to by name.
    pub fn unnamed(&mut self, step: Step) -> usize {
        self.is_group.push(false);
        self.chart.steps.push(step);
        self.chart.steps.len() - 1
    }

    /// Puts a step into the current group, unless it has one or is around it.
    pub fn enter(&mut self, index: usize) {
        let Some((group, _)) = self.open.last() else {
            return;
        };
        let mut around = Some(*group);
        while let Some(outer) = around {
            if outer == index {
                return;
            }
            around = self.chart.steps[outer].group;
        }
        self.chart.steps[index].group.get_or_insert(*group);
    }

    // ---- groups ----------------------------------------------------------

    /// `subgraph name [Title]`, `subgraph Some title` or just `subgraph`.
    fn begin(&mut self, rest: &str, number: usize) -> Result<()> {
        let mut scanner = Scanner::new(rest);
        let mut name = scanner.name().to_owned();
        let after = scanner.rest().trim_start();
        let bracket = after.strip_prefix('[').and_then(|t| t.strip_suffix(']'));
        let title = if let Some(title) = bracket {
            title
        } else {
            if !after.is_empty() || name.is_empty() {
                name = format!("subgraph {number} {rest}");
            }
            rest
        };
        self.open_group(&name, Some(decode(title)), number)
    }

    pub fn open_group(&mut self, name: &str, title: Option<String>, number: usize) -> Result<()> {
        ensure!(self.open.len() < 100, "groups are nested too deeply");
        let known = self.names.contains_key(name);
        let index = self.step(name);
        ensure!(
            !self.is_group[index],
            "there are two groups called \"{name}\""
        );
        // The group comes to be here, also if a line has named it before.
        if known {
            let group = self.chart.steps[index].group;
            ensure!(
                self.open.iter().all(|(open, _)| *open != index),
                "a group is inside of itself"
            );
            if group.is_none() {
                self.enter(index);
            }
        } else {
            self.enter(index);
        }
        self.is_group[index] = true;
        let step = &mut self.chart.steps[index];
        step.title = title.or(step.title.take());
        step.shape = Some(Shape::Frame);
        self.open.push((index, number));
        Ok(())
    }

    // ---- colours ---------------------------------------------------------

    pub fn define_class(&mut self, rest: &str) {
        let (names, style) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        for name in names.split(',') {
            self.classes.insert(name.trim().to_owned(), colors(style));
        }
    }

    pub fn assign_class(&mut self, rest: &str) {
        let Some((names, class)) = rest.rsplit_once(char::is_whitespace) else {
            return;
        };
        for name in names.split(',') {
            let index = self.step(name.trim());
            self.members.push((index, class.to_owned()));
        }
    }

    pub fn style(&mut self, rest: &str) {
        let (names, style) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        for name in names.split(',') {
            let index = self.step(name.trim());
            let step = &mut self.chart.steps[index];
            step.colors = colors(style).or(step.colors);
        }
    }

    fn finish(mut self) -> Chart {
        for (index, class) in self.members {
            let step = &mut self.chart.steps[index];
            if class == LANE && self.is_group[index] {
                step.shape = Some(Shape::Lane);
            }
            let class = self.classes.get(&class).copied().unwrap_or_default();
            step.colors = step.colors.or(class);
        }
        if let Some(general) = self.classes.get("default") {
            let steps = self.chart.steps.iter_mut().zip(&self.is_group);
            for (step, _) in steps.filter(|(_, group)| !**group) {
                step.colors = step.colors.or(*general);
            }
        }
        for step in &mut self.chart.steps {
            // Their names are no titles.
            if step.shape.is_some_and(Shape::is_sign) {
                step.title.get_or_insert_default();
            }
        }
        // In sequences the order says what happens when.
        if self.chart.kind != Kind::Sequence {
            self.chart.outside_in();
        }
        self.chart
    }
}

impl Chart {
    /// Sorts groups before their members, which can be named earlier.
    fn outside_in(&mut self) {
        let depth = |mut index: usize| {
            let mut depth = 0;
            while let Some(group) = self.steps[index].group {
                index = group;
                depth += 1;
            }
            depth
        };
        let mut order: Vec<usize> = (0..self.steps.len()).collect();
        order.sort_by_cached_key(|index| depth(*index));
        let mut place = vec![0; order.len()];
        for (new, old) in order.iter().enumerate() {
            place[*old] = new;
        }
        let steps = order.iter().map(|old| {
            let mut step = std::mem::take(&mut self.steps[*old]);
            step.group = step.group.map(|group| place[group]);
            step
        });
        self.steps = steps.collect();
        for line in &mut self.lines {
            (line.from, line.to) = (place[line.from], place[line.to]);
        }
    }
}

impl Colors {
    fn or(self, other: Colors) -> Colors {
        Colors {
            fill: self.fill.or(other.fill),
            text: self.text.or(other.text),
            line: self.line.or(other.line),
        }
    }
}

fn colors(style: &str) -> Colors {
    let mut found = Colors::default();
    for (key, value) in properties(style, &[',']) {
        let color = color(value.trim_end_matches(';').trim());
        match key {
            "fill" => found.fill = color,
            "color" => found.text = color,
            "stroke" => found.line = color,
            _ => {}
        }
    }
    found
}

fn color(text: &str) -> Option<Color> {
    const NAMES: [(&str, u32); 20] = [
        ("white", 0xffffff),
        ("black", 0x000000),
        ("red", 0xff0000),
        ("green", 0x008000),
        ("blue", 0x0000ff),
        ("yellow", 0xffff00),
        ("orange", 0xffa500),
        ("purple", 0x800080),
        ("pink", 0xffc0cb),
        ("gray", 0x808080),
        ("grey", 0x808080),
        ("lightgray", 0xd3d3d3),
        ("lightgrey", 0xd3d3d3),
        ("lightblue", 0xadd8e6),
        ("lightgreen", 0x90ee90),
        ("cyan", 0x00ffff),
        ("teal", 0x008080),
        ("navy", 0x000080),
        ("gold", 0xffd700),
        ("brown", 0xa52a2a),
    ];
    if let Some((_, rgb)) = NAMES.iter().find(|(name, _)| *name == text) {
        return Some(Color::hex(*rgb));
    }
    let digits = text.strip_prefix('#')?;
    if digits.len() == 3 {
        let long: String = digits.chars().flat_map(|c| [c, c]).collect();
        return long.parse().ok();
    }
    digits.parse().ok()
}
