use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;

use super::{Postgres, is_orphan, outage};
use crate::application::messages::News;
use crate::application::ports::People;
use crate::domain::MapId;
use crate::domain::limits::SILENCE;
use crate::domain::person::{Person, Presence, Profile, UserId};
use crate::domain::refusal::Outage;

#[async_trait]
impl People for Postgres {
    async fn remember(&self, person: &Person) -> Result<(), Outage> {
        let organization = person.member.organization.as_ref();
        sqlx::query(
            "INSERT INTO people (id, name, organization) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO UPDATE SET name = $2, organization = $3
             WHERE (people.name, people.organization) IS DISTINCT FROM ($2, $3)",
        )
        .bind(&person.member.user.0)
        .bind(&person.name)
        .bind(organization.map(|organization| &organization.0))
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(outage)
    }

    async fn profiles(&self, users: &[UserId]) -> Result<Vec<Profile>, Outage> {
        let ids: Vec<&str> = users.iter().map(|user| user.0.as_str()).collect();
        let query = sqlx::query_as("SELECT id, name FROM people WHERE id = ANY($1)");
        let rows: Vec<(String, String)> = query
            .bind(ids)
            .fetch_all(&self.pool)
            .await
            .map_err(outage)?;
        let mut names: HashMap<String, String> = rows.into_iter().collect();
        let profile = |user: &UserId| Profile {
            user: user.clone(),
            name: names.remove(&user.0),
        };
        Ok(users.iter().map(profile).collect())
    }

    async fn visit(&self, map: MapId, user: &UserId) -> Result<(), Outage> {
        let query = "INSERT INTO visits (map_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING";
        let query = sqlx::query(query).bind(map.0).bind(&user.0);
        match query.execute(&self.pool).await {
            Err(error) if !is_orphan(&error) => Err(outage(error)),
            _ => Ok(()),
        }
    }

    async fn visitors(&self, map: MapId) -> Result<Vec<UserId>, Outage> {
        let query = "SELECT user_id FROM visits WHERE map_id = $1 ORDER BY user_id";
        let users: Vec<String> = sqlx::query_scalar(query)
            .bind(map.0)
            .fetch_all(&self.pool)
            .await
            .map_err(outage)?;
        Ok(users.into_iter().map(UserId).collect())
    }

    async fn show(&self, map: MapId, presence: &Presence) -> Result<(), Outage> {
        let query = sqlx::query(
            "INSERT INTO presence (connection, map_id, user_id, name, selection)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (connection) DO UPDATE SET selection = $5, seen_at = now()",
        );
        let query = query
            .bind(presence.connection)
            .bind(map.0)
            .bind(&presence.user.0)
            .bind(&presence.name)
            .bind(&presence.selection);
        match query.execute(&self.pool).await {
            Err(error) if is_orphan(&error) => return Ok(()),
            result => result.map_err(outage)?,
        };
        self.whispers.send(map, News::People);
        Ok(())
    }

    async fn leave(&self, map: MapId, connections: &[Uuid]) -> Result<(), Outage> {
        let query = sqlx::query("DELETE FROM presence WHERE connection = ANY($1)");
        let query = query.bind(connections).execute(&self.pool);
        query.await.map_err(outage)?;
        self.whispers.send(map, News::People);
        Ok(())
    }

    async fn stay(&self, map: MapId, people: &[Presence]) -> Result<(), Outage> {
        let people = serde_json::to_string(people).map_err(|e| Outage::new("presence", e))?;
        // PostgreSQL has no arrays of arrays with different lengths.
        let stayed = sqlx::query(
            "INSERT INTO presence (connection, map_id, user_id, name, selection)
             SELECT connection, $1, \"user\", name, selection
             FROM jsonb_to_recordset($2::text::jsonb)
                 AS here (connection uuid, \"user\" text, name text, selection text[])
             ON CONFLICT (connection) DO UPDATE SET seen_at = now()",
        )
        .bind(map.0)
        .bind(people)
        .execute(&self.pool)
        .await;
        match stayed {
            Err(error) if is_orphan(&error) => return Ok(()),
            result => result.map_err(outage)?,
        };
        sqlx::query(
            "DELETE FROM presence
             WHERE map_id = $1 AND seen_at < now() - make_interval(secs => $2)",
        )
        .bind(map.0)
        .bind(SILENCE.as_secs_f64())
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(outage)
    }

    async fn present(&self, map: MapId) -> Result<Vec<Presence>, Outage> {
        type Row = (Uuid, String, String, Vec<String>);
        let query = "SELECT connection, user_id, name, selection FROM presence WHERE map_id = $1";
        let query = sqlx::query_as(query).bind(map.0);
        let rows: Vec<Row> = query.fetch_all(&self.pool).await.map_err(outage)?;
        let presence = |(connection, user, name, selection)| Presence {
            connection,
            user: UserId(user),
            name,
            selection,
        };
        Ok(rows.into_iter().map(presence).collect())
    }
}
