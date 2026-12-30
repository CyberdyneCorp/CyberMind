//! Keeps everything in PostgreSQL.

mod comments;
mod invitations;
mod listener;
mod maps;
mod people;
mod relations;
mod whispers;

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use sqlx::{ConnectOptions, PgConnection, PgExecutor};
use tokio::sync::Semaphore;

use crate::application::messages::News;
use crate::domain::MapId;
use crate::domain::refusal::Outage;

pub use listener::listen;
use whispers::Whispers;

/// All servers with the same database talk over this channel.
const CHANNEL: &str = "cybermind";

/// A server that stops in the middle of something must not hold up the others,
/// so PostgreSQL ends what takes too long.
const PATIENCE: [(&str, &str); 6] = [
    ("lock_timeout", "5s"),
    ("statement_timeout", "30s"),
    ("idle_in_transaction_session_timeout", "15s"),
    ("tcp_keepalives_idle", "30"),
    ("tcp_keepalives_interval", "10"),
    ("tcp_keepalives_count", "3"),
];

#[derive(Clone)]
pub struct Postgres {
    pool: PgPool,
    /// Whoever holds a lock on access needs a second connection for the work.
    /// So only some may hold or wait for one, and the others stay free.
    lockers: Arc<Semaphore>,
    whispers: Whispers,
}

impl Postgres {
    /// Connects and brings the tables up to date.
    pub async fn connect(url: &str, connections: u32) -> Result<Postgres, Outage> {
        let options = PgConnectOptions::from_str(url)
            .map_err(outage)?
            .application_name("cybermind-server")
            // They could hold data, and their errors are in the log anyway.
            .disable_statement_logging();
        // Large changes of the tables may take longer than all else.
        let mut connection = options.connect().await.map_err(outage)?;
        let migrated = sqlx::migrate!().run(&mut connection).await;
        migrated.map_err(|error| Outage::new("migrations", error))?;
        drop(connection);
        let options = options.options(PATIENCE);
        let pool = PgPoolOptions::new()
            .max_connections(connections)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options)
            .await
            .map_err(outage)?;
        let whispers = Whispers::new(pool.clone());
        Ok(Postgres {
            pool,
            lockers: Arc::new(Semaphore::new((connections as usize / 4).max(1))),
            whispers,
        })
    }

    pub async fn check(&self) -> Result<(), Outage> {
        let answer = sqlx::query("SELECT 1").execute(&self.pool).await;
        answer.map(drop).map_err(outage)
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

/// Says what kind of error it is. The whole message could quote data.
fn outage(error: sqlx::Error) -> Outage {
    let cause = match &error {
        sqlx::Error::Database(error) => match error.code() {
            Some(code) => format!("SQLSTATE {code}"),
            None => "refused".to_owned(),
        },
        sqlx::Error::Io(error) => format!("connection: {}", error.kind()),
        sqlx::Error::PoolTimedOut => "no free connection in time".to_owned(),
        sqlx::Error::Configuration(_) => "the address is not usable".to_owned(),
        sqlx::Error::Tls(_) => "no secure connection".to_owned(),
        _ => "failed".to_owned(),
    };
    Outage::new("database", cause)
}

/// Waits until no other transaction holds the lock with this name and id. It is
/// free again at the end of the transaction.
async fn lock(transaction: &mut PgConnection, name: &str, id: &str) -> Result<(), Outage> {
    let query = sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))");
    let query = query.bind(format!("{name} {id}")).execute(transaction);
    query.await.map(drop).map_err(outage)
}

/// Whether a row could not be added because the map was deleted meanwhile.
fn is_orphan(error: &sqlx::Error) -> bool {
    let error = error.as_database_error();
    error.is_some_and(sqlx::error::DatabaseError::is_foreign_key_violation)
}

/// Takes effect with the transaction, if there is one.
async fn notify(to: impl PgExecutor<'_>, map: MapId, news: News) -> Result<(), Outage> {
    let text = serde_json::to_string(&(map, news)).map_err(|error| Outage::new("news", error))?;
    let query = sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CHANNEL)
        .bind(text);
    query.execute(to).await.map(drop).map_err(outage)
}
