//! The board of a sheet as Mermaid `kanban` text, which is only written.

use std::fmt::Write;

use super::text::encode_markdown;
use crate::gantt::words;
use crate::kanban::Board;
use crate::model::{Content, Sheet};

pub fn kanban(sheet: &Sheet, board: &Board) -> String {
    let mut out = String::from("kanban\n");
    for (index, column) in board.columns.iter().enumerate() {
        let name = encode_markdown(&column.group.name());
        let _ = writeln!(out, "  c{index}[\"{name}\"]");
        for card in &column.cards {
            let content = sheet.content(card.id);
            // With a formula in them, cards do not wrap their text.
            let mut title = encode_markdown(&words(content.caption()));
            if let Some(due) = content.due {
                let _ = write!(title, " (due {due})");
            }
            // A card can be in several columns, but an id only once.
            let id = format!("c{index}t{}", card.id.0);
            let _ = writeln!(out, "    {id}[\"{title}\"]{}", details(content));
        }
    }
    out
}

/// People and priority. This part is YAML.
fn details(content: &Content) -> String {
    let mut parts = Vec::new();
    let people: Vec<&str> = content.people().collect();
    if !people.is_empty() {
        // A backslash is special in quotes.
        let people = encode_markdown(&people.join(", ")).replace('\\', "#92;");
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
