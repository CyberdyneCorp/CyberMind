//! What the server needs from elsewhere. An [`Outage`] always means that the
//! question is open, and so the answer is no.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::time::timeout;
use uuid::Uuid;

use crate::domain::MapId;
use crate::domain::comment::{Comment, Draft, Thread};
use crate::domain::invitation::{Address, Invitation, Secret};
use crate::domain::limits::MAX_WAIT;
use crate::domain::person::{
    Grant, Member, OrganizationId, Person, Presence, Profile, Subject, UserId,
};
use crate::domain::refusal::{Outage, Refusal};
use crate::domain::role::Role;

use super::messages::News;

/// Knows who a token was given to.
#[async_trait]
pub trait Identity: Send + Sync {
    async fn person(&self, token: &str) -> Result<Person, Refusal>;
}

/// Knows who may do what. This can be a service of its own, so nothing here is
/// part of a transaction with the maps.
#[async_trait]
pub trait Relations: Send + Sync {
    /// The highest role that someone has themselves or through their
    /// organization.
    async fn role(&self, map: MapId, member: &Member) -> Result<Option<Role>, Outage>;
    async fn is_member(&self, organization: &OrganizationId, user: &UserId)
    -> Result<bool, Outage>;
    async fn grants(&self, map: MapId) -> Result<Vec<Grant>, Outage>;
    /// Makes someone the owner of a new map.
    async fn own(&self, map: MapId, owner: &UserId) -> Result<(), Outage>;
    /// Gives a role instead of an earlier one. Never changes the owner.
    async fn grant(&self, map: MapId, subject: &Subject, role: Role) -> Result<(), Outage>;
    /// Never takes access from the owner.
    async fn withdraw(&self, map: MapId, subject: &Subject) -> Result<(), Outage>;
    /// The owner becomes an editor. Returns false if they are not the owner.
    async fn hand_over(&self, map: MapId, from: &UserId, to: &UserId) -> Result<bool, Outage>;
    /// Withdraws all access but that of the owner.
    async fn withdraw_others(&self, map: MapId) -> Result<(), Outage>;
    async fn forget(&self, map: MapId) -> Result<(), Outage>;
}

/// One change, or all changes up to this number in one.
pub struct Entry {
    pub number: i64,
    pub update: Vec<u8>,
}

/// Keeps maps and their files.
#[async_trait]
pub trait Maps: Send + Sync {
    async fn count(&self, creator: &UserId) -> Result<i64, Outage>;
    async fn create(
        &self,
        map: MapId,
        creator: &UserId,
        state: &[u8],
        clients: &[u64],
    ) -> Result<(), Outage>;
    async fn delete(&self, map: MapId) -> Result<(), Outage>;
    /// All changes after a number. If they are already part of a snapshot, it
    /// comes first. With -1 there is always one, unless there is no such map.
    async fn changes(&self, map: MapId, after: i64) -> Result<Vec<Entry>, Outage>;
    /// Locks a map to add changes. `None` if there is no such map.
    async fn write(&self, map: MapId) -> Result<Option<Box<dyn Log>>, Outage>;

    async fn file(&self, map: MapId, digest: [u8; 32]) -> Result<Option<Vec<u8>>, Outage>;
    /// Bytes of all files of a map, and whether this one is among them.
    async fn files(&self, map: MapId, digest: [u8; 32]) -> Result<(i64, bool), Outage>;
    async fn put_file(&self, map: MapId, digest: [u8; 32], data: &[u8]) -> Result<(), Outage>;

    /// Tells all servers, this one included.
    async fn publish(&self, map: MapId, news: News) -> Result<(), Outage>;
}

/// A map that nobody else can change until [`Log::commit`]. All is undone if
/// this is dropped before.
#[async_trait]
pub trait Log: Send {
    /// The number of the last change.
    fn number(&self) -> i64;
    async fn changes(&mut self, after: i64) -> Result<Vec<Entry>, Outage>;
    /// Who a client id belongs to.
    async fn author(&mut self, client: u64) -> Result<Option<UserId>, Outage>;
    /// Returns the number of the change. It is written with [`Log::commit`].
    fn append(&mut self, update: Bytes, user: &UserId, clients: &[u64]) -> i64;
    /// Whether there should be a new snapshot.
    fn is_long(&self) -> bool;
    async fn compact(&mut self, state: &[u8]) -> Result<(), Outage>;
    /// Then tells all servers if something was added.
    async fn commit(self: Box<Self>) -> Result<(), Outage>;
}

/// Keeps what is known of people, and who has a map open.
#[async_trait]
pub trait People: Send + Sync {
    /// Remembers name and organization from the token.
    async fn remember(&self, person: &Person) -> Result<(), Outage>;
    /// In the same order.
    async fn profiles(&self, users: &[UserId]) -> Result<Vec<Profile>, Outage>;
    async fn visit(&self, map: MapId, user: &UserId) -> Result<(), Outage>;
    /// Everyone who ever opened the map.
    async fn visitors(&self, map: MapId) -> Result<Vec<UserId>, Outage>;

    /// Adds a connection, or changes its selection.
    async fn show(&self, map: MapId, presence: &Presence) -> Result<(), Outage>;
    async fn leave(&self, map: MapId, connections: &[Uuid]) -> Result<(), Outage>;
    /// Says that these connections are still there, and removes those of which
    /// nobody has said so for a while.
    async fn stay(&self, map: MapId, connections: &[Uuid]) -> Result<(), Outage>;
    async fn present(&self, map: MapId) -> Result<Vec<Presence>, Outage>;
}

#[async_trait]
pub trait Invitations: Send + Sync {
    /// `None` if there are too many.
    async fn invite(
        &self,
        map: MapId,
        address: &Address,
        role: Role,
        secret: &Secret,
    ) -> Result<Option<Invitation>, Outage>;
    async fn open(&self, map: MapId) -> Result<Vec<Invitation>, Outage>;
    /// Returns whether it was there.
    async fn withdraw(&self, map: MapId, id: Uuid) -> Result<bool, Outage>;
    async fn withdraw_all(&self, map: MapId) -> Result<(), Outage>;
    /// From now on only this person can accept it.
    async fn claim(
        &self,
        secret: &Secret,
        address: &Address,
        user: &UserId,
    ) -> Result<Result<Claim, Unusable>, Outage>;
    /// Removes it. Returns false if someone withdrew it meanwhile.
    async fn finish(&self, id: Uuid) -> Result<bool, Outage>;
}

pub struct Claim {
    pub id: Uuid,
    pub map: MapId,
    pub role: Role,
}

/// Why an invitation cannot be accepted. This is only for the log.
pub struct Unusable {
    pub id: Option<Uuid>,
    pub reason: &'static str,
}

/// Keeps comments, and tells all servers of every change.
#[async_trait]
pub trait Comments: Send + Sync {
    async fn threads(&self, map: MapId) -> Result<Vec<Thread>, Outage>;
    async fn thread(&self, map: MapId, thread: Uuid) -> Result<Option<Thread>, Outage>;
    async fn count(&self, map: MapId) -> Result<i64, Outage>;
    async fn start(
        &self,
        map: MapId,
        part: &str,
        author: &UserId,
        draft: &Draft,
    ) -> Result<Thread, Outage>;
    /// `None` if there is no such thread.
    async fn reply(
        &self,
        map: MapId,
        thread: Uuid,
        author: &UserId,
        draft: &Draft,
    ) -> Result<Option<Comment>, Outage>;
    async fn author(&self, map: MapId, comment: Uuid) -> Result<Option<UserId>, Outage>;
    async fn change(&self, map: MapId, comment: Uuid, draft: &Draft) -> Result<(), Outage>;
    /// The thread goes with its last comment.
    async fn delete(&self, map: MapId, comment: Uuid) -> Result<(), Outage>;
    /// Resolves or, without a person, opens again. Returns whether there is
    /// such a thread.
    async fn resolve(&self, map: MapId, thread: Uuid, by: Option<&UserId>) -> Result<bool, Outage>;
    /// Up to when someone has seen the comments, in milliseconds since 1970.
    async fn seen(&self, map: MapId, user: &UserId) -> Result<Option<i64>, Outage>;
    async fn set_seen(&self, map: MapId, user: &UserId, until: i64) -> Result<(), Outage>;
}

#[derive(Clone)]
pub struct Ports {
    pub relations: Arc<dyn Relations>,
    pub maps: Arc<dyn Maps>,
    pub people: Arc<dyn People>,
    pub invitations: Arc<dyn Invitations>,
    pub comments: Arc<dyn Comments>,
}

impl Ports {
    /// What someone may do, or an outage if that takes too long.
    pub async fn role(&self, map: MapId, member: &Member) -> Result<Option<Role>, Outage> {
        let role = timeout(MAX_WAIT, self.relations.role(map, member));
        role.await
            .unwrap_or_else(|_| Err(Outage::new("relations", "no answer in time")))
    }
}
