//! Where a topic leads: to a page, another topic or sheet, or an attached file.

use serde::{Deserialize, Serialize};

use crate::blob::Blob;
use crate::model::TopicId;

/// Larger files would make every save and undo step slow.
pub const MAX_ATTACHMENT: usize = 32 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    /// Mostly a web address.
    Address(String),
    /// Another topic of the same sheet.
    Topic {
        topic: TopicId,
    },
    /// Another sheet of the document, by its id.
    Sheet {
        sheet: u64,
    },
    File(Attachment),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub data: Blob,
    /// Link to it in the XMind file it came from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

impl Attachment {
    pub fn new(name: &str, data: Vec<u8>) -> anyhow::Result<Attachment> {
        anyhow::ensure!(
            data.len() <= MAX_ATTACHMENT,
            "attached files can have up to {} MB",
            MAX_ATTACHMENT / 1024 / 1024
        );
        Ok(Attachment {
            name: file_name(name),
            data: data.into(),
            source: String::new(),
        })
    }

    /// Such as `240 KB`.
    pub fn size(&self) -> String {
        match self.data.len() {
            size @ ..1024 => format!("{size} bytes"),
            size @ ..1_048_576 => format!("{} KB", size.div_ceil(1024)),
            size => format!("{:.1} MB", size as f64 / 1_048_576.),
        }
    }
}

/// The last part of a path, without characters that some systems refuse.
/// Names come from other people's files, so they must not lead elsewhere.
pub fn file_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let allowed =
        |c: &char| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|');
    let name: String = name.chars().filter(allowed).take(120).collect();
    let name = name.trim().trim_start_matches('.').trim_end_matches('.');
    if name.is_empty() {
        "file".to_owned()
    } else {
        name.to_owned()
    }
}
