//! The app's side of maps that several people edit at once.
//!
//! - [`Live`] is one person's copy of a shared map. It decides what to tell the
//!   server and what to make of its answers, and knows nothing of networks, so
//!   tests can put any order of events to it.
//! - [`connect`] carries that to the server and back.
//! - [`Api`] has the requests for sharing and access.
//!
//! The protocol is described in `crates/cybermind-server/PROTOCOL.md`.

mod api;
mod connection;
mod live;
mod messages;
mod shelf;

pub use api::{Access, Account, Api, Grant, Invitation, OrganizationGrant, Problem};
pub use connection::connect;
pub use live::{Kept, Link, Live, Over};
pub use messages::{Heard, Presence, Role, Say, Welcome, topic_name, topic_of};
