use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use uuid::Uuid;

use super::input::{Ids, Input, SignedIn};
use super::{Shared, large};
use crate::application::quotas::Use;
use crate::domain::MapId;
use crate::domain::comment::{Comment, Draft, Thread};
use crate::domain::person::UserId;
use crate::domain::refusal::{Outage, Refusal};

#[derive(Deserialize)]
pub struct DraftInput {
    text: String,
    #[serde(default)]
    mentions: Vec<UserId>,
}

impl From<DraftInput> for Draft {
    fn from(input: DraftInput) -> Draft {
        Draft {
            text: input.text,
            mentions: input.mentions,
        }
    }
}

#[derive(Deserialize)]
pub struct ThreadInput {
    part: String,
    #[serde(flatten)]
    draft: DraftInput,
}

#[derive(Deserialize)]
pub struct SeenInput {
    until: i64,
}

#[derive(Deserialize)]
pub struct ResolvedInput {
    resolved: bool,
}

pub async fn threads(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
) -> Result<Response, Refusal> {
    let held = server.hold(&person, Use::Download)?;
    let threads = server.threads(&person, map).await?;
    let text = serde_json::to_vec(&threads).map_err(|error| Outage::new("comments", error))?;
    let headers = [(CONTENT_TYPE, "application/json")];
    Ok((headers, large::text(text, held)).into_response())
}

pub async fn set_seen(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
    Input(input): Input<SeenInput>,
) -> Result<StatusCode, Refusal> {
    server.set_seen(&person, map, input.until).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn start(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
    Input(input): Input<ThreadInput>,
) -> Result<(StatusCode, Json<Thread>), Refusal> {
    let draft = input.draft.into();
    let thread = server.start_thread(&person, map, &input.part, &draft);
    Ok((StatusCode::CREATED, Json(thread.await?)))
}

pub async fn reply(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, thread)): Ids<(MapId, Uuid)>,
    Input(input): Input<DraftInput>,
) -> Result<(StatusCode, Json<Comment>), Refusal> {
    let comment = server.reply(&person, map, thread, &input.into()).await?;
    Ok((StatusCode::CREATED, Json(comment)))
}

pub async fn change(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, comment)): Ids<(MapId, Uuid)>,
    Input(input): Input<DraftInput>,
) -> Result<StatusCode, Refusal> {
    let changed = server
        .change_comment(&person, map, comment, &input.into())
        .await;
    changed.map(|()| StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, comment)): Ids<(MapId, Uuid)>,
) -> Result<StatusCode, Refusal> {
    server.delete_comment(&person, map, comment).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn resolve(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, thread)): Ids<(MapId, Uuid)>,
    Input(input): Input<ResolvedInput>,
) -> Result<StatusCode, Refusal> {
    server.resolve(&person, map, thread, input.resolved).await?;
    Ok(StatusCode::NO_CONTENT)
}
