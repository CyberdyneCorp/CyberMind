//! Access for people outside of the owner's organization.

use uuid::Uuid;

use super::Server;
use super::messages::News;
use super::ports::{Claim, Unusable};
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
        self.in_turn(map, async {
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
        })
        .await
    }

    pub async fn withdraw_invitation(
        &self,
        person: &Person,
        map: MapId,
        id: Uuid,
    ) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            let was_there = self.ports.invitations.withdraw(map, id).await?;
            was_there.then_some(()).ok_or(Refusal::Unknown)
        })
        .await
    }

    /// Whatever is wrong with an invitation, the answer is the same.
    pub async fn accept(&self, person: &Person, secret: &str) -> Result<(MapId, Role), Refusal> {
        let address = person.address.as_deref();
        let address = Address::parse(address.ok_or(Refusal::AddressNotVerified)?)?;
        let secret = Secret::parse(secret).ok_or(Refusal::InvitationUnusable)?;
        let map = self.claim(person, &secret, &address).await?.map;
        self.ports.people.remember(person).await?;
        self.in_turn(map, async {
            // It may have been accepted or withdrawn before it was their turn.
            let claim = self.claim(person, &secret, &address).await?;
            let earlier = self.ports.role(map, &person.member).await?;
            // An invitation never takes away what someone has.
            if earlier.is_none_or(|earlier| earlier < claim.role) {
                let subject = Subject::User(person.member.user.clone());
                let relations = &self.ports.relations;
                relations.grant(map, &subject, claim.role).await?;
            }
            // This comes last, so that they can try again if anything fails.
            self.ports.invitations.finish(claim.id).await?;
            self.ports.maps.publish(map, News::Access).await?;
            Ok((map, earlier.unwrap_or(claim.role).max(claim.role)))
        })
        .await
    }

    async fn claim(
        &self,
        person: &Person,
        secret: &Secret,
        address: &Address,
    ) -> Result<Claim, Refusal> {
        let invitations = &self.ports.invitations;
        let claim = invitations.claim(secret, address, &person.member.user);
        claim.await?.map_err(|Unusable { id, reason }| {
            let invitation = id.map(|id| id.to_string());
            tracing::info!(invitation, reason, "an invitation was refused");
            Refusal::InvitationUnusable
        })
    }
}
