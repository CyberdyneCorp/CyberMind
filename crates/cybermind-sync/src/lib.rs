//! Merges what several people do to one document at the same time.
//!
//! [`Shared`] is one person's copy. It keeps the document in a CRDT (`yrs`) as
//! small fields, so that everyone gets the same document whatever the order in
//! which changes arrive. This crate knows nothing of servers and networks: it
//! makes and takes updates, which are plain bytes.
//!
//! - `item.rs`, `parts.rs`: which parts of a document merge on their own.
//! - `write.rs`: from a change of the document to changes of fields.
//! - `read.rs`, `tree.rs`: from fields to a document that is always valid.
//! - `undo.rs`: takes back one's own changes.
//! - `files.rs`: pictures and attached files, which stay outside.
//! - `guard.rs`: refuses updates that no CyberMind app makes.

mod files;
mod guard;
mod item;
mod order;
mod parts;
mod read;
mod shared;
mod tree;
mod undo;
mod write;

pub use files::{Digest, Files, contents};
pub use shared::{MAX_STATE, MAX_UPDATE, Received, Relayed, Shared, TooLarge, merge};
