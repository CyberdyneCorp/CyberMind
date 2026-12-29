//! Requests over HTTP. `PROTOCOL.md` describes them.

mod access;
mod comments;
mod input;
mod large;
mod live;
mod maps;
mod serve;

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use serde_json::json;
use tokio::time::timeout;
use tower_http::cors::CorsLayer;

use super::postgres::Postgres;
use crate::application::Server;
use crate::domain::limits::{MAX_JSON, MAX_REQUEST_TIME, MAX_TRANSFER_TIME};
use crate::domain::refusal::{Outage, Refusal};

pub use serve::serve;

type Shared = State<Arc<Server>>;

/// All requests that the server answers. `web_origins` are the pages that may
/// send them from a browser.
pub fn router(server: Arc<Server>, database: Postgres, web_origins: &[String]) -> Router {
    let short = Router::new()
        .route("/v1/maps/{map}", delete(maps::delete))
        .route("/v1/maps/{map}/stop", post(maps::stop))
        .route("/v1/maps/{map}/access", get(access::show))
        .route(
            "/v1/maps/{map}/access/people/{user}",
            put(access::grant_person).delete(access::withdraw_person),
        )
        .route(
            "/v1/maps/{map}/access/organizations/{organization}",
            put(access::grant_organization).delete(access::withdraw_organization),
        )
        .route("/v1/maps/{map}/owner", put(access::hand_over))
        .route("/v1/maps/{map}/people", get(access::people))
        .route("/v1/maps/{map}/invitations", post(access::invite))
        .route(
            "/v1/maps/{map}/invitations/{invitation}",
            delete(access::withdraw_invitation),
        )
        .route("/v1/invitations/accept", post(access::accept))
        .route(
            "/v1/maps/{map}/threads",
            get(comments::threads).post(comments::start),
        )
        .route("/v1/maps/{map}/threads/seen", put(comments::set_seen))
        .route(
            "/v1/maps/{map}/threads/{thread}/comments",
            post(comments::reply),
        )
        .route(
            "/v1/maps/{map}/threads/{thread}/resolved",
            put(comments::resolve),
        )
        .route(
            "/v1/maps/{map}/comments/{comment}",
            patch(comments::change).delete(comments::delete),
        )
        .route("/v1/maps/{map}/live", get(live::open))
        .layer(DefaultBodyLimit::max(MAX_JSON))
        .layer(middleware::from_fn(end_short));
    // These read the body themselves, after they know who sends it.
    let long = Router::new()
        .route("/v1/maps", post(maps::share))
        .route("/v1/maps/{map}/changes", post(maps::change))
        .route(
            "/v1/maps/{map}/files/{digest}",
            put(maps::put_file).get(maps::file),
        )
        .layer(DefaultBodyLimit::disable())
        .layer(middleware::from_fn(end_long));
    let health = Router::new()
        .route("/health", get(health))
        .with_state(database);
    short
        .merge(long)
        .with_state(server)
        .fallback(|| async { Refusal::Unknown })
        .layer(cors(web_origins))
        .merge(health)
        .layer(middleware::from_fn(finish))
}

fn cors(web_origins: &[String]) -> CorsLayer {
    let origins = web_origins.iter();
    let origins: Vec<HeaderValue> = origins.filter_map(|origin| origin.parse().ok()).collect();
    CorsLayer::new()
        .allow_origin(origins)
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
}

async fn end_short(request: Request, next: Next) -> Response {
    end(MAX_REQUEST_TIME, request, next).await
}

async fn end_long(request: Request, next: Next) -> Response {
    end(MAX_TRANSFER_TIME, request, next).await
}

/// Answers in a task of its own, which goes on when the client hangs up. So
/// nothing that has several steps ends after the first one.
async fn end(after: std::time::Duration, request: Request, next: Next) -> Response {
    let answer = tokio::spawn(timeout(after, next.run(request))).await;
    let cause = match answer {
        Ok(Ok(response)) => return response,
        Ok(Err(_)) => "it took too long",
        Err(_) => "it failed",
    };
    Refusal::from(Outage::new("request", cause)).into_response()
}

/// Adds what all answers have, and writes the log. It names the route and not
/// the address, which can hold ids of people.
async fn finish(route: Option<MatchedPath>, request: Request, next: Next) -> Response {
    let start = Instant::now();
    let method = request.method().clone();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let fixed: [(HeaderName, &str); 2] = [
        (CACHE_CONTROL, "no-store"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    for (name, value) in fixed {
        headers.insert(name, HeaderValue::from_static(value));
    }
    let route = route.as_ref().map_or("unknown", MatchedPath::as_str);
    let status = response.status().as_u16();
    let milliseconds = start.elapsed().as_millis() as u64;
    if route != "/health" {
        tracing::info!(%method, route, status, milliseconds, "request");
    }
    response
}

async fn health(State(database): State<Postgres>) -> Response {
    match database.check().await {
        Ok(()) => Json(json!({ "status": "ok" })).into_response(),
        Err(outage) => Refusal::from(outage).into_response(),
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let status = match &self {
            Refusal::SignedOut => StatusCode::UNAUTHORIZED,
            Refusal::Unknown | Refusal::InvitationUnusable => StatusCode::NOT_FOUND,
            Refusal::NotAllowed | Refusal::AddressNotVerified => StatusCode::FORBIDDEN,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::UnknownPerson => StatusCode::UNPROCESSABLE_ENTITY,
            Refusal::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Refusal::TooMany => StatusCode::TOO_MANY_REQUESTS,
            Refusal::Missing(_) => StatusCode::CONFLICT,
            Refusal::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        };
        log(&self);
        (status, Json(describe(&self))).into_response()
    }
}

/// The body of a refusal, also within messages of a connection.
fn describe(refusal: &Refusal) -> serde_json::Value {
    match refusal {
        Refusal::Missing(version) => {
            json!({ "error": refusal.code(), "version": BASE64_STANDARD.encode(version) })
        }
        _ => json!({ "error": refusal.code() }),
    }
}

fn log(refusal: &Refusal) {
    if let Refusal::Unavailable(outage) = refusal {
        tracing::error!(
            service = outage.service,
            cause = outage.cause,
            "unavailable"
        );
    }
}
