//! Starts the server with settings from the environment.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use cybermind_server::adapters::http::{router, serve};
use cybermind_server::adapters::logging::subscriber;
use cybermind_server::adapters::openid::{OpenId, Patience};
use cybermind_server::adapters::postgres::Postgres;
use cybermind_server::adapters::settings::Settings;
use cybermind_server::application::Server;
use cybermind_server::application::messages::News;
use cybermind_server::assemble;
use cybermind_server::domain::refusal::Outage;
use tokio::net::TcpListener;

const HELP: &str = "cybermind-server          starts the server
cybermind-server health   asks a running server whether it works

The README of the crate lists the settings in the environment.";

/// Longest wait for the maps to close once the connections are over.
const LAST_WORDS: Duration = Duration::from_secs(1);

#[tokio::main]
async fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments[..] {
        [] => run().await,
        ["health"] => check_health().await,
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("{error:#}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn run() -> Result<()> {
    let settings = Settings::from_env()?;
    tracing::subscriber::set_global_default(subscriber(settings.log, std::io::stdout))?;
    let database = Postgres::connect(&settings.database_url, settings.database_connections);
    let database = database.await.map_err(describe)?;
    let server = start(&settings, &database).await.map_err(describe)?;
    let listener = TcpListener::bind(settings.listen).await;
    let listener = listener.with_context(|| format!("{} is not free", settings.listen))?;
    tracing::info!(address = %settings.listen, version = env!("CARGO_PKG_VERSION"), "started");
    let app = router(server.clone(), database, &settings.web_origins);
    serve(listener, app, until_stopped(server.clone())).await;
    let _ = tokio::time::timeout(LAST_WORDS, until_empty(&server)).await;
    tracing::info!("stopped");
    Ok(())
}

async fn start(settings: &Settings, database: &Postgres) -> Result<Arc<Server>, Outage> {
    let identity = OpenId::new(
        &settings.issuer,
        &settings.audience,
        &settings.organization_claim,
        Patience::default(),
    )?;
    let relations = Arc::new(database.clone());
    assemble(database, Arc::new(identity), relations, settings.capacity).await
}

fn describe(outage: Outage) -> anyhow::Error {
    anyhow::anyhow!("{}: {}", outage.service, outage.cause)
}

/// Waits for the signal to stop, and then tells everyone to connect again.
async fn until_stopped(server: Arc<Server>) {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = interrupt => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => drop(interrupt.await),
        }
    }
    #[cfg(not(unix))]
    drop(interrupt.await);
    server.rooms().tell_all(News::Reconnect);
}

/// Waits until the rooms have told everyone.
async fn until_empty(server: &Server) {
    while server.rooms().count() > 0 {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// For containers without other programs.
async fn check_health() -> Result<()> {
    let settings = Settings::from_env()?;
    let address = format!("http://127.0.0.1:{}/health", settings.listen.port());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()?;
    let status = client.get(address).send().await?.status();
    ensure!(status.is_success(), "the server answers {status}");
    Ok(())
}
