//! Sharing, opening, changing and deleting maps, and their files.

use std::time::SystemTime;

use bytes::Bytes;
use cybermind_sync::Shared;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc::{Receiver, channel};
use uuid::Uuid;

use super::messages::{Message, News, Welcome};
use super::room::{Change, Command, Visitor, no_files, refusal_of};
use super::{Server, rooms::Rooms};
use crate::domain::MapId;
use crate::domain::comment::is_selectable;
use crate::domain::limits::{MAX_AUTHORS, MAX_FILES, MAX_MAPS_PER_PERSON, MAX_SELECTION};
use crate::domain::person::Person;
use crate::domain::refusal::{Outage, Refusal};
use crate::domain::role::Role;

/// Messages that wait for a slow connection before it is dropped.
const OUTBOX: usize = 512;

impl Server {
    /// Begins to share a map. Only its owner has access at first.
    pub async fn share(&self, person: &Person, state: Bytes) -> Result<MapId, Refusal> {
        let owner = &person.member.user;
        if self.ports.maps.count(owner).await? >= MAX_MAPS_PER_PERSON {
            return Err(Refusal::TooMany);
        }
        let check = tokio::task::spawn_blocking(move || check_state(&state));
        let gone = |_| Outage::new("map check", "it did not finish");
        let (state, clients) = check.await.map_err(gone)??;
        let map = MapId::random();
        self.ports.people.remember(person).await?;
        self.ports.maps.create(map, owner, &state, &clients).await?;
        if let Err(outage) = self.ports.relations.own(map, owner).await {
            // Without an owner nobody could delete it. The outage is told anyway.
            let _ = self.ports.maps.delete(map).await;
            return Err(outage.into());
        }
        Ok(map)
    }

    /// Ends all access but that of the owner, whose app can then save the last
    /// state and delete the map.
    pub async fn stop_sharing(&self, person: &Person, map: MapId) -> Result<(), Refusal> {
        self.require(map, person, Role::Owner).await?;
        self.ports.invitations.withdraw_all(map).await?;
        self.ports.relations.withdraw_others(map).await?;
        self.ports.maps.publish(map, News::Stopped).await?;
        Ok(())
    }

    /// Can be repeated if it was not finished, because the owner is forgotten
    /// last.
    pub async fn delete_map(&self, person: &Person, map: MapId) -> Result<(), Refusal> {
        self.require(map, person, Role::Owner).await?;
        self.ports.maps.delete(map).await?;
        self.ports.maps.publish(map, News::Deleted).await?;
        self.ports.relations.forget(map).await?;
        Ok(())
    }

    /// Opens a map. `version` says what the app has already.
    pub async fn open(
        &self,
        person: Person,
        map: MapId,
        version: Option<Vec<u8>>,
    ) -> Result<(Visit, Welcome), Refusal> {
        let role = self.require(map, &person, Role::Viewer).await?;
        self.ports.people.remember(&person).await?;
        let connection = Uuid::new_v4();
        let (outbox, inbox) = channel(OUTBOX);
        let visit = Visit {
            rooms: self.rooms.clone(),
            map,
            connection,
            person: person.clone(),
            inbox,
        };
        let visitor = Visitor {
            connection,
            person,
            role,
            outbox,
        };
        let join = |reply| Command::Join {
            visitor,
            version,
            reply,
        };
        let welcome = self.rooms.ask(map, join).await?;
        Ok((visit, welcome))
    }

    /// Changes a map without a connection to it, for changes that are too large
    /// for one.
    pub async fn change(&self, person: &Person, map: MapId, update: Bytes) -> Result<(), Refusal> {
        self.require(map, person, Role::Editor).await?;
        send_change(&self.rooms, map, None, person, update).await
    }

    /// Must be asked before an upload is read.
    pub async fn may_edit(&self, person: &Person, map: MapId) -> Result<(), Refusal> {
        self.require(map, person, Role::Editor).await.map(drop)
    }

    pub async fn put_file(
        &self,
        person: &Person,
        map: MapId,
        digest: [u8; 32],
        data: Bytes,
    ) -> Result<(), Refusal> {
        self.require(map, person, Role::Editor).await?;
        let size = data.len();
        let hash = tokio::task::spawn_blocking(move || (Sha256::digest(&data), data));
        let gone = |_| Outage::new("file check", "it did not finish");
        let (hash, data) = hash.await.map_err(gone)?;
        if hash[..] != digest {
            return Err(Refusal::Invalid);
        }
        let (stored, is_there) = self.ports.maps.files(map, digest).await?;
        if is_there {
            return Ok(());
        }
        if stored as usize + size > MAX_FILES {
            return Err(Refusal::TooLarge);
        }
        Ok(self.ports.maps.put_file(map, digest, &data).await?)
    }

    pub async fn file(
        &self,
        person: &Person,
        map: MapId,
        digest: [u8; 32],
    ) -> Result<Vec<u8>, Refusal> {
        self.require(map, person, Role::Viewer).await?;
        let file = self.ports.maps.file(map, digest).await?;
        file.ok_or(Refusal::Unknown)
    }
}

/// Reads a map that someone wants to share. Returns it with its client ids.
fn check_state(state: &[u8]) -> Result<(Vec<u8>, Vec<u64>), Refusal> {
    let shared = Shared::open(state, no_files()).map_err(|error| refusal_of(&error))?;
    let clients = Shared::authors_of(state).map_err(|_| Refusal::Invalid)?;
    if clients.len() > MAX_AUTHORS {
        return Err(Refusal::Invalid);
    }
    Ok((shared.state(), clients.into_iter().collect()))
}

async fn send_change(
    rooms: &Rooms,
    map: MapId,
    connection: Option<Uuid>,
    person: &Person,
    update: Bytes,
) -> Result<(), Refusal> {
    if person.expires <= SystemTime::now() {
        return Err(Refusal::SignedOut);
    }
    let member = person.member.clone();
    let change = |reply| {
        Command::Change(Change {
            connection,
            member,
            update,
            reply,
        })
    };
    rooms.ask(map, change).await
}

/// An open map. It is left when this is dropped.
pub struct Visit {
    rooms: std::sync::Arc<Rooms>,
    map: MapId,
    connection: Uuid,
    person: Person,
    inbox: Receiver<Message>,
}

impl Visit {
    /// What others do. `None` if the connection was too slow.
    pub async fn next(&mut self) -> Option<Message> {
        self.inbox.recv().await
    }

    /// Returns once the change is stored.
    pub async fn change(&self, update: Bytes) -> Result<(), Refusal> {
        let connection = Some(self.connection);
        send_change(&self.rooms, self.map, connection, &self.person, update).await
    }

    pub fn select(&self, selection: Vec<String>) -> Result<(), Refusal> {
        if selection.len() > MAX_SELECTION || !selection.iter().all(|part| is_selectable(part)) {
            return Err(Refusal::Invalid);
        }
        let connection = self.connection;
        let select = Command::Select {
            connection,
            selection,
        };
        self.rooms.tell_room(self.map, select);
        Ok(())
    }

    /// Goes on with a new token of the same person.
    pub fn renew(&mut self, person: Person) -> Result<(), Refusal> {
        if person.member.user != self.person.member.user {
            return Err(Refusal::NotAllowed);
        }
        self.person = person.clone();
        let connection = self.connection;
        let renew = Command::Renew { connection, person };
        self.rooms.tell_room(self.map, renew);
        Ok(())
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        let connection = self.connection;
        let leave = Command::Leave { connection };
        self.rooms.tell_room(self.map, leave);
    }
}
