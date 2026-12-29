//! What an imported file said about a sheet, topic or line, including the
//! parts CyberMind does not understand. The XMind writer starts from it, so
//! those parts are still there when the map goes back to XMind.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::blob::Blob;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Original {
    /// The XMind JSON, without what the document models as separate things:
    /// subtopics, boundaries, summaries and relationships.
    pub json: Map<String, Value>,
    /// Attached files that `json` refers to, by their path in the archive.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, Blob>,
}
