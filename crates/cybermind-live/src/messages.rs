//! What the app and the server tell each other.

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use cybermind_core::{Blob, TopicId};
use cybermind_sync::Digest;
use serde::{Deserialize, Serialize};

/// What someone may do. Everyone may do what those before them may.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Viewer,
    Commenter,
    Editor,
    Owner,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Viewer => "Can view",
            Role::Commenter => "Can comment",
            Role::Editor => "Can edit",
            Role::Owner => "Owner",
        }
    }
}

/// Someone who has the map open. A person with two windows is there twice.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Presence {
    pub connection: String,
    pub user: String,
    pub name: String,
    #[serde(default)]
    pub selection: Vec<String>,
}

/// How a topic or shape is called in selections.
pub fn topic_name(sheet: u64, topic: TopicId) -> String {
    format!("topic/{sheet}/{}", topic.0)
}

/// The topic with this name, if it is on the sheet.
pub fn topic_of(name: &str, sheet: u64) -> Option<TopicId> {
    let name = name.strip_prefix("topic/")?;
    let (on, topic) = name.split_once('/')?;
    (on.parse() == Ok(sheet)).then_some(())?;
    topic.parse().ok().map(TopicId)
}

/// The first message of the server.
#[derive(Clone, Debug, Deserialize)]
pub struct Welcome {
    pub connection: String,
    pub role: Role,
    pub people: Vec<Presence>,
    /// What the server has.
    #[serde(with = "bytes")]
    pub version: Vec<u8>,
    /// The version of the document format that it can read.
    pub format: u32,
}

/// What the app tells the server.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Change {
        number: u32,
        update: Vec<u8>,
        /// These must be there before the change that uses them.
        files: Vec<(Digest, Blob)>,
    },
    Select(Vec<String>),
    /// Asks for a picture or file.
    Fetch(Digest),
}

/// What the app hears.
#[derive(Clone, Debug)]
pub enum Heard {
    Welcome(Welcome),
    Update(Vec<u8>),
    Confirmed(u32),
    /// A change builds on others that the server lacks.
    Missing {
        number: u32,
        version: Vec<u8>,
    },
    /// The server will never take a change.
    Refused {
        number: u32,
        reason: String,
    },
    People {
        here: Vec<Presence>,
        gone: Vec<String>,
    },
    /// The connection works.
    Alive,
    Uploaded(Digest),
    File(Digest, Blob),
    NoFile(Digest),
    /// The connection is over, with the reason of the server if it gave one.
    Closed(Option<String>),
}

/// Text messages of the server, as they arrive.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Message {
    Welcome(Welcome),
    Confirmed {
        number: u32,
    },
    Missing {
        number: u32,
        #[serde(with = "bytes")]
        version: Vec<u8>,
    },
    Refused {
        number: u32,
        reason: String,
    },
    People {
        here: Vec<Presence>,
        gone: Vec<String>,
    },
    Closed {
        reason: String,
    },
    /// Also what only newer apps know.
    #[serde(other)]
    Other,
}

/// `None` for something that is no message at all.
pub(crate) fn read(text: &str) -> Option<Heard> {
    Some(match serde_json::from_str(text).ok()? {
        Message::Welcome(welcome) => Heard::Welcome(welcome),
        Message::Confirmed { number } => Heard::Confirmed(number),
        Message::Missing { number, version } => Heard::Missing { number, version },
        Message::Refused { number, reason } => Heard::Refused { number, reason },
        Message::People { here, gone } => Heard::People { here, gone },
        Message::Closed { reason } => Heard::Closed(Some(reason)),
        Message::Other => Heard::Alive,
    })
}

pub(crate) fn hello(version: Option<&[u8]>) -> String {
    let version = version.map(|version| BASE64_STANDARD.encode(version));
    serde_json::json!({ "type": "hello", "version": version }).to_string()
}

pub(crate) fn select(parts: &[String]) -> String {
    serde_json::json!({ "type": "select", "parts": parts }).to_string()
}

/// Bytes as Base64.
pub(crate) mod bytes {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&BASE64_STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        BASE64_STANDARD.decode(text).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_messages_and_fields_are_ignored() {
        assert!(matches!(read(r#"{"type":"alive"}"#), Some(Heard::Alive)));
        assert!(matches!(
            read(r#"{"type":"fireworks"}"#),
            Some(Heard::Alive)
        ));
        let known = read(r#"{"type":"confirmed","number":7,"mood":"good"}"#);
        assert!(matches!(known, Some(Heard::Confirmed(7))));
        assert!(read("nonsense").is_none());
    }

    #[test]
    fn names_of_topics_belong_to_a_sheet() {
        let name = topic_name(3, TopicId(9));
        assert_eq!(topic_of(&name, 3), Some(TopicId(9)));
        assert_eq!(topic_of(&name, 4), None);
        for other in ["line/3/9", "topic/3", "topic/3/x", ""] {
            assert_eq!(topic_of(other, 3), None, "{other}");
        }
    }
}
