//! Sharing, opening, changing and deleting maps, and their files.

use std::sync::Arc;
use std::time::SystemTime;

use bytes::Bytes;
use cybermind_sync::Shared;
use sha2::{Digest, Sha256};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::messages::{Message, News, Welcome};
use super::outbox::{Closing, Inbox, outbox};
use super::ports::Maps;
use super::room::{Change, Command, Visitor, no_files, refusal_of};
use super::{Server, rooms::Rooms};
use crate::domain::MapId;
use crate::domain::comment::is_selectable;
use crate::domain::limits::{MAX_AUTHORS, MAX_SELECTION, MAX_WAIT};
use crate::domain::person::{Person, UserId};
use crate::domain::refusal::{Outage, Refusal};
use crate::domain::role::Role;

impl Server {
    /// Begins to share a map. Only its owner has access at first.
    pub async fn share(&self, person: &Person, state: Bytes) -> Result<MapId, Refusal> {
        for map in self.ports.maps.abandoned().await? {
            self.discard(map).await?;
        }
        let check = tokio::task::spawn_blocking(move || check_state(&state));
        let gone = |_| Outage::new("map check", "it did not finish");
        let (state, clients) = check.await.map_err(gone)??;
        let map = MapId::random();
        self.ports.people.remember(person).await?;
        let owner = &person.member.user;
        let storage = self.capacity.storage_per_person;
        let maps = &self.ports.maps;
        maps.create(map, owner, &state, &clients, storage).await?;
        if let Err(outage) = self.settle(map, owner).await {
            // If this fails too, the map is found among the abandoned ones.
            let _ = self.discard(map).await;
            return Err(outage.into());
        }
        Ok(map)
    }

    async fn settle(&self, map: MapId, owner: &UserId) -> Result<(), Outage> {
        self.ports.own(map, owner).await?;
        self.ports.maps.set_ready(map).await
    }

    /// Removes a map that never got an owner, so that nobody could delete it.
    async fn discard(&self, map: MapId) -> Result<(), Outage> {
        self.ports.maps.delete(map).await?;
        // The id is never used again, so what may be left there does no harm.
        let _ = timeout(MAX_WAIT, self.ports.relations.forget(map)).await;
        Ok(())
    }

    /// Ends all access but that of the owner, whose app can then save the last
    /// state and delete the map.
    pub async fn stop_sharing(&self, person: &Person, map: MapId) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            self.ports.invitations.withdraw_all(map).await?;
            self.ports.relations.withdraw_others(map).await?;
            Ok(self.ports.maps.publish(map, News::Stopped).await?)
        })
        .await
    }

    /// Can be repeated if it was not finished, because the owner is forgotten
    /// last.
    pub async fn delete_map(&self, person: &Person, map: MapId) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            self.ports.maps.delete(map).await?;
            Ok(self.ports.relations.forget(map).await?)
        })
        .await
    }

    /// Opens a map. `version` says what the app has already. The connection must
    /// end when `Closing` says so, whatever it is doing.
    pub async fn open(
        &self,
        person: Person,
        map: MapId,
        version: Option<Vec<u8>>,
    ) -> Result<(Visit, Welcome, Closing), Refusal> {
        let role = self.require(map, &person, Role::Viewer).await?;
        self.ports.people.remember(&person).await?;
        let connection = Uuid::new_v4();
        let (outbox, inbox, closing) = outbox();
        let user = person.member.user.clone();
        sleep(self.quotas.rest(&user)).await;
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
            selection: Vec::new(),
            outbox,
        };
        let join = |reply| Command::Join {
            visitor,
            version,
            reply,
        };
        let welcome = self.rooms.ask(map, &user, join).await?;
        Ok((visit, welcome, closing))
    }

    /// Changes a map without a connection to it, for changes that are too large
    /// for one.
    pub async fn change(&self, person: &Person, map: MapId, update: Bytes) -> Result<(), Refusal> {
        self.require(map, person, Role::Editor).await?;
        // Nothing to do, so the map need not be opened for it.
        if Shared::is_empty(&update).map_err(|_| Refusal::Invalid)? {
            return Ok(());
        }
        sleep(self.rest(person)).await;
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
        let hash = tokio::task::spawn_blocking(move || (Sha256::digest(&data), data));
        let gone = |_| Outage::new("file check", "it did not finish");
        let (hash, data) = hash.await.map_err(gone)?;
        if hash[..] != digest {
            return Err(Refusal::Invalid);
        }
        let storage = self.capacity.storage_per_person;
        let maps = &self.ports.maps;
        maps.put_file(map, digest, &data, storage).await
    }

    pub async fn file(
        &self,
        person: &Person,
        map: MapId,
        digest: [u8; 32],
    ) -> Result<StoredFile, Refusal> {
        self.require(map, person, Role::Viewer).await?;
        let maps = self.ports.maps.clone();
        let size = maps.file_size(map, digest).await?;
        Ok(StoredFile {
            size: size.ok_or(Refusal::Unknown)? as usize,
            maps,
            map,
            digest,
        })
    }
}

/// A file that is read bit by bit, because many people may do so slowly.
pub struct StoredFile {
    pub size: usize,
    maps: Arc<dyn Maps>,
    map: MapId,
    digest: [u8; 32],
}

impl StoredFile {
    /// What comes after the first `start` bytes, or some of it.
    pub async fn piece(&self, start: usize) -> Result<Bytes, Outage> {
        let piece = self.maps.file_piece(self.map, self.digest, start).await?;
        let piece = piece.filter(|piece| !piece.is_empty());
        let gone = || Outage::new("file", "it was deleted");
        piece.map(Bytes::from).ok_or_else(gone)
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
    rooms.ask(map, &person.member.user, change).await
}

/// An open map. It is left when this is dropped.
pub struct Visit {
    rooms: Arc<Rooms>,
    map: MapId,
    connection: Uuid,
    person: Person,
    inbox: Inbox,
}

impl Visit {
    /// What others do. That the connection is over is told by [`Closing`].
    pub async fn next(&mut self) -> Message {
        self.inbox.next().await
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
