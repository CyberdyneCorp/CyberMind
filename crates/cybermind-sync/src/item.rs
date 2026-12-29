//! The parts of a document that merge on their own, and the names of their
//! fields in the CRDT.

use std::fmt;
use std::str::FromStr;

use anyhow::{Context, Error, Result, bail};
use cybermind_core::TopicId;

/// Something with fields. Topics are shapes in diagrams, and lines are their
/// connectors. The first number is always the id of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Document,
    Sheet(u64),
    Topic(u64, TopicId),
    /// An entry in a list of a topic.
    Entry(u64, TopicId, List, u64),
    /// A relationship.
    Line(u64, u64),
    /// A boundary.
    Frame(u64, u64),
}

/// Lists of a topic that merge entry by entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum List {
    Labels,
    Stickers,
    Callouts,
    Rows,
}

impl List {
    pub const ALL: [List; 4] = [List::Labels, List::Stickers, List::Callouts, List::Rows];

    /// The field of the topic that the list comes from.
    pub fn field(self) -> &'static str {
        match self {
            List::Labels => "labels",
            List::Stickers => "markers.stickers",
            List::Callouts => "callouts",
            List::Rows => "rows",
        }
    }
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Item::Document => write!(f, "document"),
            Item::Sheet(sheet) => write!(f, "sheet/{sheet}"),
            Item::Topic(sheet, topic) => write!(f, "topic/{sheet}/{}", topic.0),
            Item::Entry(sheet, topic, list, key) => {
                write!(f, "entry/{sheet}/{}/{}/{key}", topic.0, list.field())
            }
            Item::Line(sheet, key) => write!(f, "line/{sheet}/{key}"),
            Item::Frame(sheet, key) => write!(f, "frame/{sheet}/{key}"),
        }
    }
}

impl FromStr for Item {
    type Err = Error;

    fn from_str(text: &str) -> Result<Item> {
        let number = |text: &str| text.parse::<u64>().context("a part has a wrong number");
        let parts: Vec<&str> = text.split('/').collect();
        Ok(match parts[..] {
            ["document"] => Item::Document,
            ["sheet", sheet] => Item::Sheet(number(sheet)?),
            ["topic", sheet, topic] => Item::Topic(number(sheet)?, TopicId(number(topic)?)),
            ["entry", sheet, topic, list, key] => {
                let mut lists = List::ALL.into_iter();
                let list = lists.find(|known| known.field() == list);
                let list = list.context("a list is unknown")?;
                Item::Entry(number(sheet)?, TopicId(number(topic)?), list, number(key)?)
            }
            ["line", sheet, key] => Item::Line(number(sheet)?, number(key)?),
            ["frame", sheet, key] => Item::Frame(number(sheet)?, number(key)?),
            _ => bail!("a part is unknown"),
        })
    }
}

/// The name of a field in the CRDT.
pub fn key(item: Item, field: &str) -> String {
    format!("{item}:{field}")
}

pub fn parse_key(key: &str) -> Result<(Item, &str)> {
    let (item, field) = key.split_once(':').context("a field has no name")?;
    let known: Item = item.parse()?;
    // `01` and `+1` are numbers too, but there must be one name for each part.
    anyhow::ensure!(known.to_string() == item, "a part has a wrong number");
    Ok((known, field))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_fields_can_be_read_back() {
        let topic = TopicId(u64::MAX);
        let entries = List::ALL.map(|list| Item::Entry(1, topic, list, 5));
        let items = [
            Item::Document,
            Item::Sheet(3),
            Item::Topic(3, topic),
            Item::Line(3, 4),
            Item::Frame(3, 4),
        ];
        for item in items.into_iter().chain(entries) {
            let name = key(item, "style.fill");
            assert_eq!(parse_key(&name).unwrap(), (item, "style.fill"));
        }
        for bad in [
            "",
            ":",
            "title",
            "sheet:title",
            "sheet/x:title",
            "sheet/01:title",
            "sheet/+1:title",
            "sheet/1/2:title",
            "entry/1/2/title/3:order",
            "topic/1/99999999999999999999:title",
        ] {
            assert!(parse_key(bad).is_err(), "{bad}");
        }
    }
}
