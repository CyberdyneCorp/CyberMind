//! The small pieces of flowchart text: statements, names, shapes and lines.

use anyhow::{Result, bail, ensure};

use super::text::decode;
use crate::diagram::{Connector, LineKind, Mark};
use crate::model::Shape;

/// A statement and the number of the line it begins on.
#[derive(Debug, PartialEq)]
pub struct Statement<'a> {
    pub number: usize,
    pub text: &'a str,
}

/// Splits text at line ends and semicolons that are not inside of quotes or
/// `@{…}`.
pub fn statements(text: &str) -> Vec<Statement<'_>> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut number = 1;
    let mut first = 1;
    let mut quoted = false;
    let mut data = false;
    let mut brackets = 0usize;
    let mut push = |from: usize, to: usize, number: usize| {
        let text = text[from..to].trim();
        if !text.is_empty() && !text.starts_with("%%") {
            found.push(Statement { number, text });
        }
    };
    for (at, c) in text.char_indices() {
        let comment = text[start..at].trim_start().starts_with("%%");
        match c {
            '"' if !comment => quoted = !quoted,
            '{' if !quoted && text[..at].ends_with('@') => data = true,
            '}' if data && !quoted => data = false,
            '[' | '(' | '{' if !quoted => brackets += 1,
            ']' | ')' | '}' if !quoted => brackets = brackets.saturating_sub(1),
            '\n' | ';' => {
                let ends = if c == '\n' {
                    !quoted && !data
                } else {
                    !quoted && !data && brackets == 0 && !comment && !is_code(&text[start..at])
                };
                if ends {
                    push(start, at, first);
                    start = at + 1;
                    brackets = 0;
                }
                if c == '\n' {
                    number += 1;
                }
                if ends {
                    first = number;
                }
            }
            _ => {}
        }
    }
    push(start, text.len(), first);
    found
}

/// Whether text ends in a code that a semicolon completes, such as `#quot`.
fn is_code(text: &str) -> bool {
    let Some(at) = text.rfind(['#', '&']) else {
        return false;
    };
    let name = &text[at + 1..];
    !name.is_empty() && name.len() < 9 && name.chars().all(char::is_alphanumeric)
}

/// Reads one statement from left to right.
pub struct Scanner<'a> {
    rest: &'a str,
}

/// A line between two steps.
#[derive(Debug, PartialEq)]
pub struct Link {
    pub style: Connector,
    pub title: String,
    /// `~~~` only influences the layout.
    pub invisible: bool,
}

/// A step where it is mentioned.
#[derive(Debug, Default, PartialEq)]
pub struct Mention<'a> {
    pub name: &'a str,
    pub title: Option<String>,
    pub shape: Option<Shape>,
    pub class: Option<&'a str>,
    /// A shape that is not known here.
    pub unknown: Option<String>,
}

/// Opening and closing brackets with the shapes they stand for, longer ones
/// first.
const BRACKETS: [(&str, &str, Shape); 16] = [
    ("(((", ")))", Shape::DoubleCircle),
    ("((", "))", Shape::Circle),
    ("([", "])", Shape::Pill),
    ("(-", "-)", Shape::Pill),
    ("[[", "]]", Shape::Subprocess),
    ("[(", ")]", Shape::Cylinder),
    ("[/", "/]", Shape::Parallelogram),
    ("[/", "\\]", Shape::Trapezoid),
    ("[\\", "\\]", Shape::ParallelogramBack),
    ("[\\", "/]", Shape::TrapezoidBack),
    ("{{", "}}", Shape::Hexagon),
    ("{", "}", Shape::Diamond),
    ("(", ")", Shape::Rounded),
    ("[", "]", Shape::Rectangle),
    (">", "]", Shape::Flag),
    ("[|", "|]", Shape::Rectangle),
];

/// Names of shapes in `@{ shape: … }`; the first of each shape is written.
const NAMES: [(&str, Shape); 73] = [
    ("doc", Shape::Document),
    ("document", Shape::Document),
    ("docs", Shape::Document),
    ("documents", Shape::Document),
    ("lin-doc", Shape::Document),
    ("comment", Shape::Note),
    ("brace", Shape::Note),
    ("brace-l", Shape::Note),
    ("brace-r", Shape::Note),
    ("braces", Shape::Note),
    ("notch-rect", Shape::Note),
    ("card", Shape::Note),
    ("text", Shape::Plain),
    ("rect", Shape::Rectangle),
    ("proc", Shape::Rectangle),
    ("process", Shape::Rectangle),
    ("rectangle", Shape::Rectangle),
    ("rounded", Shape::Rounded),
    ("event", Shape::Rounded),
    ("stadium", Shape::Pill),
    ("pill", Shape::Pill),
    ("terminal", Shape::Pill),
    ("fr-rect", Shape::Subprocess),
    ("subproc", Shape::Subprocess),
    ("subprocess", Shape::Subprocess),
    ("subroutine", Shape::Subprocess),
    ("framed-rectangle", Shape::Subprocess),
    ("cyl", Shape::Cylinder),
    ("db", Shape::Cylinder),
    ("database", Shape::Cylinder),
    ("cylinder", Shape::Cylinder),
    ("h-cyl", Shape::Cylinder),
    ("das", Shape::Cylinder),
    ("lin-cyl", Shape::Cylinder),
    ("disk", Shape::Cylinder),
    ("circle", Shape::Circle),
    ("circ", Shape::Circle),
    ("sm-circ", Shape::Start),
    ("start", Shape::Start),
    ("small-circle", Shape::Start),
    ("f-circ", Shape::Start),
    ("junction", Shape::Start),
    ("filled-circle", Shape::Start),
    ("fr-circ", Shape::End),
    ("stop", Shape::End),
    ("framed-circle", Shape::End),
    ("fork", Shape::Bar),
    ("join", Shape::Bar),
    ("odd", Shape::Flag),
    ("diam", Shape::Diamond),
    ("decision", Shape::Diamond),
    ("diamond", Shape::Diamond),
    ("question", Shape::Diamond),
    ("hex", Shape::Hexagon),
    ("hexagon", Shape::Hexagon),
    ("prepare", Shape::Hexagon),
    ("lean-r", Shape::Parallelogram),
    ("lean-right", Shape::Parallelogram),
    ("in-out", Shape::Parallelogram),
    ("lean-l", Shape::ParallelogramBack),
    ("lean-left", Shape::ParallelogramBack),
    ("out-in", Shape::ParallelogramBack),
    ("trap-b", Shape::Trapezoid),
    ("trapezoid", Shape::Trapezoid),
    ("priority", Shape::Trapezoid),
    ("trap-t", Shape::TrapezoidBack),
    ("manual", Shape::TrapezoidBack),
    ("inv-trapezoid", Shape::TrapezoidBack),
    ("dbl-circ", Shape::DoubleCircle),
    ("double-circle", Shape::DoubleCircle),
    ("div-rect", Shape::Record),
    ("div-proc", Shape::Record),
    ("divided-rectangle", Shape::Record),
];

/// How a shape is written: in brackets, or by its name.
pub fn notation(shape: Shape) -> Result<(&'static str, &'static str), &'static str> {
    let name = NAMES.iter().find(|(_, known)| *known == shape);
    let bracket = BRACKETS.iter().find(|(.., known)| *known == shape);
    match (bracket, name) {
        (Some((open, close, _)), _) => Ok((open, close)),
        (None, Some((name, _))) => Err(name),
        (None, None) => Ok(("[", "]")),
    }
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Self {
        Scanner { rest: text.trim() }
    }

    pub fn is_done(&self) -> bool {
        self.rest.is_empty()
    }

    pub fn rest(&self) -> &'a str {
        self.rest
    }

    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn take(&mut self, start: &str) -> bool {
        let rest = self.rest.strip_prefix(start);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    /// `&` between steps.
    pub fn and(&mut self) -> bool {
        self.skip_space();
        let found = self.take("&");
        self.skip_space();
        found
    }

    /// Letters, digits and `_`, and signs that do not begin a line.
    pub fn name(&mut self) -> &'a str {
        let mut end = 0;
        let mut chars = self.rest.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let next = chars.peek().map(|(_, c)| *c);
            let inside = at > 0 && next.is_some_and(char::is_alphanumeric);
            let part = c.is_alphanumeric()
                || c == '_'
                || (matches!(c, '-' | '.' | '/' | ':' | '#' | '+') && inside);
            if !part {
                break;
            }
            end = at + c.len_utf8();
        }
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        name
    }

    /// A step with its shape and class, if they are given here.
    pub fn mention(&mut self) -> Result<Mention<'a>> {
        self.skip_space();
        let mut mention = Mention {
            name: self.name(),
            ..Mention::default()
        };
        ensure!(
            !mention.name.is_empty(),
            "a step was expected at \"{}\"",
            shortened(self.rest)
        );
        self.shape(&mut mention)?;
        if self.rest.starts_with("@{") {
            self.data(&mut mention)?;
        }
        if self.take(":::") {
            mention.class = Some(self.name());
        }
        Ok(mention)
    }

    fn shape(&mut self, mention: &mut Mention<'a>) -> Result<()> {
        let mut opened = false;
        for (open, close, shape) in BRACKETS {
            let Some(inner) = self.rest.strip_prefix(open) else {
                continue;
            };
            opened = true;
            let Some(end) = end_of_text(inner, close) else {
                continue;
            };
            mention.title = Some(decode(&inner[..end]));
            mention.shape = Some(shape);
            self.rest = &inner[end + close.len()..];
            return Ok(());
        }
        ensure!(
            !opened,
            "the bracket after \"{}\" is not closed",
            mention.name
        );
        Ok(())
    }

    /// `@{ shape: doc, label: "Text" }`.
    fn data(&mut self, mention: &mut Mention<'a>) -> Result<()> {
        let inner = &self.rest[2..];
        let Some(end) = end_of_text(inner, "}") else {
            bail!("the bracket after \"{}\" is not closed", mention.name);
        };
        for (key, value) in properties(&inner[..end], &[',', '\n']) {
            match key {
                // This part is YAML, where a backslash is special in quotes.
                "label" if value.starts_with('"') => {
                    mention.title = Some(decode(&value.replace("\\\\", "\\")));
                }
                "label" => mention.title = Some(decode(value)),
                "shape" => {
                    let name = value.trim_matches(['"', '\'']);
                    let known = NAMES.iter().find(|(known, _)| *known == name);
                    mention.shape = known.map(|(_, shape)| *shape);
                    if known.is_none() {
                        mention.unknown = Some(name.to_owned());
                    }
                }
                _ => {}
            }
        }
        self.rest = &inner[end + 1..];
        Ok(())
    }

    /// A line such as `-->`, `-- text -->` or `==>|text|`.
    pub fn link(&mut self) -> Result<Option<Link>> {
        self.skip_space();
        let before = self.rest;
        // Lines can have names, as in `a e1@--> b`.
        let name = self.name();
        if name.is_empty() || !self.take("@") {
            self.rest = before;
        }
        let Some((style, invisible, open)) = self.link_start() else {
            self.rest = before;
            return Ok(None);
        };
        let mut link = Link {
            style,
            title: String::new(),
            invisible,
        };
        if open {
            let Some((at, end)) = self.link_end(style.line) else {
                bail!("the line \"{}\" does not end", shortened(before));
            };
            link.title = decode(&self.rest[..at]);
            self.rest = &self.rest[at..];
            link.style.end = end;
            self.body(style.line);
            self.mark();
        } else if self.rest.trim_start().starts_with('|') {
            let inner = &self.rest.trim_start()[1..];
            let Some(end) = end_of_text(inner, "|") else {
                bail!("the text after \"|\" is not closed");
            };
            link.title = decode(&inner[..end]);
            self.rest = &inner[end + 1..];
        }
        Ok(Some(link))
    }

    /// The first part of a line, whether it is invisible, and whether text
    /// follows before its end.
    fn link_start(&mut self) -> Option<(Connector, bool, bool)> {
        let first = self.rest.chars().next()?;
        let start = match first {
            '<' => Mark::Arrow,
            'x' => Mark::Cross,
            'o' => Mark::Circle,
            _ => Mark::None,
        };
        if start != Mark::None {
            self.rest = &self.rest[1..];
        }
        let line = match self.rest {
            rest if rest.starts_with("~~~") => {
                self.rest = rest.trim_start_matches('~');
                return Some((Connector::default(), true, false));
            }
            rest if rest.starts_with("--") => LineKind::Solid,
            rest if rest.starts_with("==") => LineKind::Thick,
            rest if rest.starts_with("-.") => LineKind::Dashed,
            _ => return None,
        };
        let complete = self.body(line);
        let end = self.mark();
        let style = Connector {
            line,
            start,
            end,
            ..Connector::default()
        };
        Some((style, false, end == Mark::None && !complete))
    }

    /// Takes the dashes and tells whether they are a whole line by themselves.
    fn body(&mut self, line: LineKind) -> bool {
        let sign = match line {
            LineKind::Solid => '-',
            LineKind::Thick => '=',
            LineKind::Dashed => {
                self.take("-");
                self.rest = self.rest.trim_start_matches('.');
                return self.take("-");
            }
        };
        let rest = self.rest.trim_start_matches(sign);
        let count = self.rest.len() - rest.len();
        self.rest = rest;
        count > 2
    }

    fn mark(&mut self) -> Mark {
        let mark = match self.rest.chars().next() {
            Some('>') => Mark::Arrow,
            Some('x') => Mark::Cross,
            Some('o') => Mark::Circle,
            _ => return Mark::None,
        };
        self.rest = &self.rest[1..];
        mark
    }

    /// Where the text on a line ends, and what is at the end of the line.
    fn link_end(&self, line: LineKind) -> Option<(usize, Mark)> {
        let sign = match line {
            LineKind::Solid => "--",
            LineKind::Thick => "==",
            LineKind::Dashed => ".-",
        };
        let mut at = end_of_text(self.rest, sign)?;
        while line == LineKind::Dashed && self.rest[..at].ends_with('.') {
            at -= 1;
        }
        let mut end = Scanner {
            rest: &self.rest[at..],
        };
        end.body(line);
        Some((at, end.mark()))
    }
}

/// Where `close` is found outside of quotes.
fn end_of_text(text: &str, close: &str) -> Option<usize> {
    let mut quoted = false;
    text.char_indices().find_map(|(at, c)| {
        quoted ^= c == '"';
        (!quoted && text[at..].starts_with(close)).then_some(at)
    })
}

/// Pairs such as `fill:#fff`, separated by one of the given signs.
pub fn properties<'a>(text: &'a str, separators: &[char]) -> Vec<(&'a str, &'a str)> {
    let mut quoted = false;
    let parts = text.split(|c| {
        quoted ^= c == '"';
        !quoted && separators.contains(&c)
    });
    let pair = |part: &'a str| {
        let (key, value) = part.split_once(':')?;
        Some((key.trim(), value.trim()))
    };
    parts.filter_map(pair).collect()
}

pub fn shortened(text: &str) -> String {
    let mut short: String = text.chars().take(40).collect();
    if short.len() < text.len() {
        short.push('…');
    }
    short.replace('\n', " ")
}
