//! News that may be lost, because every room also looks by itself from time to
//! time: changes, and who has a map open.
//!
//! PostgreSQL lets only one transaction with news commit at a time, and each
//! waits for the disk. If changes were stored in such transactions, all maps
//! together could take only as many as the disk can do one after the other. So
//! this news is collected, and sent after the changes are stored.

use std::collections::{HashMap, HashSet};

use sqlx::postgres::PgPool;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{CHANNEL, outage};
use crate::application::messages::News;
use crate::domain::MapId;
use crate::domain::refusal::Outage;

#[derive(Clone)]
pub struct Whispers(UnboundedSender<(MapId, News)>);

impl Whispers {
    /// Goes on in the background until the last copy is dropped.
    pub fn new(pool: PgPool) -> Whispers {
        let (sender, news) = unbounded_channel();
        tokio::spawn(send_all(pool, news));
        Whispers(sender)
    }

    pub fn send(&self, map: MapId, news: News) {
        // The other end is there as long as the runtime.
        let _ = self.0.send((map, news));
    }
}

async fn send_all(pool: PgPool, mut news: UnboundedReceiver<(MapId, News)>) {
    while let Some(first) = news.recv().await {
        let mut all = vec![first];
        while let Ok(more) = news.try_recv() {
            all.push(more);
        }
        if let Err(outage) = send(&pool, shorten(all)).await {
            tracing::warn!(cause = outage.cause, "news were not sent");
        }
    }
}

/// Leaves only the last change of each map, and nothing twice.
fn shorten(all: Vec<(MapId, News)>) -> Vec<(MapId, News)> {
    let mut changes: HashMap<MapId, i64> = HashMap::new();
    let mut others = HashSet::new();
    for (map, news) in all {
        match news {
            News::Changes { number } => {
                let last = changes.entry(map).or_insert(number);
                *last = number.max(*last);
            }
            other => drop(others.insert((map, other))),
        }
    }
    let changes = changes.into_iter();
    let changes = changes.map(|(map, number)| (map, News::Changes { number }));
    changes.chain(others).collect()
}

async fn send(pool: &PgPool, all: Vec<(MapId, News)>) -> Result<(), Outage> {
    let texts: Result<Vec<String>, _> = all.iter().map(serde_json::to_string).collect();
    let texts = texts.map_err(|error| Outage::new("news", error))?;
    // Nothing is stored, so there is no need to wait for the disk.
    sqlx::query(
        "SELECT pg_notify($1, text), set_config('synchronous_commit', 'off', true)
         FROM unnest($2::text[]) AS text",
    )
    .bind(CHANNEL)
    .bind(texts)
    .execute(pool)
    .await
    .map(drop)
    .map_err(outage)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_change_of_a_map_is_news() {
        let (one, two) = (MapId::random(), MapId::random());
        let changes = |number| News::Changes { number };
        let all = vec![
            (one, changes(4)),
            (two, changes(1)),
            (one, News::People),
            (one, changes(3)),
            (one, News::People),
        ];
        let short: HashSet<_> = shorten(all).into_iter().collect();
        let expected = [(one, changes(4)), (two, changes(1)), (one, News::People)];
        assert_eq!(short, expected.into());
    }
}
