//! Access for people outside of the owner's organization.

use uuid::Uuid;

use super::Server;
use super::messages::News;
use super::ports::Unusable;
use crate::domain::MapId;
use crate::domain::invitation::{Address, Invitation, Secret};
use crate::domain::limits::MAX_GRANTS;
use crate::domain::person::{Person, Subject};
use crate::domain::refusal::Refusal;
use crate::domain::role::Role;

impl Server {
    /// Returns the invitation and the secret for the link, which nobody can ask
    /// for again. Says nothing about whether the address has an account.
    pub async fn invite(
        &self,
        person: &Person,
        map: MapId,
        address: &str,
        role: Role,
    ) -> Result<(Invitation, Secret), Refusal> {
        self.require(map, person, Role::Owner).await?;
        if role == Role::Owner {
            return Err(Refusal::NotAllowed);
        }
        let address = Address::parse(address)?;
        if self.ports.relations.grants(map).await?.len() >= MAX_GRANTS {
            return Err(Refusal::TooMany);
        }
        let secret = Secret::random()?;
        let invitations = &self.ports.invitations;
        let invitation = invitations.invite(map, &address, role, &secret).await?;
        Ok((invitation.ok_or(Refusal::TooMany)?, secret))
    }

    pub async fn withdraw_invitation(
        &self,
        person: &Person,
        map: MapId,
        id: Uuid,
    ) -> Result<(), Refusal> {
        self.require(map, person, Role::Owner).await?;
        let was_there = self.ports.invitations.withdraw(map, id).await?;
        was_there.then_some(()).ok_or(Refusal::Unknown)
    }

    /// Whatever is wrong with an invitation, the answer is the same.
    pub async fn accept(&self, person: &Person, secret: &str) -> Result<(MapId, Role), Refusal> {
        let address = person.address.as_deref();
        let address = Address::parse(address.ok_or(Refusal::AddressNotVerified)?)?;
        let secret = Secret::parse(secret).ok_or(Refusal::InvitationUnusable)?;
        let user = &person.member.user;
        let claim = self
            .ports
            .invitations
            .claim(&secret, &address, user)
            .await?;
        let claim = claim.map_err(|Unusable { id, reason }| {
            let invitation = id.map(|id| id.to_string());
            tracing::info!(invitation, reason, "an invitation was refused");
            Refusal::InvitationUnusable
        })?;
        self.ports.people.remember(person).await?;

        let relations = &self.ports.relations;
        let subject = Subject::User(user.clone());
        let grants = relations.grants(claim.map).await?.into_iter();
        let own = grants.filter(|grant| grant.subject == subject);
        let own = own.map(|grant| grant.role).next();
        let earlier = self.ports.role(claim.map, &person.member).await?;
        // An invitation never takes away what someone has.
        let is_more = earlier.is_none_or(|earlier| earlier < claim.role);
        if is_more {
            relations.grant(claim.map, &subject, claim.role).await?;
        }
        // If the owner withdrew it in this moment, that counts.
        if !self.ports.invitations.finish(claim.id).await? {
            match own {
                Some(role) => relations.grant(claim.map, &subject, role).await?,
                None => relations.withdraw(claim.map, &subject).await?,
            }
            return Err(Refusal::InvitationUnusable);
        }
        self.ports.maps.publish(claim.map, News::Access).await?;
        let role = earlier.map_or(claim.role, |earlier| earlier.max(claim.role));
        Ok((claim.map, role))
    }
}
