//! Who may see and change a map.

use serde::Serialize;

use super::Server;
use super::messages::News;
use crate::domain::MapId;
use crate::domain::invitation::Invitation;
use crate::domain::limits::MAX_GRANTS;
use crate::domain::person::{Grant, OrganizationId, Person, Profile, Subject, UserId};
use crate::domain::refusal::{Outage, Refusal};
use crate::domain::role::Role;

/// What the owner sees.
#[derive(Serialize)]
pub struct Access {
    pub people: Vec<PersonAccess>,
    pub organizations: Vec<OrganizationAccess>,
    pub invitations: Vec<Invitation>,
}

#[derive(Serialize)]
pub struct PersonAccess {
    #[serde(flatten)]
    pub person: Profile,
    pub role: Role,
}

#[derive(Serialize)]
pub struct OrganizationAccess {
    pub organization: OrganizationId,
    pub role: Role,
}

impl Server {
    pub async fn access(&self, person: &Person, map: MapId) -> Result<Access, Refusal> {
        self.require(map, person, Role::Owner).await?;
        let (mut users, mut roles, mut organizations) = (Vec::new(), Vec::new(), Vec::new());
        for Grant { subject, role } in self.ports.relations.grants(map).await? {
            match subject {
                Subject::User(user) => {
                    users.push(user);
                    roles.push(role);
                }
                Subject::Organization(organization) => {
                    organizations.push(OrganizationAccess { organization, role });
                }
            }
        }
        let profiles = self.ports.people.profiles(&users).await?.into_iter();
        let people = profiles.zip(roles);
        Ok(Access {
            people: people
                .map(|(person, role)| PersonAccess { person, role })
                .collect(),
            organizations,
            invitations: self.ports.invitations.open(map).await?,
        })
    }

    /// Gives access, or another role to someone who has it. Other people than
    /// members of the owner's organization need an invitation first.
    pub async fn grant(
        &self,
        person: &Person,
        map: MapId,
        subject: Subject,
        role: Role,
    ) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            if role == Role::Owner {
                return Err(Refusal::NotAllowed);
            }
            let grants = self.ports.relations.grants(map).await?;
            let earlier = grants.iter().find(|grant| grant.subject == subject);
            if earlier.is_some_and(|grant| grant.role == Role::Owner) {
                // There must be an owner, so they can only hand the map over.
                return Err(Refusal::NotAllowed);
            }
            if earlier.is_none() {
                if grants.len() >= MAX_GRANTS {
                    return Err(Refusal::TooMany);
                }
                self.check_colleague(person, &subject).await?;
            }
            self.ports.relations.grant(map, &subject, role).await?;
            Ok(self.ports.maps.publish(map, News::Access).await?)
        })
        .await
    }

    async fn check_colleague(&self, owner: &Person, subject: &Subject) -> Result<(), Refusal> {
        let own = owner.member.organization.as_ref();
        let own = own.ok_or(Refusal::UnknownPerson)?;
        let is_own = match subject {
            Subject::Organization(organization) => organization == own,
            Subject::User(user) => self.ports.relations.is_member(own, user).await?,
        };
        is_own.then_some(()).ok_or(Refusal::UnknownPerson)
    }

    pub async fn withdraw(
        &self,
        person: &Person,
        map: MapId,
        subject: Subject,
    ) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            if subject == Subject::User(person.member.user.clone()) {
                return Err(Refusal::NotAllowed);
            }
            if let Subject::User(user) = &subject {
                // One that was not quite accepted would bring the access back.
                self.ports.invitations.withdraw_claimed(map, user).await?;
            }
            self.ports.relations.withdraw(map, &subject).await?;
            Ok(self.ports.maps.publish(map, News::Access).await?)
        })
        .await
    }

    /// Makes someone else with access the owner.
    pub async fn hand_over(&self, person: &Person, map: MapId, to: &UserId) -> Result<(), Refusal> {
        self.in_turn(map, async {
            self.require(map, person, Role::Owner).await?;
            let from = &person.member.user;
            if to == from {
                return Ok(());
            }
            if !self.reachable(map).await?.contains(to) {
                return Err(Refusal::UnknownPerson);
            }
            if !self.ports.relations.hand_over(map, from, to).await? {
                return Err(Refusal::NotAllowed);
            }
            Ok(self.ports.maps.publish(map, News::Access).await?)
        })
        .await
    }

    /// The people that others can mention. Members of an organization with
    /// access are among them once they have opened the map, so that this does
    /// not tell who its members are.
    pub async fn people(&self, person: &Person, map: MapId) -> Result<Vec<Profile>, Refusal> {
        self.require(map, person, Role::Commenter).await?;
        let users = self.reachable(map).await?;
        Ok(self.ports.people.profiles(&users).await?)
    }

    pub(super) async fn reachable(&self, map: MapId) -> Result<Vec<UserId>, Outage> {
        let (mut users, mut organizations) = (Vec::new(), Vec::new());
        for grant in self.ports.relations.grants(map).await? {
            match grant.subject {
                Subject::User(user) => users.push(user),
                Subject::Organization(organization) => organizations.push(organization),
            }
        }
        if organizations.is_empty() {
            return Ok(users);
        }
        for visitor in self.ports.people.visitors(map).await? {
            if !users.contains(&visitor) && self.is_in_one(&organizations, &visitor).await? {
                users.push(visitor);
            }
        }
        Ok(users)
    }

    async fn is_in_one(&self, all: &[OrganizationId], user: &UserId) -> Result<bool, Outage> {
        for organization in all {
            if self.ports.relations.is_member(organization, user).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
