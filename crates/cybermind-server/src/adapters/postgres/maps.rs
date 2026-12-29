use async_trait::async_trait;
use bytes::Bytes;
use sqlx::{PgExecutor, Postgres as Database, Transaction};

use super::whispers::Whispers;
use super::{Postgres, lock, notify, outage};
use crate::application::messages::News;
use crate::application::ports::{Entry, Lock, Log, Maps};
use crate::domain::MapId;
use crate::domain::limits::{
    FILE_PIECE, MAX_FILES, MAX_LOG_LENGTH, MAX_LOG_SIZE, MAX_MAPS_PER_PERSON,
};
use crate::domain::person::UserId;
use crate::domain::refusal::{Outage, Refusal};

#[async_trait]
impl Maps for Postgres {
    async fn create(
        &self,
        map: MapId,
        creator: &UserId,
        state: &[u8],
        clients: &[u64],
        storage: usize,
    ) -> Result<(), Refusal> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        let (count, stored) = lock_storage(&mut transaction, &creator.0).await?;
        if count >= MAX_MAPS_PER_PERSON {
            return Err(Refusal::TooMany);
        }
        if stored as usize + state.len() > storage {
            return Err(Refusal::TooLarge);
        }
        sqlx::query("INSERT INTO maps (id, created_by, snapshot) VALUES ($1, $2, $3)")
            .bind(map.0)
            .bind(&creator.0)
            .bind(state)
            .execute(&mut *transaction)
            .await
            .map_err(outage)?;
        add_clients(&mut *transaction, map, &with_user(clients, creator)).await?;
        Ok(transaction.commit().await.map_err(outage)?)
    }

    async fn set_ready(&self, map: MapId) -> Result<(), Outage> {
        let query = sqlx::query("UPDATE maps SET is_ready = true WHERE id = $1").bind(map.0);
        query.execute(&self.pool).await.map(drop).map_err(outage)
    }

    async fn abandoned(&self) -> Result<Vec<MapId>, Outage> {
        let query = "SELECT id FROM maps
                     WHERE NOT is_ready AND created_at < now() - interval '10 minutes' LIMIT 10";
        let maps = sqlx::query_scalar(query).fetch_all(&self.pool).await;
        Ok(maps.map_err(outage)?.into_iter().map(MapId).collect())
    }

    async fn delete(&self, map: MapId) -> Result<(), Outage> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        let query = sqlx::query("DELETE FROM maps WHERE id = $1").bind(map.0);
        query.execute(&mut *transaction).await.map_err(outage)?;
        notify(&mut *transaction, map, News::Deleted).await?;
        transaction.commit().await.map_err(outage)
    }

    async fn lock_access(&self, map: MapId) -> Result<Lock, Outage> {
        let locker = self.lockers.clone().acquire_owned().await;
        let locker = locker.map_err(|error| Outage::new("database", error))?;
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        lock(&mut transaction, "access", &map.to_string()).await?;
        Ok(Box::new((transaction, locker)))
    }

    async fn number(&self, map: MapId) -> Result<Option<i64>, Outage> {
        let query = sqlx::query_scalar("SELECT number FROM maps WHERE id = $1").bind(map.0);
        query.fetch_optional(&self.pool).await.map_err(outage)
    }

    async fn size(&self, map: MapId) -> Result<Option<i64>, Outage> {
        let query = "SELECT length(snapshot) + log_size FROM maps WHERE id = $1";
        let query = sqlx::query_scalar(query).bind(map.0);
        query.fetch_optional(&self.pool).await.map_err(outage)
    }

    async fn changes(&self, map: MapId, after: i64) -> Result<Vec<Entry>, Outage> {
        changes(&self.pool, map, after).await
    }

    async fn write(&self, map: MapId) -> Result<Option<Box<dyn Log>>, Outage> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        // The key stays the same, so others can go on adding what belongs to it.
        let row: Option<(i64, i64, i64, i32, String)> = sqlx::query_as(
            "SELECT number, snapshot_number, log_size, length(snapshot), created_by
             FROM maps WHERE id = $1 FOR NO KEY UPDATE",
        )
        .bind(map.0)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(outage)?;
        let Some((number, snapshot_number, log_size, snapshot_size, creator)) = row else {
            return Ok(None);
        };
        let (_, stored) = shared_by(&mut *transaction, &creator).await?;
        Ok(Some(Box::new(Writer {
            whispers: self.whispers.clone(),
            transaction,
            map,
            number,
            snapshot_number,
            log_size,
            snapshot_size: i64::from(snapshot_size),
            stored,
            is_changed: false,
            numbers: Vec::new(),
            updates: Vec::new(),
            clients: Vec::new(),
        })))
    }

    async fn file_size(&self, map: MapId, digest: [u8; 32]) -> Result<Option<i64>, Outage> {
        let query = "SELECT length(data)::bigint FROM files WHERE map_id = $1 AND digest = $2";
        let query = sqlx::query_scalar(query).bind(map.0).bind(&digest[..]);
        query.fetch_optional(&self.pool).await.map_err(outage)
    }

    async fn file_piece(
        &self,
        map: MapId,
        digest: [u8; 32],
        start: usize,
    ) -> Result<Option<Vec<u8>>, Outage> {
        // The first byte is number 1.
        sqlx::query_scalar(
            "SELECT substring(data FROM $3 + 1 FOR $4) FROM files
             WHERE map_id = $1 AND digest = $2",
        )
        .bind(map.0)
        .bind(&digest[..])
        .bind(start as i32)
        .bind(FILE_PIECE as i32)
        .fetch_optional(&self.pool)
        .await
        .map_err(outage)
    }

    async fn put_file(
        &self,
        map: MapId,
        digest: [u8; 32],
        data: &[u8],
        storage: usize,
    ) -> Result<(), Refusal> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        let query = sqlx::query_scalar("SELECT created_by FROM maps WHERE id = $1").bind(map.0);
        let creator: Option<String> = query
            .fetch_optional(&mut *transaction)
            .await
            .map_err(outage)?;
        let creator = creator.ok_or(Refusal::Unknown)?;
        let (_, stored) = lock_storage(&mut transaction, &creator).await?;
        let found: Option<(i64, bool)> = sqlx::query_as(
            "SELECT files_size, EXISTS (SELECT 1 FROM files WHERE map_id = $1 AND digest = $2)
             FROM maps WHERE id = $1",
        )
        .bind(map.0)
        .bind(&digest[..])
        .fetch_optional(&mut *transaction)
        .await
        .map_err(outage)?;
        let (in_map, is_there) = found.ok_or(Refusal::Unknown)?;
        if is_there {
            return Ok(());
        }
        if in_map as usize + data.len() > MAX_FILES || stored as usize + data.len() > storage {
            return Err(Refusal::TooLarge);
        }
        // Only the second one locks the map, so changes wait only for that.
        sqlx::query("INSERT INTO files (map_id, digest, data) VALUES ($1, $2, $3)")
            .bind(map.0)
            .bind(&digest[..])
            .bind(data)
            .execute(&mut *transaction)
            .await
            .map_err(outage)?;
        sqlx::query("UPDATE maps SET files_size = files_size + $2 WHERE id = $1")
            .bind(map.0)
            .bind(data.len() as i64)
            .execute(&mut *transaction)
            .await
            .map_err(outage)?;
        Ok(transaction.commit().await.map_err(outage)?)
    }

    async fn publish(&self, map: MapId, news: News) -> Result<(), Outage> {
        notify(&self.pool, map, news).await
    }
}

/// How many maps someone has shared, and how many bytes are in them.
async fn shared_by(from: impl PgExecutor<'_>, creator: &str) -> Result<(i64, i64), Outage> {
    let query = "SELECT count(*),
                     coalesce(sum(length(snapshot) + log_size + files_size), 0)::bigint
                 FROM maps WHERE created_by = $1";
    let query = sqlx::query_as(query).bind(creator);
    query.fetch_one(from).await.map_err(outage)
}

/// The same, and nobody else can add to it until the end of the transaction.
async fn lock_storage(
    transaction: &mut Transaction<'_, Database>,
    creator: &str,
) -> Result<(i64, i64), Outage> {
    lock(transaction, "storage", creator).await?;
    shared_by(&mut **transaction, creator).await
}

/// One statement, so that a snapshot cannot be written in between.
async fn changes(from: impl PgExecutor<'_>, map: MapId, after: i64) -> Result<Vec<Entry>, Outage> {
    let rows: Vec<(i64, Vec<u8>)> = sqlx::query_as(
        "SELECT snapshot_number AS number, snapshot AS data FROM maps
         WHERE id = $1 AND snapshot_number > $2
         UNION ALL
         SELECT number, data FROM changes WHERE map_id = $1 AND number > $2
         ORDER BY number",
    )
    .bind(map.0)
    .bind(after)
    .fetch_all(from)
    .await
    .map_err(outage)?;
    let entries = rows.into_iter();
    Ok(entries
        .map(|(number, update)| Entry { number, update })
        .collect())
}

/// Notes who the client ids belong to.
async fn add_clients(
    to: impl PgExecutor<'_>,
    map: MapId,
    clients: &[(i64, String)],
) -> Result<(), Outage> {
    let (clients, users) = columns(clients);
    sqlx::query(
        "INSERT INTO clients (map_id, client, user_id)
         SELECT $1, client, user_id FROM unnest($2::bigint[], $3::text[]) AS new (client, user_id)
         ON CONFLICT DO NOTHING",
    )
    .bind(map.0)
    .bind(clients)
    .bind(users)
    .execute(to)
    .await
    .map(drop)
    .map_err(outage)
}

fn columns(clients: &[(i64, String)]) -> (Vec<i64>, Vec<&str>) {
    let clients = clients.iter();
    clients
        .map(|(client, user)| (*client, user.as_str()))
        .unzip()
}

/// `cybermind-sync` allows no client ids above 2^53.
fn with_user(clients: &[u64], user: &UserId) -> Vec<(i64, String)> {
    let clients = clients.iter();
    clients
        .map(|client| (*client as i64, user.0.clone()))
        .collect()
}

struct Writer {
    whispers: Whispers,
    transaction: Transaction<'static, Database>,
    map: MapId,
    number: i64,
    snapshot_number: i64,
    log_size: i64,
    snapshot_size: i64,
    stored: i64,
    /// Whether anything is different at the end.
    is_changed: bool,
    /// Changes that are not written yet.
    numbers: Vec<i64>,
    updates: Vec<Bytes>,
    clients: Vec<(i64, String)>,
}

#[async_trait]
impl Log for Writer {
    fn number(&self) -> i64 {
        self.number
    }

    fn stored(&self) -> i64 {
        self.stored
    }

    async fn changes(&mut self, after: i64) -> Result<Vec<Entry>, Outage> {
        changes(&mut *self.transaction, self.map, after).await
    }

    async fn author(&mut self, client: u64) -> Result<Option<UserId>, Outage> {
        let query = "SELECT user_id FROM clients WHERE map_id = $1 AND client = $2";
        let user = sqlx::query_scalar(query)
            .bind(self.map.0)
            .bind(client as i64)
            .fetch_optional(&mut *self.transaction);
        Ok(user.await.map_err(outage)?.map(UserId))
    }

    fn append(&mut self, update: Bytes, user: &UserId, clients: &[u64]) -> i64 {
        self.number += 1;
        self.log_size += update.len() as i64;
        self.numbers.push(self.number);
        self.updates.push(update);
        self.clients.extend(with_user(clients, user));
        self.is_changed = true;
        self.number
    }

    fn is_long(&self) -> bool {
        self.number - self.snapshot_number >= MAX_LOG_LENGTH
            || self.log_size > MAX_LOG_SIZE.max(self.snapshot_size / 2)
    }

    async fn compact(&mut self, state: &[u8]) -> Result<(), Outage> {
        sqlx::query("UPDATE maps SET snapshot = $2, snapshot_number = $3 WHERE id = $1")
            .bind(self.map.0)
            .bind(state)
            .bind(self.number)
            .execute(&mut *self.transaction)
            .await
            .map_err(outage)?;
        sqlx::query("DELETE FROM changes WHERE map_id = $1")
            .bind(self.map.0)
            .execute(&mut *self.transaction)
            .await
            .map_err(outage)?;
        // The snapshot has them.
        self.numbers.clear();
        self.updates.clear();
        self.log_size = 0;
        Ok(())
    }

    async fn commit(mut self: Box<Self>) -> Result<(), Outage> {
        if !self.is_changed {
            return Ok(());
        }
        let updates: Vec<&[u8]> = self.updates.iter().map(AsRef::as_ref).collect();
        let (clients, users) = columns(&self.clients);
        // One statement, because the map is locked until it is done.
        sqlx::query(
            "WITH log AS (
                 INSERT INTO changes (map_id, number, data)
                 SELECT $1, number, data FROM unnest($2::bigint[], $3::bytea[]) AS new (number, data)
             ), authors AS (
                 INSERT INTO clients (map_id, client, user_id)
                 SELECT $1, client, user_id FROM unnest($4::bigint[], $5::text[]) AS new (client, user_id)
                 ON CONFLICT DO NOTHING
             )
             UPDATE maps SET number = $6, log_size = $7 WHERE id = $1",
        )
        .bind(self.map.0)
        .bind(&self.numbers)
        .bind(updates)
        .bind(clients)
        .bind(users)
        .bind(self.number)
        .bind(self.log_size)
        .execute(&mut *self.transaction)
        .await
        .map_err(outage)?;
        let news = News::Changes {
            number: self.number,
        };
        self.transaction.commit().await.map_err(outage)?;
        self.whispers.send(self.map, news);
        Ok(())
    }
}
