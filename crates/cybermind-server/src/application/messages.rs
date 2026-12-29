//! What servers tell each other, and what they tell people with an open map.

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::comment::Thread;
use crate::domain::person::Presence;
use crate::domain::role::Role;

/// What happened to a map. Holds no content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "news", rename_all = "kebab-case")]
pub enum News {
    Changes {
        number: i64,
    },
    /// Someone came, left or selected something.
    People,
    Thread {
        thread: Uuid,
    },
    /// Someone's access is different now.
    Access,
    /// The same, because the map is no longer shared.
    Stopped,
    Deleted,
    /// Something may have been missed. Everyone should connect again.
    Reconnect,
}

/// The answer to someone who opens a map.
#[derive(Debug, Serialize)]
pub struct Welcome {
    pub connection: Uuid,
    pub role: Role,
    pub people: Vec<Presence>,
    /// What the server has.
    #[serde(skip)]
    pub version: Vec<u8>,
    /// What the person lacks.
    #[serde(skip)]
    pub update: Bytes,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Message {
    #[serde(skip)]
    Update(Bytes),
    People {
        /// New ones, and those with another selection.
        here: Vec<Presence>,
        gone: Vec<Uuid>,
    },
    Thread {
        thread: Thread,
    },
    ThreadDeleted {
        id: Uuid,
    },
    #[serde(skip)]
    Closed {
        reason: Reason,
    },
}

/// Why a connection ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Nothing is wrong, the app should connect again.
    Reconnect,
    /// The role is another one. The app should connect again.
    AccessChanged,
    /// The token has ended.
    SignedOut,
    NoAccess,
    /// The owner has stopped sharing.
    Stopped,
    Deleted,
    Unavailable,
}

impl Reason {
    /// The name in the protocol.
    pub fn name(self) -> &'static str {
        match self {
            Reason::Reconnect => "reconnect",
            Reason::AccessChanged => "access-changed",
            Reason::SignedOut => "signed-out",
            Reason::NoAccess => "no-access",
            Reason::Stopped => "stopped",
            Reason::Deleted => "deleted",
            Reason::Unavailable => "unavailable",
        }
    }
}
