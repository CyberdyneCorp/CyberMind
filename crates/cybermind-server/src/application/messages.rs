//! What servers tell each other, and what they tell people with an open map.

use std::sync::Arc;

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
    /// A thread is new or different, and so is this one of its comments, if any.
    Thread {
        thread: Uuid,
        comment: Option<Uuid>,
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

/// What someone with an open map hears. All visitors share the contents.
#[derive(Clone, Debug)]
pub enum Message {
    Update(Bytes),
    /// An [`Event`] as JSON.
    Text(Arc<str>),
}

impl Message {
    pub fn size(&self) -> usize {
        match self {
            Message::Update(update) => update.len(),
            Message::Text(text) => text.len(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Event {
    People {
        /// New ones, and those with another selection.
        here: Vec<Presence>,
        gone: Vec<Uuid>,
    },
    Thread {
        /// Has only a comment that is new or different, because a thread can be
        /// long and others hear of every reply.
        thread: Thread,
        /// Comments that were deleted.
        gone: Vec<Uuid>,
    },
    ThreadDeleted {
        id: Uuid,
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
