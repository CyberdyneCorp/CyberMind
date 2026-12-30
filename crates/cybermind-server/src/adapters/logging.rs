//! Structured logs.
//!
//! Only events of this crate are written, at every level: libraries may put
//! requests, addresses or data into theirs. Our own events name maps by their
//! id and people not at all.

use tracing::{Level, Subscriber};
use tracing_subscriber::fmt::{self, MakeWriter};
use tracing_subscriber::layer::{Layer, SubscriberExt};
use tracing_subscriber::{filter, registry};

/// Writes one JSON object for each event.
pub fn subscriber<W>(level: Level, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let own = filter::Targets::new().with_target(env!("CARGO_CRATE_NAME"), level);
    let lines = fmt::layer().json().with_writer(writer);
    registry().with(lines.with_filter(own))
}
