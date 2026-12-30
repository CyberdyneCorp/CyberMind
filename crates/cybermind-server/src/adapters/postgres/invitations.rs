use async_trait::async_trait;
use uuid::Uuid;

use super::relations::known_role;
use super::{Postgres, is_orphan, outage};
use crate::application::ports::{Claim, Invitations, Unusable};
use crate::domain::MapId;
use crate::domain::invitation::{Address, Invitation, Secret};
use crate::domain::limits::MAX_INVITATIONS;
use crate::domain::person::UserId;
use crate::domain::refusal::Outage;
use crate::domain::role::Role;

type Row = (Uuid, String, String, i64);

fn invitation((id, address, role, expires): Row) -> Result<Invitation, Outage> {
    Ok(Invitation {
        id,
        address,
        role: known_role(&role)?,
        expires,
    })
}

impl Postgres {
    async fn why_unusable(&self, secret: &Secret, address: &Address) -> Result<Unusable, Outage> {
        let query =
            "SELECT id, address = $2, expires_at > now() FROM invitations WHERE secret = $1";
        let row: Option<(Uuid, bool, bool)> = sqlx::query_as(query)
            .bind(&secret.digest()[..])
            .bind(address.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(outage)?;
        let reason = match row {
            None => "unknown, used or withdrawn",
            Some((_, false, _)) => "for another address",
            Some((_, true, false)) => "too old",
            Some((_, true, true)) => "taken by another account",
        };
        let id = row.map(|(id, ..)| id);
        Ok(Unusable { id, reason })
    }
}

#[async_trait]
impl Invitations for Postgres {
    async fn invite(
        &self,
        map: MapId,
        address: &Address,
        role: Role,
        secret: &Secret,
    ) -> Result<Option<Invitation>, Outage> {
        // Old ones are of no use to anyone.
        sqlx::query("DELETE FROM invitations WHERE map_id = $1 AND expires_at <= now()")
            .bind(map.0)
            .execute(&self.pool)
            .await
            .map_err(outage)?;
        let row: Result<Option<Row>, sqlx::Error> = sqlx::query_as(
            "INSERT INTO invitations (id, map_id, secret, address, role)
             SELECT $1, $2, $3, $4, $5
             WHERE (SELECT count(*) FROM invitations WHERE map_id = $2) < $6
             RETURNING id, address, role, (extract(epoch FROM expires_at) * 1000)::bigint",
        )
        .bind(Uuid::new_v4())
        .bind(map.0)
        .bind(&secret.digest()[..])
        .bind(address.as_str())
        .bind(role.name())
        .bind(MAX_INVITATIONS)
        .fetch_optional(&self.pool)
        .await;
        match row {
            Err(error) if is_orphan(&error) => Ok(None),
            row => row.map_err(outage)?.map(invitation).transpose(),
        }
    }

    async fn open(&self, map: MapId) -> Result<Vec<Invitation>, Outage> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, address, role, (extract(epoch FROM expires_at) * 1000)::bigint
             FROM invitations WHERE map_id = $1 AND expires_at > now() ORDER BY expires_at",
        )
        .bind(map.0)
        .fetch_all(&self.pool)
        .await
        .map_err(outage)?;
        rows.into_iter().map(invitation).collect()
    }

    async fn withdraw(&self, map: MapId, id: Uuid) -> Result<bool, Outage> {
        let query = sqlx::query("DELETE FROM invitations WHERE map_id = $1 AND id = $2");
        let query = query.bind(map.0).bind(id).execute(&self.pool);
        let done = query.await.map_err(outage)?;
        Ok(done.rows_affected() > 0)
    }

    async fn withdraw_all(&self, map: MapId) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM invitations WHERE map_id = $1").bind(map.0);
        let done = query.execute(&self.pool).await;
        done.map(drop).map_err(outage)
    }

    async fn withdraw_claimed(&self, map: MapId, user: &UserId) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM invitations WHERE map_id = $1 AND claimed_by = $2");
        let done = query.bind(map.0).bind(&user.0).execute(&self.pool).await;
        done.map(drop).map_err(outage)
    }

    async fn claim(
        &self,
        secret: &Secret,
        address: &Address,
        user: &UserId,
    ) -> Result<Result<Claim, Unusable>, Outage> {
        let row: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "UPDATE invitations SET claimed_by = $3
             WHERE secret = $1 AND address = $2 AND expires_at > now()
             AND (claimed_by IS NULL OR claimed_by = $3)
             RETURNING id, map_id, role",
        )
        .bind(&secret.digest()[..])
        .bind(address.as_str())
        .bind(&user.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(outage)?;
        let Some((id, map, role)) = row else {
            return Ok(Err(self.why_unusable(secret, address).await?));
        };
        Ok(Ok(Claim {
            id,
            map: MapId(map),
            role: known_role(&role)?,
        }))
    }

    async fn finish(&self, id: Uuid) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM invitations WHERE id = $1").bind(id);
        query.execute(&self.pool).await.map(drop).map_err(outage)
    }
}
