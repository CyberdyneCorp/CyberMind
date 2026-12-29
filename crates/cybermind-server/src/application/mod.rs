//! What people can do, and what the server needs for it.

pub mod access;
mod budget;
pub mod comments;
pub mod invitations;
pub mod maps;
pub mod messages;
pub mod outbox;
pub mod ports;
pub mod quotas;
mod room;
pub mod rooms;

use std::sync::Arc;
use std::time::Duration;

use tokio::time::timeout;

use crate::domain::MapId;
use crate::domain::limits::{Capacity, MAX_ACCESS_TIME};
use crate::domain::person::Person;
use crate::domain::refusal::{Outage, Refusal};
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
    capacity: Capacity,
}

impl Server {
    pub fn new(identity: Arc<dyn Identity>, ports: Ports, capacity: Capacity) -> Server {
        let quotas = Arc::<Quotas>::default();
        Server {
            identity,
            rooms: Rooms::new(ports.clone(), quotas.clone(), capacity),
            ports,
            quotas,
            capacity,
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

    /// How long to wait before the next change of someone who makes much work.
    pub fn rest(&self, person: &Person) -> Duration {
        self.quotas.rest(&person.member.user)
    }

    /// Counts a connection, an upload or a download until the result is dropped.
    pub fn hold(&self, person: &Person, what: Use) -> Result<Held, Refusal> {
        self.quotas.hold(&person.member.user, what)
    }

    /// Does something with the access to a map while nobody else does, on any
    /// server. What someone reads there still holds when they write.
    async fn in_turn<R>(
        &self,
        map: MapId,
        work: impl Future<Output = Result<R, Refusal>>,
    ) -> Result<R, Refusal> {
        let _lock = self.ports.maps.lock_access(map).await?;
        let done = timeout(MAX_ACCESS_TIME, work).await;
        done.unwrap_or_else(|_| Err(Outage::new("access", "it took too long").into()))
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
