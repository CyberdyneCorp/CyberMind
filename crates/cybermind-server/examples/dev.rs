//! A server to try things out: whoever says a name is signed in.
//!
//!     CYBERMIND_DATABASE_URL=postgres://... cargo run -p cybermind-server --example dev
//!
//! `tests/common/names.rs` describes the tokens. This is an example, so that it
//! is in no program that anyone installs, and only this computer can reach it.

#[path = "../tests/common/names.rs"]
mod names;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use cybermind_server::adapters::http::{router, serve};
use cybermind_server::adapters::logging::subscriber;
use cybermind_server::adapters::postgres::Postgres;
use cybermind_server::assemble;
use cybermind_server::domain::limits::Capacity;
use cybermind_server::domain::refusal::Outage;
use tokio::net::TcpListener;
use tracing::Level;

/// Where `trunk serve` has the web app.
const WEB_APP: &str = "http://127.0.0.1:8080";

#[tokio::main]
async fn main() -> Result<()> {
    let url = std::env::var("CYBERMIND_DATABASE_URL");
    let url = url.context("CYBERMIND_DATABASE_URL is missing: the address of PostgreSQL")?;
    let port = std::env::args().nth(1).unwrap_or_else(|| "8787".to_owned());
    let port: u16 = port.parse().context("the argument is no port")?;
    tracing::subscriber::set_global_default(subscriber(Level::WARN, std::io::stderr))?;

    let database = Postgres::connect(&url, 20).await.map_err(describe)?;
    let relations = Arc::new(database.clone());
    let names = Arc::new(names::Names);
    let server = assemble(&database, names, relations, Capacity::default()).await;
    let app = router(server.map_err(describe)?, database, &[WEB_APP.to_owned()]);
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(address).await?;
    println!("Anyone on this computer can sign in: http://{address}");
    serve(listener, app, std::future::pending()).await;
    Ok(())
}

fn describe(outage: Outage) -> anyhow::Error {
    anyhow!("{}: {}", outage.service, outage.cause)
}
