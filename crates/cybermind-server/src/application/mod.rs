//! What people can do, and what the server needs for it.

pub mod access;
pub mod comments;
pub mod invitations;
pub mod maps;
pub mod messages;
pub mod ports;
pub mod quotas;
mod room;
pub mod rooms;

use std::sync::Arc;

use crate::domain::MapId;
use crate::domain::person::Person;
use crate::domain::refusal::Refusal;
use crate::domain::role::Role;
use ports::{Identity, Ports};
use quotas::{Held, Quotas, Use};
use rooms::Rooms;

/// All use cases. Every one of them asks first what the person may do.
pub struct Server {
    identity: Arc<dyn Identity>,
    ports: Ports,
    rooms: Arc<Rooms>,
    quotas: Arc<Quotas>,
}

impl Server {
    pub fn new(identity: Arc<dyn Identity>, ports: Ports) -> Server {
        Server {
            identity,
            rooms: Rooms::new(ports.clone()),
            ports,
            quotas: Arc::default(),
        }
    }

    pub fn rooms(&self) -> &Arc<Rooms> {
        &self.rooms
    }

    /// Finds out who sends a request. The only source is the token.
    pub async fn sign_in(&self, token: &str) -> Result<Person, Refusal> {
        let person = self.identity.person(token).await?;
        self.quotas.request(&person.member.user)?;
        Ok(person)
    }

    /// Counts a connection or an upload until the result is dropped.
    pub fn hold(&self, person: &Person, what: Use) -> Result<Held, Refusal> {
        self.quotas.hold(&person.member.user, what)
    }

    /// Whoever may not even see a map gets the same answer as if there were none.
    async fn require(&self, map: MapId, person: &Person, least: Role) -> Result<Role, Refusal> {
        let role = self.ports.role(map, &person.member).await?;
        let role = role.ok_or(Refusal::Unknown)?;
        if role < least {
            return Err(Refusal::NotAllowed);
        }
        Ok(role)
    }
}
