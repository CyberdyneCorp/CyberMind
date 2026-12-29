//! Rows inside of shapes: the attributes of entities and members of classes.

use serde::{Deserialize, Serialize};

use super::Kind;
use crate::font;

pub(crate) const SIZE: f32 = 12.5;
const HEIGHT: f32 = 21.;
/// Between the rows and the outline or dividers.
const PAD: f32 = 12.;
const EDGE: f32 = 5.;
const GAP: f32 = 14.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Key {
    Primary,
    Foreign,
    Unique,
}

impl Key {
    pub const ALL: [Key; 3] = [Key::Primary, Key::Foreign, Key::Unique];

    pub fn code(self) -> &'static str {
        match self {
            Key::Primary => "PK",
            Key::Foreign => "FK",
            Key::Unique => "UK",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Key::Primary => "Primary key",
            Key::Foreign => "Foreign key",
            Key::Unique => "Unique",
        }
    }

    fn of(code: &str) -> Option<Key> {
        let mut all = Key::ALL.into_iter();
        all.find(|key| key.code().eq_ignore_ascii_case(code))
    }
}

/// Who can see a member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    Public,
    Private,
    Protected,
    Package,
}

impl Access {
    pub const ALL: [Access; 4] = [
        Access::Public,
        Access::Private,
        Access::Protected,
        Access::Package,
    ];

    pub fn sign(self) -> char {
        match self {
            Access::Public => '+',
            Access::Private => '-',
            Access::Protected => '#',
            Access::Package => '~',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Access::Public => "Public",
            Access::Private => "Private",
            Access::Protected => "Protected",
            Access::Package => "Package",
        }
    }
}

/// Whether a member belongs to the class itself or is left to others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scope {
    Static,
    Abstract,
}

impl Scope {
    pub const ALL: [Scope; 2] = [Scope::Static, Scope::Abstract];

    fn sign(self) -> char {
        match self {
            Scope::Static => '$',
            Scope::Abstract => '*',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scope::Static => "Static",
            Scope::Abstract => "Abstract",
        }
    }
}

/// An attribute of an entity, or a member of a class.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    /// All of a member, such as `pay(amount) bool`.
    pub name: String,
    /// The type of an attribute.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comment: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
}

impl Row {
    /// Reads a row as people type it: `string name PK "comment"` in an entity,
    /// `+pay(amount) bool$` in a class.
    pub fn parse(kind: Kind, text: &str) -> Row {
        let text = text.trim();
        if kind == Kind::Entity {
            attribute(text)
        } else {
            member(text)
        }
    }

    /// The row in the notation that `parse` reads.
    pub fn text(&self, kind: Kind) -> String {
        if kind == Kind::Entity {
            let keys: Vec<&str> = self.keys.iter().map(|key| key.code()).collect();
            let mut text = format!("{} {}", self.kind, self.name);
            if !keys.is_empty() {
                text.push_str(&format!(" {}", keys.join(", ")));
            }
            if !self.comment.is_empty() {
                text.push_str(&format!(" \"{}\"", self.comment));
            }
            return text.trim().to_owned();
        }
        let access = self.access.map(Access::sign);
        let scope = self.scope.map(Scope::sign);
        let signs = |sign: Option<char>| sign.map(String::from).unwrap_or_default();
        signs(access) + &self.name + &signs(scope)
    }

    pub fn is_method(&self) -> bool {
        self.name.contains('(')
    }

    pub fn has_key(&self, key: Key) -> bool {
        self.keys.contains(&key)
    }

    pub fn toggle_key(&mut self, key: Key) {
        if self.has_key(key) {
            self.keys.retain(|known| *known != key);
        } else {
            self.keys.push(key);
            self.keys.sort_by_key(|key| *key as u8);
        }
    }
}

fn attribute(text: &str) -> Row {
    let (words, comment) = match text.split_once('"') {
        Some((words, comment)) => (words, comment.strip_suffix('"').unwrap_or(comment)),
        None => (text, ""),
    };
    let mut words = words.split_whitespace();
    let first = words.next().unwrap_or_default().to_owned();
    let mut row = Row {
        comment: comment.trim().to_owned(),
        ..Row::default()
    };
    // Mermaid needs a type, so a name alone gets a usual one.
    (row.kind, row.name) = match words.next() {
        Some(name) => (first, name.to_owned()),
        None if first.is_empty() => return row,
        None => ("string".to_owned(), first),
    };
    let rest: Vec<&str> = words.collect();
    for word in rest.join(" ").split([',', ' ']) {
        match Key::of(word) {
            Some(key) if !row.has_key(key) => row.toggle_key(key),
            _ => {}
        }
    }
    row
}

fn member(text: &str) -> Row {
    let access = Access::ALL
        .into_iter()
        .find(|access| text.starts_with(access.sign()));
    let mut name = text[access.map_or(0, |_| 1)..].trim().to_owned();
    let mut scope = None;
    for option in Scope::ALL {
        let sign = option.sign();
        // Also before the type that a method returns.
        let inside = format!("){sign}");
        if let Some(at) = name.find(&inside) {
            name.remove(at + 1);
            scope = Some(option);
        } else if name.ends_with(sign) {
            name.pop();
            scope = Some(option);
        }
    }
    Row {
        name: name.trim().to_owned(),
        access,
        scope,
        ..Row::default()
    }
}

/// A piece of a row.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub text: String,
    /// From the left of the outline.
    pub x: f32,
    pub width: f32,
    /// Less important than the name.
    pub faint: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Placed {
    /// Of the row in the content.
    pub index: usize,
    /// From the top of the rows.
    pub top: f32,
    pub cells: Vec<Cell>,
    pub scope: Option<Scope>,
}

/// Measured rows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    pub rows: Vec<Placed>,
    pub dividers: Vec<f32>,
    pub width: f32,
    pub height: f32,
}

impl Table {
    pub fn new(kind: Kind, rows: &[Row]) -> Table {
        if rows.is_empty() {
            return Table::default();
        }
        let mut table = Table {
            dividers: vec![0.],
            ..Table::default()
        };
        if kind == Kind::Entity {
            table.add(rows.iter().enumerate().map(columns).collect());
            return table;
        }
        let numbered = || rows.iter().enumerate();
        let fields: Vec<_> = numbered().filter(|(_, row)| !row.is_method()).collect();
        let methods: Vec<_> = numbered().filter(|(_, row)| row.is_method()).collect();
        for part in [fields, methods] {
            if part.is_empty() {
                continue;
            }
            if table.height > 0. {
                table.dividers.push(table.height);
            }
            table.add(part.into_iter().map(line).collect());
        }
        table
    }

    /// Adds rows whose cells are columns.
    fn add(&mut self, rows: Vec<(Placed, Vec<String>)>) {
        let measure = |text: &String| font::width(text, SIZE, false);
        let count = rows.first().map_or(0, |(_, cells)| cells.len());
        let widths: Vec<f32> = (0..count)
            .map(|column| {
                let cells = rows.iter().map(|(_, cells)| measure(&cells[column]));
                cells.fold(0., f32::max)
            })
            .collect();
        self.height += EDGE;
        for (mut placed, cells) in rows {
            placed.top = self.height;
            let mut x = PAD;
            for (column, text) in cells.into_iter().enumerate() {
                let width = measure(&text);
                if width > 0. {
                    placed.cells.push(Cell {
                        text,
                        x,
                        width,
                        faint: count > 1 && column != 1,
                    });
                }
                if widths[column] > 0. {
                    x += widths[column] + GAP;
                }
            }
            self.width = self.width.max(x - GAP + PAD);
            self.height += HEIGHT;
            self.rows.push(placed);
        }
        self.height += EDGE;
    }

    /// The row at a height below the title.
    pub fn row_at(&self, y: f32) -> Option<usize> {
        let mut rows = self.rows.iter();
        let row = rows.find(|row| (row.top..row.top + HEIGHT).contains(&y))?;
        Some(row.index)
    }
}

impl Placed {
    fn new((index, row): (usize, &Row)) -> Placed {
        Placed {
            index,
            top: 0.,
            cells: Vec::new(),
            scope: row.scope,
        }
    }

    pub fn height(&self) -> f32 {
        HEIGHT
    }
}

fn columns((index, row): (usize, &Row)) -> (Placed, Vec<String>) {
    let keys: Vec<&str> = row.keys.iter().map(|key| key.code()).collect();
    let cells = vec![
        row.kind.clone(),
        row.name.clone(),
        keys.join(", "),
        row.comment.clone(),
    ];
    (Placed::new((index, row)), cells)
}

fn line((index, row): (usize, &Row)) -> (Placed, Vec<String>) {
    let access = row.access.map(|access| format!("{} ", access.sign()));
    let text = access.unwrap_or_default() + &row.name;
    (Placed::new((index, row)), vec![text])
}
