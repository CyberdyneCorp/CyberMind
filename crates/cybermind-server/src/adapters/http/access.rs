use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::Shared;
use super::input::{Ids, Input, SignedIn};
use crate::application::access::Access;
use crate::domain::MapId;
use crate::domain::person::{OrganizationId, Profile, Subject, UserId, is_id};
use crate::domain::refusal::Refusal;
use crate::domain::role::Role;

#[derive(Deserialize)]
pub struct RoleInput {
    role: Role,
}

#[derive(Deserialize)]
pub struct OwnerInput {
    user: UserId,
}

#[derive(Deserialize)]
pub struct InvitationInput {
    address: String,
    role: Role,
}

#[derive(Deserialize)]
pub struct SecretInput {
    secret: String,
}

/// Ids that nobody can have belong to nobody.
fn known(id: String) -> Result<String, Refusal> {
    let is_usable = is_id(&id);
    is_usable.then_some(id).ok_or(Refusal::UnknownPerson)
}

fn user(id: String) -> Result<Subject, Refusal> {
    Ok(Subject::User(UserId(known(id)?)))
}

fn organization(id: String) -> Result<Subject, Refusal> {
    Ok(Subject::Organization(OrganizationId(known(id)?)))
}

pub async fn show(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
) -> Result<Json<Access>, Refusal> {
    server.access(&person, map).await.map(Json)
}

pub async fn people(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
) -> Result<Json<Vec<Profile>>, Refusal> {
    server.people(&person, map).await.map(Json)
}

pub async fn grant_person(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, id)): Ids<(MapId, String)>,
    Input(input): Input<RoleInput>,
) -> Result<StatusCode, Refusal> {
    server.grant(&person, map, user(id)?, input.role).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn withdraw_person(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, id)): Ids<(MapId, String)>,
) -> Result<StatusCode, Refusal> {
    server.withdraw(&person, map, user(id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn grant_organization(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, id)): Ids<(MapId, String)>,
    Input(input): Input<RoleInput>,
) -> Result<StatusCode, Refusal> {
    let subject = organization(id)?;
    server.grant(&person, map, subject, input.role).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn withdraw_organization(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, id)): Ids<(MapId, String)>,
) -> Result<StatusCode, Refusal> {
    server.withdraw(&person, map, organization(id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn hand_over(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
    Input(input): Input<OwnerInput>,
) -> Result<StatusCode, Refusal> {
    server.hand_over(&person, map, &input.user).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn invite(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
    Input(input): Input<InvitationInput>,
) -> Result<(StatusCode, Json<Value>), Refusal> {
    let invited = server.invite(&person, map, &input.address, input.role);
    let (invitation, secret) = invited.await?;
    tracing::info!(%map, invitation = %invitation.id, "someone was invited");
    let answer = json!({ "invitation": invitation, "secret": secret.text() });
    Ok((StatusCode::CREATED, Json(answer)))
}

pub async fn withdraw_invitation(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, invitation)): Ids<(MapId, Uuid)>,
) -> Result<StatusCode, Refusal> {
    let withdrawn = server.withdraw_invitation(&person, map, invitation);
    withdrawn.await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn accept(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Input(input): Input<SecretInput>,
) -> Result<Json<Value>, Refusal> {
    let (map, role) = server.accept(&person, &input.secret).await?;
    Ok(Json(json!({ "map": map, "role": role })))
}
