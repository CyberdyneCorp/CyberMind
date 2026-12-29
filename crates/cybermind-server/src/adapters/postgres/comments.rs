use std::collections::HashMap;

use async_trait::async_trait;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Postgres, notify, outage};
use crate::application::messages::News;
use crate::application::ports::Comments;
use crate::domain::MapId;
use crate::domain::comment::{Comment, Draft, Resolved, Thread};
use crate::domain::person::{Profile, UserId};
use crate::domain::refusal::Outage;

#[derive(sqlx::FromRow)]
struct ThreadRow {
    id: Uuid,
    part: String,
    resolved_by: Option<String>,
    resolver: Option<String>,
    resolved: Option<i64>,
}

impl ThreadRow {
    fn thread(self, comments: Vec<Comment>) -> Thread {
        let resolved = self.resolved_by.zip(self.resolved);
        Thread {
            id: self.id,
            part: self.part,
            resolved: resolved.map(|(user, at)| Resolved {
                by: Profile {
                    user: UserId(user),
                    name: self.resolver,
                },
                at,
            }),
            comments,
        }
    }
}

#[derive(sqlx::FromRow)]
struct CommentRow {
    id: Uuid,
    thread_id: Uuid,
    author: String,
    name: Option<String>,
    body: String,
    mentions: Vec<String>,
    /// In the order of `mentions`.
    names: Vec<Option<String>>,
    created: i64,
    changed: Option<i64>,
}

impl CommentRow {
    fn comment(self) -> Comment {
        let mentions = self.mentions.into_iter().zip(self.names);
        let profile = |(user, name)| Profile {
            user: UserId(user),
            name,
        };
        Comment {
            id: self.id,
            author: profile((self.author, self.name)),
            text: self.body,
            mentions: mentions.map(profile).collect(),
            created: self.created,
            changed: self.changed,
        }
    }
}

impl Postgres {
    /// All threads of a map, or one.
    async fn read(&self, map: MapId, thread: Option<Uuid>) -> Result<Vec<Thread>, Outage> {
        let comments: Vec<CommentRow> = sqlx::query_as(
            "SELECT comments.id, thread_id, author, people.name, body, mentions,
                 ARRAY(
                     SELECT known.name FROM unnest(mentions) WITH ORDINALITY AS mention (id, place)
                     LEFT JOIN people AS known ON known.id = mention.id ORDER BY place
                 ) AS names,
                 (extract(epoch FROM comments.created_at) * 1000)::bigint AS created,
                 (extract(epoch FROM changed_at) * 1000)::bigint AS changed
             FROM comments
             JOIN threads ON threads.id = thread_id
             LEFT JOIN people ON people.id = author
             WHERE map_id = $1 AND ($2::uuid IS NULL OR thread_id = $2)
             ORDER BY comments.created_at, comments.id",
        )
        .bind(map.0)
        .bind(thread)
        .fetch_all(&self.pool)
        .await
        .map_err(outage)?;
        let mut by_thread: HashMap<Uuid, Vec<Comment>> = HashMap::new();
        for row in comments {
            let thread = by_thread.entry(row.thread_id).or_default();
            thread.push(row.comment());
        }
        let threads: Vec<ThreadRow> = sqlx::query_as(
            "SELECT threads.id, part, resolved_by, people.name AS resolver,
                 (extract(epoch FROM resolved_at) * 1000)::bigint AS resolved
             FROM threads LEFT JOIN people ON people.id = resolved_by
             WHERE map_id = $1 AND ($2::uuid IS NULL OR threads.id = $2)
             ORDER BY created_at, threads.id",
        )
        .bind(map.0)
        .bind(thread)
        .fetch_all(&self.pool)
        .await
        .map_err(outage)?;
        // A thread without comments is new or just being deleted.
        let threads = threads.into_iter().filter_map(|row| {
            let comments = by_thread.remove(&row.id)?;
            Some(row.thread(comments))
        });
        Ok(threads.collect())
    }

    /// The thread of a comment, if both belong to the map.
    async fn thread_of(&self, map: MapId, comment: Uuid) -> Result<Option<Uuid>, Outage> {
        sqlx::query_scalar(
            "SELECT thread_id FROM comments JOIN threads ON threads.id = thread_id
             WHERE map_id = $1 AND comments.id = $2",
        )
        .bind(map.0)
        .bind(comment)
        .fetch_optional(&self.pool)
        .await
        .map_err(outage)
    }
}

async fn add_comment(
    to: &mut PgConnection,
    thread: Uuid,
    author: &UserId,
    draft: &Draft,
) -> Result<Uuid, Outage> {
    let id = Uuid::new_v4();
    let query = "INSERT INTO comments (id, thread_id, author, body, mentions)
                 VALUES ($1, $2, $3, $4, $5)";
    let query = sqlx::query(query)
        .bind(id)
        .bind(thread)
        .bind(&author.0)
        .bind(&draft.text)
        .bind(mentions(draft));
    query.execute(to).await.map_err(outage)?;
    Ok(id)
}

fn mentions(draft: &Draft) -> Vec<&str> {
    let mentions = draft.mentions.iter();
    mentions.map(|user| user.0.as_str()).collect()
}

fn lost() -> Outage {
    Outage::new("database", "a new comment is gone")
}

#[async_trait]
impl Comments for Postgres {
    async fn threads(&self, map: MapId) -> Result<Vec<Thread>, Outage> {
        self.read(map, None).await
    }

    async fn thread(&self, map: MapId, thread: Uuid) -> Result<Option<Thread>, Outage> {
        Ok(self.read(map, Some(thread)).await?.pop())
    }

    async fn count(&self, map: MapId) -> Result<i64, Outage> {
        let query = "SELECT count(*) FROM comments JOIN threads ON threads.id = thread_id
                     WHERE map_id = $1";
        let query = sqlx::query_scalar(query).bind(map.0);
        query.fetch_one(&self.pool).await.map_err(outage)
    }

    async fn start(
        &self,
        map: MapId,
        part: &str,
        author: &UserId,
        draft: &Draft,
    ) -> Result<Thread, Outage> {
        let thread = Uuid::new_v4();
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        sqlx::query("INSERT INTO threads (id, map_id, part) VALUES ($1, $2, $3)")
            .bind(thread)
            .bind(map.0)
            .bind(part)
            .execute(&mut *transaction)
            .await
            .map_err(outage)?;
        add_comment(&mut transaction, thread, author, draft).await?;
        notify(&mut *transaction, map, News::Thread { thread }).await?;
        transaction.commit().await.map_err(outage)?;
        self.thread(map, thread).await?.ok_or_else(lost)
    }

    async fn reply(
        &self,
        map: MapId,
        thread: Uuid,
        author: &UserId,
        draft: &Draft,
    ) -> Result<Option<Comment>, Outage> {
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        // The lock keeps the thread while someone deletes its last comment.
        let query = "SELECT id FROM threads WHERE map_id = $1 AND id = $2 FOR UPDATE";
        let query = sqlx::query(query).bind(map.0).bind(thread);
        let found = query.fetch_optional(&mut *transaction).await;
        if found.map_err(outage)?.is_none() {
            return Ok(None);
        }
        let id = add_comment(&mut transaction, thread, author, draft).await?;
        notify(&mut *transaction, map, News::Thread { thread }).await?;
        transaction.commit().await.map_err(outage)?;
        let thread = self.thread(map, thread).await?;
        let mut comments = thread.into_iter().flat_map(|thread| thread.comments);
        Ok(comments.find(|comment| comment.id == id))
    }

    async fn author(&self, map: MapId, comment: Uuid) -> Result<Option<UserId>, Outage> {
        let author: Option<String> = sqlx::query_scalar(
            "SELECT author FROM comments JOIN threads ON threads.id = thread_id
             WHERE map_id = $1 AND comments.id = $2",
        )
        .bind(map.0)
        .bind(comment)
        .fetch_optional(&self.pool)
        .await
        .map_err(outage)?;
        Ok(author.map(UserId))
    }

    async fn change(&self, map: MapId, comment: Uuid, draft: &Draft) -> Result<(), Outage> {
        let Some(thread) = self.thread_of(map, comment).await? else {
            return Ok(());
        };
        sqlx::query(
            "UPDATE comments SET body = $2, mentions = $3, changed_at = now() WHERE id = $1",
        )
        .bind(comment)
        .bind(&draft.text)
        .bind(mentions(draft))
        .execute(&self.pool)
        .await
        .map_err(outage)?;
        notify(&self.pool, map, News::Thread { thread }).await
    }

    async fn delete(&self, map: MapId, comment: Uuid) -> Result<(), Outage> {
        let Some(thread) = self.thread_of(map, comment).await? else {
            return Ok(());
        };
        let mut transaction = self.pool.begin().await.map_err(outage)?;
        for query in [
            "SELECT FROM threads WHERE id = $1 AND $2::uuid IS NOT NULL FOR UPDATE",
            "DELETE FROM comments WHERE thread_id = $1 AND id = $2",
            "DELETE FROM threads WHERE id = $1 AND $2::uuid IS NOT NULL
             AND NOT EXISTS (SELECT 1 FROM comments WHERE thread_id = $1)",
        ] {
            let query = sqlx::query(query).bind(thread).bind(comment);
            query.execute(&mut *transaction).await.map_err(outage)?;
        }
        notify(&mut *transaction, map, News::Thread { thread }).await?;
        transaction.commit().await.map_err(outage)
    }

    async fn resolve(&self, map: MapId, thread: Uuid, by: Option<&UserId>) -> Result<bool, Outage> {
        let query = sqlx::query(
            "UPDATE threads SET resolved_by = $3,
                 resolved_at = CASE WHEN $3 IS NOT NULL THEN now() END
             WHERE map_id = $1 AND id = $2",
        );
        let query = query.bind(map.0).bind(thread).bind(by.map(|user| &user.0));
        let done = query.execute(&self.pool).await.map_err(outage)?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        notify(&self.pool, map, News::Thread { thread }).await?;
        Ok(true)
    }

    async fn seen(&self, map: MapId, user: &UserId) -> Result<Option<i64>, Outage> {
        let seen: Option<Option<i64>> = sqlx::query_scalar(
            "SELECT (extract(epoch FROM comments_seen_at) * 1000)::bigint FROM visits
             WHERE map_id = $1 AND user_id = $2",
        )
        .bind(map.0)
        .bind(&user.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(outage)?;
        Ok(seen.flatten())
    }

    async fn set_seen(&self, map: MapId, user: &UserId, until: i64) -> Result<(), Outage> {
        sqlx::query(
            "INSERT INTO visits (map_id, user_id, comments_seen_at)
             VALUES ($1, $2, to_timestamp($3::double precision / 1000))
             ON CONFLICT (map_id, user_id) DO UPDATE SET comments_seen_at =
                 greatest(visits.comments_seen_at, excluded.comments_seen_at)",
        )
        .bind(map.0)
        .bind(&user.0)
        .bind(until)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(outage)
    }
}
