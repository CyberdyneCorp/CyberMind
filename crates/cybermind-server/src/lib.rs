//! Lets several people work on one map.
//!
//! - `domain`: people, roles, invitations, comments and limits.
//! - `application`: what people can do, and the ports to all that is outside.
//!   `room.rs` merges the changes to one open map.
//! - `adapters`: HTTP, PostgreSQL, OpenID Connect, settings and the log.
//!
//! `PROTOCOL.md` describes what the app sends and gets.

pub mod adapters;
pub mod application;
pub mod domain;

use std::sync::Arc;

use adapters::postgres::{Postgres, listen};
use application::Server;
use application::ports::{Identity, Ports, Relations};
use domain::limits::Capacity;
use domain::refusal::Outage;

/// Puts a server together that keeps everything in `database`.
pub async fn assemble(
    database: &Postgres,
    identity: Arc<dyn Identity>,
    relations: Arc<dyn Relations>,
    capacity: Capacity,
) -> Result<Arc<Server>, Outage> {
    let store = Arc::new(database.clone());
    let ports = Ports {
        relations,
        maps: store.clone(),
        people: store.clone(),
        invitations: store.clone(),
        comments: store,
    };
    let server = Arc::new(Server::new(identity, ports, capacity));
    listen(database, Arc::downgrade(server.rooms())).await?;
    Ok(server)
}
