//! Holds relationships in the database, for installations whose identity
//! service has none. Who belongs to which organization is what the last token
//! of each person said.

use async_trait::async_trait;

use super::{Postgres, outage};
use crate::application::ports::Relations;
use crate::domain::MapId;
use crate::domain::person::{Grant, Member, OrganizationId, Subject, UserId};
use crate::domain::refusal::Outage;
use crate::domain::role::Role;

pub(super) fn known_role(name: &str) -> Result<Role, Outage> {
    Role::from_name(name).ok_or_else(|| Outage::new("database", "a role is unknown"))
}

/// The columns `is_organization` and `subject`.
fn columns(subject: &Subject) -> (bool, &str) {
    match subject {
        Subject::User(user) => (false, &user.0),
        Subject::Organization(organization) => (true, &organization.0),
    }
}

#[async_trait]
impl Relations for Postgres {
    async fn role(&self, map: MapId, member: &Member) -> Result<Option<Role>, Outage> {
        let organization = member.organization.as_ref();
        let names: Vec<String> = sqlx::query_scalar(
            "SELECT role FROM grants WHERE map_id = $1
             AND (is_organization, subject) IN ((false, $2), (true, $3))",
        )
        .bind(map.0)
        .bind(&member.user.0)
        .bind(organization.map(|organization| &organization.0))
        .fetch_all(&self.pool)
        .await
        .map_err(outage)?;
        let roles: Result<Vec<Role>, Outage> = names.iter().map(|name| known_role(name)).collect();
        Ok(roles?.into_iter().max())
    }

    async fn is_member(
        &self,
        organization: &OrganizationId,
        user: &UserId,
    ) -> Result<bool, Outage> {
        let query = "SELECT EXISTS (SELECT 1 FROM people WHERE id = $1 AND organization = $2)";
        let query = sqlx::query_scalar(query)
            .bind(&user.0)
            .bind(&organization.0);
        query.fetch_one(&self.pool).await.map_err(outage)
    }

    async fn grants(&self, map: MapId) -> Result<Vec<Grant>, Outage> {
        let query = "SELECT is_organization, subject, role FROM grants WHERE map_id = $1
                     ORDER BY is_organization, subject";
        let rows: Vec<(bool, String, String)> = sqlx::query_as(query)
            .bind(map.0)
            .fetch_all(&self.pool)
            .await
            .map_err(outage)?;
        let grant = |(is_organization, subject, name): (bool, String, String)| {
            Ok(Grant {
                subject: if is_organization {
                    Subject::Organization(OrganizationId(subject))
                } else {
                    Subject::User(UserId(subject))
                },
                role: known_role(&name)?,
            })
        };
        rows.into_iter().map(grant).collect()
    }

    async fn own(&self, map: MapId, owner: &UserId) -> Result<(), Outage> {
        let query = "INSERT INTO grants (map_id, is_organization, subject, role)
                     VALUES ($1, false, $2, 'owner')";
        let query = sqlx::query(query).bind(map.0).bind(&owner.0);
        query.execute(&self.pool).await.map(drop).map_err(outage)
    }

    async fn grant(&self, map: MapId, subject: &Subject, role: Role) -> Result<(), Outage> {
        let (is_organization, subject) = columns(subject);
        sqlx::query(
            "INSERT INTO grants (map_id, is_organization, subject, role) VALUES ($1, $2, $3, $4)
             ON CONFLICT (map_id, is_organization, subject) DO UPDATE SET role = $4
             WHERE grants.role <> 'owner'",
        )
        .bind(map.0)
        .bind(is_organization)
        .bind(subject)
        .bind(role.name())
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(outage)
    }

    async fn withdraw(&self, map: MapId, subject: &Subject) -> Result<(), Outage> {
        let (is_organization, subject) = columns(subject);
        sqlx::query(
            "DELETE FROM grants WHERE map_id = $1 AND is_organization = $2 AND subject = $3
             AND role <> 'owner'",
        )
        .bind(map.0)
        .bind(is_organization)
        .bind(subject)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(outage)
    }

    async fn hand_over(&self, map: MapId, from: &UserId, to: &UserId) -> Result<bool, Outage> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        let query = "UPDATE grants SET role = 'editor' WHERE map_id = $1
                     AND NOT is_organization AND subject = $2 AND role = 'owner'";
        let query = sqlx::query(query).bind(map.0).bind(&from.0);
        let done = query.execute(&mut *transaction).await.map_err(outage)?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        sqlx::query(
            "INSERT INTO grants (map_id, is_organization, subject, role)
             VALUES ($1, false, $2, 'owner')
             ON CONFLICT (map_id, is_organization, subject) DO UPDATE SET role = 'owner'",
        )
        .bind(map.0)
        .bind(&to.0)
        .execute(&mut *transaction)
        .await
        .map_err(outage)?;
        transaction.commit().await.map_err(outage)?;
        Ok(true)
    }

    async fn withdraw_others(&self, map: MapId) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM grants WHERE map_id = $1 AND role <> 'owner'");
        let query = query.bind(map.0).execute(&self.pool);
        query.await.map(drop).map_err(outage)
    }

    async fn forget(&self, map: MapId) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM grants WHERE map_id = $1");
        let query = query.bind(map.0).execute(&self.pool);
        query.await.map(drop).map_err(outage)
    }
}
