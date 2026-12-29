use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use cybermind_sync::MAX_STATE;
use serde_json::{Value, json};

use super::input::{Ids, SignedIn, read};
use super::{Shared, large};
use crate::application::quotas::Use;
use crate::domain::MapId;
use crate::domain::limits::MAX_FILE;
use crate::domain::refusal::Refusal;

pub async fn share(
    State(server): Shared,
    SignedIn(person): SignedIn,
    body: Body,
) -> Result<(StatusCode, Json<Value>), Refusal> {
    let _held = server.hold(&person, Use::Upload)?;
    let state = read(body, MAX_STATE).await?;
    let map = server.share(&person, state).await?;
    tracing::info!(%map, "a map was shared");
    Ok((StatusCode::CREATED, Json(json!({ "map": map }))))
}

pub async fn change(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
    body: Body,
) -> Result<StatusCode, Refusal> {
    server.may_edit(&person, map).await?;
    let _held = server.hold(&person, Use::Upload)?;
    let update = read(body, MAX_STATE).await?;
    server.change(&person, map, update).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn stop(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
) -> Result<StatusCode, Refusal> {
    server.stop_sharing(&person, map).await?;
    tracing::info!(%map, "a map is no longer shared");
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids(map): Ids<MapId>,
) -> Result<StatusCode, Refusal> {
    server.delete_map(&person, map).await?;
    tracing::info!(%map, "a map was deleted");
    Ok(StatusCode::NO_CONTENT)
}

pub async fn put_file(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, digest)): Ids<(MapId, String)>,
    body: Body,
) -> Result<StatusCode, Refusal> {
    let digest = parse_digest(&digest).ok_or(Refusal::Invalid)?;
    server.may_edit(&person, map).await?;
    let _held = server.hold(&person, Use::Upload)?;
    let data = read(body, MAX_FILE).await?;
    server.put_file(&person, map, digest, data).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn file(
    State(server): Shared,
    SignedIn(person): SignedIn,
    Ids((map, digest)): Ids<(MapId, String)>,
) -> Result<Response, Refusal> {
    let digest = parse_digest(&digest).ok_or(Refusal::Unknown)?;
    let held = server.hold(&person, Use::Download)?;
    let file = server.file(&person, map, digest).await?;
    // Whatever it is, a browser must not open it as a page.
    let headers = [
        (CONTENT_TYPE, "application/octet-stream".to_owned()),
        (CONTENT_DISPOSITION, "attachment".to_owned()),
        (CONTENT_LENGTH, file.size.to_string()),
    ];
    Ok((headers, large::file(file, held)).into_response())
}

/// 64 digits, as `cybermind_sync::Digest` writes them.
fn parse_digest(text: &str) -> Option<[u8; 32]> {
    let is_plain = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if text.len() != 64 || !text.bytes().all(is_plain) {
        return None;
    }
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * index..2 * index + 2], 16).ok()?;
    }
    Some(digest)
}

#[cfg(test)]
mod tests {
    use cybermind_sync::Digest;

    use super::*;

    #[test]
    fn digests_have_one_form() {
        let digest = Digest::of(b"a file");
        let text = digest.to_string();
        assert_eq!(parse_digest(&text), Some(digest.0));
        for bad in ["", "12", &text.to_uppercase(), &text[1..], &"é".repeat(32)] {
            assert_eq!(parse_digest(bad), None, "{bad}");
        }
    }
}
