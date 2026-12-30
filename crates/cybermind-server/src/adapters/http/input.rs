//! Reads requests. Whatever is wrong with them, the answer has the form of all
//! refusals and does not repeat what was sent.

use std::sync::Arc;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::{FromRequest, FromRequestParts, Path, Request};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use bytes::Bytes;
use serde::de::DeserializeOwned;

use crate::application::Server;
use crate::domain::person::Person;
use crate::domain::refusal::Refusal;

/// Whoever sends the request.
pub struct SignedIn(pub Person);

impl FromRequestParts<Arc<Server>> for SignedIn {
    type Rejection = Refusal;

    async fn from_request_parts(
        parts: &mut Parts,
        server: &Arc<Server>,
    ) -> Result<SignedIn, Refusal> {
        let header = parts.headers.get(AUTHORIZATION);
        let header = header.and_then(|header| header.to_str().ok());
        let (scheme, token) = header
            .and_then(|header| header.split_once(' '))
            .ok_or(Refusal::SignedOut)?;
        if !scheme.eq_ignore_ascii_case("bearer") {
            return Err(Refusal::SignedOut);
        }
        server.sign_in(token.trim()).await.map(SignedIn)
    }
}

/// Parts of the address. Ids that are none belong to nothing.
pub struct Ids<T>(pub T);

impl<T: DeserializeOwned + Send> FromRequestParts<Arc<Server>> for Ids<T> {
    type Rejection = Refusal;

    async fn from_request_parts(
        parts: &mut Parts,
        server: &Arc<Server>,
    ) -> Result<Ids<T>, Refusal> {
        let path = Path::from_request_parts(parts, server).await;
        path.map(|Path(ids)| Ids(ids)).map_err(|_| Refusal::Unknown)
    }
}

/// JSON of limited size.
pub struct Input<T>(pub T);

impl<T: DeserializeOwned> FromRequest<Arc<Server>> for Input<T> {
    type Rejection = Refusal;

    async fn from_request(request: Request, server: &Arc<Server>) -> Result<Input<T>, Refusal> {
        match Json::from_request(request, server).await {
            Ok(Json(input)) => Ok(Input(input)),
            Err(problem) if problem.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                Err(Refusal::TooLarge)
            }
            Err(_) => Err(Refusal::Invalid),
        }
    }
}

/// Reads all of an upload.
pub async fn read(body: Body, limit: usize) -> Result<Bytes, Refusal> {
    // Either it is too large or the sender has gone and hears no answer.
    to_bytes(body, limit).await.map_err(|_| Refusal::TooLarge)
}
