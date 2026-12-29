//! The board of a sheet as Mermaid `kanban` text, which is only written.

use std::collections::HashMap;
use std::fmt::Write;

use anyhow::{Result, ensure};

use super::text::encode_markdown;
use crate::gantt::words;
use crate::kanban::Board;
use crate::model::{Content, Sheet};

/// A task with thousands of names is written once for each of them, with all of
/// them. Mermaid itself gives up far earlier.
const MOST_TEXT: usize = 16 * 1024 * 1024;

pub fn kanban(sheet: &Sheet, board: &Board) -> Result<String> {
    let mut out = String::from("kanban\n");
    let mut texts = HashMap::new();
    for (index, column) in board.columns.iter().enumerate() {
        let name = encode_markdown(&column.group.name());
        let _ = writeln!(out, "  c{index}[\"{name}\"]");
        for card in &column.cards {
            let text = texts
                .entry(card.id)
                .or_insert_with(|| card_text(sheet.content(card.id)));
            let fits = out.len() + text.len() <= MOST_TEXT;
            ensure!(fits, "this board is too large for Mermaid text");
            // A card can be in several columns, but an id only once.
            let id = format!("c{index}t{}", card.id.0);
            let _ = writeln!(out, "    {id}{text}");
        }
    }
    Ok(out)
}

/// What follows the id of a card.
fn card_text(content: &Content) -> String {
    // With a formula in them, cards do not wrap their text.
    let mut title = encode_markdown(&words(content.caption()));
    if let Some(due) = content.due {
        let _ = write!(title, " (due {due})");
    }
    format!("[\"{title}\"]{}", details(content))
}

/// People and priority. This part is YAML.
fn details(content: &Content) -> String {
    let mut parts = Vec::new();
    let people: Vec<&str> = content.people().collect();
    if !people.is_empty() {
        let people = encode_markdown(&people.join(", "));
        parts.push(format!("assigned: \"{people}\""));
    }
    if let Some(priority) = content.markers.priority {
        let name = match priority {
            0 | 1 => "Very High",
            2 => "High",
            3 => "Medium",
            4 => "Low",
            _ => "Very Low",
        };
        parts.push(format!("priority: \"{name}\""));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!("@{{ {} }}", parts.join(", "))
}
