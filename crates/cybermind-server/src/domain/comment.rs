//! Threads of comments on parts of a map.

use serde::Serialize;
use uuid::Uuid;

use super::limits::{MAX_COMMENT, MAX_MENTIONS};
use super::person::{Profile, UserId};
use super::refusal::Refusal;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Thread {
    pub id: Uuid,
    /// See [`check_part`].
    pub part: String,
    pub resolved: Option<Resolved>,
    /// The oldest first.
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Resolved {
    pub by: Profile,
    /// Milliseconds since 1970.
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub id: Uuid,
    pub author: Profile,
    pub text: String,
    pub mentions: Vec<Profile>,
    pub created: i64,
    pub changed: Option<i64>,
}

/// What someone writes.
#[derive(Clone, Debug)]
pub struct Draft {
    pub text: String,
    pub mentions: Vec<UserId>,
}

impl Draft {
    pub fn check(&self) -> Result<(), Refusal> {
        if self.text.trim().is_empty() || self.text.contains('\0') {
            return Err(Refusal::Invalid);
        }
        if self.text.len() > MAX_COMMENT || self.mentions.len() > MAX_MENTIONS {
            return Err(Refusal::TooLarge);
        }
        Ok(())
    }
}

/// Parts have the names that `cybermind-sync` gives them: `topic/SHEET/ID` for
/// topics and shapes, `line/SHEET/KEY` for connectors. Whether the part is
/// there does not matter, because threads outlive it.
pub fn check_part(part: &str) -> Result<(), Refusal> {
    let is_number = |text: &str| text.parse::<u64>().is_ok_and(|n| n.to_string() == text);
    let parts: Vec<&str> = part.split('/').collect();
    match parts[..] {
        ["topic" | "line", sheet, id] if is_number(sheet) && is_number(id) => Ok(()),
        _ => Err(Refusal::Invalid),
    }
}

/// Whether others can be told that someone has selected this part.
pub fn is_selectable(part: &str) -> bool {
    let mut parts = part.split('/');
    let kind = parts.next().unwrap_or_default();
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    part.len() <= 100
        && matches!(kind, "sheet" | "topic" | "line" | "frame")
        && parts.all(is_number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_have_one_name() {
        assert!(check_part("topic/1/18446744073709551615").is_ok());
        assert!(check_part("line/0/7").is_ok());
        for bad in [
            "",
            "topic",
            "topic/1",
            "topic/1/2/3",
            "topic/01/2",
            "topic/+1/2",
            "sheet/1/2",
        ] {
            assert_eq!(check_part(bad), Err(Refusal::Invalid), "{bad}");
        }
    }

    #[test]
    fn only_names_of_parts_are_shown_as_selected() {
        assert!(is_selectable("sheet/1") && is_selectable("frame/1/2"));
        for bad in ["", "Hello", "topic/a", "topic//1", "topic/1/\0"] {
            assert!(!is_selectable(bad), "{bad}");
        }
    }

    #[test]
    fn drafts_have_a_text_and_a_limit() {
        let draft = |text: &str, mentions| Draft {
            text: text.into(),
            mentions: vec![UserId("ann".into()); mentions],
        };
        assert!(draft("Yes", MAX_MENTIONS).check().is_ok());
        assert_eq!(draft(" \n", 0).check(), Err(Refusal::Invalid));
        assert_eq!(draft("a\0", 0).check(), Err(Refusal::Invalid));
        assert_eq!(
            draft("Yes", MAX_MENTIONS + 1).check(),
            Err(Refusal::TooLarge)
        );
        assert_eq!(
            draft(&"a".repeat(MAX_COMMENT + 1), 0).check(),
            Err(Refusal::TooLarge)
        );
    }
}
