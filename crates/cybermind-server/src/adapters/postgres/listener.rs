//! Hears what other servers with the same database do.

use std::sync::Weak;
use std::time::Duration;

use sqlx::postgres::PgListener;

use super::{CHANNEL, Postgres, outage};
use crate::application::messages::News;
use crate::application::rooms::Rooms;
use crate::domain::MapId;
use crate::domain::refusal::Outage;

const WAIT: Duration = Duration::from_secs(1);

/// Listens in the background until the rooms are gone. Returns when nothing can
/// be missed any more.
pub async fn listen(database: &Postgres, rooms: Weak<Rooms>) -> Result<(), Outage> {
    let mut listener = connect(database).await?;
    let database = database.clone();
    tokio::spawn(async move {
        loop {
            let heard = listener.try_recv().await;
            if let Ok(Some(notification)) = heard {
                let Some(rooms) = rooms.upgrade() else { return };
                hear(&rooms, notification.payload());
                continue;
            }
            tracing::warn!("the connection for news was lost");
            // Without an error there is already a new one.
            if heard.is_err() {
                let again = connect_again(&database, &rooms).await;
                let Some(again) = again else { return };
                listener = again;
            }
            // Nobody knows what was missed. This is said after listening again,
            // so that maps opened from now on miss nothing.
            let Some(rooms) = rooms.upgrade() else { return };
            rooms.tell_all(News::Reconnect);
        }
    });
    Ok(())
}

async fn connect(database: &Postgres) -> Result<PgListener, Outage> {
    let listener = PgListener::connect_with(&database.pool).await;
    let mut listener = listener.map_err(outage)?;
    listener.listen(CHANNEL).await.map_err(outage)?;
    Ok(listener)
}

async fn connect_again(database: &Postgres, rooms: &Weak<Rooms>) -> Option<PgListener> {
    while let Some(rooms) = rooms.upgrade() {
        match connect(database).await {
            Ok(listener) => return Some(listener),
            Err(outage) => tracing::warn!(cause = outage.cause, "news cannot be heard"),
        }
        rooms.tell_all(News::Reconnect);
        drop(rooms);
        tokio::time::sleep(WAIT).await;
    }
    None
}

fn hear(rooms: &Rooms, text: &str) {
    match serde_json::from_str::<(MapId, News)>(text) {
        Ok((map, news)) => rooms.tell(map, news),
        // A newer server may say more than this one understands.
        Err(_) => tracing::warn!("news of an unknown kind"),
    }
}
