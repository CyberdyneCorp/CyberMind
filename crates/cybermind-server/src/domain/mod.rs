//! What the server knows of people, maps and comments, without databases and
//! networks.

pub mod comment;
pub mod invitation;
pub mod limits;
pub mod person;
pub mod refusal;
pub mod role;

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A shared map. The id is random and never used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MapId(pub Uuid);

impl MapId {
    pub fn random() -> MapId {
        MapId(Uuid::new_v4())
    }
}

impl fmt::Display for MapId {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}
