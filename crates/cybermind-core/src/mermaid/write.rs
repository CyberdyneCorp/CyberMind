use std::collections::HashSet;
use std::fmt::Write;

use super::lines::Writer;
use super::scan::notation;
use super::text::encode;
use super::{Colors, LANE, class, entity, sequence, state};
use crate::diagram::{Connector, Direction, Kind, LineKind, Mark};
use crate::model::{Content, Sheet, TopicId};

/// A diagram as Mermaid text. Notes, pictures, markers, the way of lines and
/// places set by hand are not part of Mermaid.
pub fn text(sheet: &Sheet) -> String {
    write(sheet, None)
}

/// Only some shapes, with everything in them and the lines between them.
pub fn text_of(sheet: &Sheet, shapes: &[TopicId]) -> String {
    let all = shapes.iter().flat_map(|id| sheet.subtree(*id)).collect();
    write(sheet, Some(all))
}

pub fn direction_code(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "TD",
        Direction::Up => "BT",
        Direction::Right => "LR",
        Direction::Left => "RL",
    }
}

impl Colors {
    pub fn of(content: &Content) -> Colors {
        Colors {
            fill: content.style.fill,
            text: content.style.text,
            line: content.style.branch,
        }
    }

    pub fn css(&self) -> String {
        let named = [
            ("fill", self.fill),
            ("color", self.text),
            ("stroke", self.line),
        ];
        let parts = named
            .iter()
            .filter_map(|(name, color)| Some(format!("{name}:{}", color.as_ref()?.rgb_hex())));
        parts.collect::<Vec<_>>().join(",")
    }
}

fn write(sheet: &Sheet, only: Option<HashSet<TopicId>>) -> String {
    match sheet.diagram.unwrap_or_default().kind {
        Kind::Flowchart | Kind::ConceptMap => flowchart(sheet, only),
        Kind::State => state::write(Writer::new("stateDiagram-v2", sheet, only)),
        Kind::Entity => entity::write(Writer::new("erDiagram", sheet, only)),
        Kind::Class => class::write(Writer::new("classDiagram", sheet, only)),
        Kind::Sequence => sequence::write(Writer::plain("sequenceDiagram", sheet, only)),
    }
}

fn flowchart(sheet: &Sheet, only: Option<HashSet<TopicId>>) -> String {
    let diagram = sheet.diagram.unwrap_or_default();
    let is_shown = |id: TopicId| only.as_ref().is_none_or(|only| only.contains(&id));
    let mut out = format!("flowchart {}\n", direction_code(diagram.direction));
    // The members of a group come between its beginning and end.
    enum Part {
        Shape(TopicId, usize),
        End(usize),
    }
    let children = |id: TopicId, depth: usize| {
        let children = sheet.topic(id).children.iter().rev();
        children.map(move |child| Part::Shape(*child, depth))
    };
    let mut open: Vec<Part> = children(sheet.root, 1).collect();
    let mut shown = Vec::new();
    while let Some(part) = open.pop() {
        match part {
            Part::End(depth) => {
                let _ = writeln!(out, "{}end", "  ".repeat(depth));
            }
            Part::Shape(id, depth) if !is_shown(id) => open.extend(children(id, depth)),
            Part::Shape(id, depth) => {
                shown.push(id);
                let indent = "  ".repeat(depth);
                if sheet.is_group(id) {
                    let title = encode(sheet.content(id).title.trim());
                    let _ = writeln!(out, "{indent}subgraph n{}[\"{title}\"]", id.0);
                    open.push(Part::End(depth));
                    open.extend(children(id, depth + 1));
                } else {
                    let _ = writeln!(out, "{indent}{}", step(sheet, id));
                }
            }
        }
    }
    for line in &sheet.relationships {
        if is_shown(line.from) && is_shown(line.to) {
            let link = link(&line.style);
            let title = match line.title.trim() {
                "" => String::new(),
                title => format!("|\"{}\"|", encode(title)),
            };
            let _ = writeln!(out, "  n{} {link}{title} n{}", line.from.0, line.to.0);
        }
    }
    for id in &shown {
        let css = Colors::of(sheet.content(*id)).css();
        if !css.is_empty() {
            let _ = writeln!(out, "  style n{} {css}", id.0);
        }
    }
    for id in shown.iter().filter(|id| sheet.is_lane(**id)) {
        let _ = writeln!(out, "  class n{} {LANE}", id.0);
    }
    out
}

fn step(sheet: &Sheet, id: TopicId) -> String {
    let title = encode(sheet.content(id).caption().trim());
    match notation(sheet.shape_of(id)) {
        Ok((open, close)) => format!("n{}{open}\"{title}\"{close}", id.0),
        Err(name) => {
            // This part is YAML, where a backslash is special in quotes.
            let title = title.replace('\\', "\\\\");
            format!("n{}@{{ shape: {name}, label: \"{title}\" }}", id.0)
        }
    }
}

fn link(style: &Connector) -> String {
    let start = match style.start {
        Mark::None => "",
        Mark::Arrow => "<",
        Mark::Circle => "o",
        Mark::Cross => "x",
        // These come from other kinds of diagrams.
        _ => "",
    };
    let end = match (style.end, style.line) {
        (Mark::Arrow, _) => ">",
        (Mark::Circle, _) => "o",
        (Mark::Cross, _) => "x",
        (_, LineKind::Solid) => "-",
        (_, LineKind::Thick) => "=",
        (_, LineKind::Dashed) => "",
    };
    let body = match style.line {
        LineKind::Solid => "--",
        LineKind::Thick => "==",
        LineKind::Dashed => "-.-",
    };
    format!("{start}{body}{end}")
}
