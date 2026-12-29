//! Discussing a map.

use serde::Serialize;
use uuid::Uuid;

use super::Server;
use crate::domain::MapId;
use crate::domain::comment::{Comment, Draft, Thread, check_part};
use crate::domain::limits::MAX_COMMENTS;
use crate::domain::person::Person;
use crate::domain::refusal::Refusal;
use crate::domain::role::Role;

#[derive(Serialize)]
pub struct Threads {
    pub threads: Vec<Thread>,
    /// Up to when the person has seen comments, in milliseconds since 1970.
    pub seen: Option<i64>,
}

impl Server {
    pub async fn threads(&self, person: &Person, map: MapId) -> Result<Threads, Refusal> {
        self.require(map, person, Role::Viewer).await?;
        let comments = &self.ports.comments;
        Ok(Threads {
            threads: comments.threads(map).await?,
            seen: comments.seen(map, &person.member.user).await?,
        })
    }

    pub async fn set_seen(&self, person: &Person, map: MapId, until: i64) -> Result<(), Refusal> {
        self.require(map, person, Role::Viewer).await?;
        // PostgreSQL knows no time that is much later than this.
        if !(0..=253_402_300_799_999).contains(&until) {
            return Err(Refusal::Invalid);
        }
        let user = &person.member.user;
        Ok(self.ports.comments.set_seen(map, user, until).await?)
    }

    pub async fn start_thread(
        &self,
        person: &Person,
        map: MapId,
        part: &str,
        draft: &Draft,
    ) -> Result<Thread, Refusal> {
        self.check_draft(person, map, draft).await?;
        check_part(part)?;
        self.check_count(map).await?;
        let author = &person.member.user;
        Ok(self.ports.comments.start(map, part, author, draft).await?)
    }

    pub async fn reply(
        &self,
        person: &Person,
        map: MapId,
        thread: Uuid,
        draft: &Draft,
    ) -> Result<Comment, Refusal> {
        self.check_draft(person, map, draft).await?;
        self.check_count(map).await?;
        let author = &person.member.user;
        let comment = self
            .ports
            .comments
            .reply(map, thread, author, draft)
            .await?;
        comment.ok_or(Refusal::Unknown)
    }

    /// Only for one's own comments.
    pub async fn change_comment(
        &self,
        person: &Person,
        map: MapId,
        comment: Uuid,
        draft: &Draft,
    ) -> Result<(), Refusal> {
        self.check_draft(person, map, draft).await?;
        let author = self.ports.comments.author(map, comment).await?;
        if author.ok_or(Refusal::Unknown)? != person.member.user {
            return Err(Refusal::NotAllowed);
        }
        Ok(self.ports.comments.change(map, comment, draft).await?)
    }

    /// For one's own comments, and for all if one owns the map.
    pub async fn delete_comment(
        &self,
        person: &Person,
        map: MapId,
        comment: Uuid,
    ) -> Result<(), Refusal> {
        let role = self.require(map, person, Role::Commenter).await?;
        let author = self.ports.comments.author(map, comment).await?;
        let is_own = author.ok_or(Refusal::Unknown)? == person.member.user;
        if !is_own && role != Role::Owner {
            return Err(Refusal::NotAllowed);
        }
        Ok(self.ports.comments.delete(map, comment).await?)
    }

    pub async fn resolve(
        &self,
        person: &Person,
        map: MapId,
        thread: Uuid,
        is_resolved: bool,
    ) -> Result<(), Refusal> {
        self.require(map, person, Role::Commenter).await?;
        let by = is_resolved.then_some(&person.member.user);
        let was_there = self.ports.comments.resolve(map, thread, by).await?;
        was_there.then_some(()).ok_or(Refusal::Unknown)
    }

    async fn check_draft(&self, person: &Person, map: MapId, draft: &Draft) -> Result<(), Refusal> {
        self.require(map, person, Role::Commenter).await?;
        draft.check()?;
        if draft.mentions.is_empty() {
            return Ok(());
        }
        let known = self.reachable(map).await?;
        let is_known = draft.mentions.iter().all(|user| known.contains(user));
        is_known.then_some(()).ok_or(Refusal::UnknownPerson)
    }

    async fn check_count(&self, map: MapId) -> Result<(), Refusal> {
        let has_room = self.ports.comments.count(map).await? < MAX_COMMENTS;
        has_room.then_some(()).ok_or(Refusal::TooMany)
    }
}
