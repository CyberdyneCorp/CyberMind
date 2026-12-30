//! Answers that can be large. Someone who reads them slowly, or not at all,
//! must not fill the memory with them.

use std::io;
use std::time::Duration;

use axum::body::Body;
use bytes::Bytes;
use futures_util::{Stream, StreamExt, TryStreamExt, stream};
use tokio::time::Instant;

use crate::application::maps::StoredFile;
use crate::application::quotas::Held;
use crate::domain::refusal::Outage;

/// Longest wait for a client to take a short message.
const SEND_TIME: Duration = Duration::from_secs(10);
/// Slower lines cannot be used.
const BYTES_PER_SECOND: usize = 50_000;
/// Bytes that are passed on at once.
const PIECE: usize = 64 * 1024;

/// Longest time to send so many bytes.
pub fn send_time(size: usize) -> Duration {
    SEND_TIME + Duration::from_secs((size / BYTES_PER_SECOND) as u64)
}

pub fn text(text: Vec<u8>, held: Held) -> Body {
    let (size, mut left) = (text.len(), Bytes::from(text));
    let pieces = std::iter::from_fn(move || {
        let piece = left.split_to(left.len().min(PIECE));
        (!piece.is_empty()).then_some(Ok(piece))
    });
    body(stream::iter(pieces), size, held)
}

/// Reads the next piece when the client has taken the one before.
pub fn file(file: StoredFile, held: Held) -> Body {
    let size = file.size;
    let pieces = stream::try_unfold((file, 0), async |(file, start)| {
        if start >= file.size {
            return Ok(None);
        }
        let piece = file.piece(start).await?;
        let next = start + piece.len();
        Ok(Some((piece, (file, next))))
    });
    body(pieces, size, held)
}

/// `held` counts until all is sent, or the client has gone or was too slow.
fn body(
    pieces: impl Stream<Item = Result<Bytes, Outage>> + Send + 'static,
    size: usize,
    held: Held,
) -> Body {
    let end = Instant::now() + send_time(size);
    let pieces = pieces.map_err(|outage| {
        tracing::error!(
            service = outage.service,
            cause = outage.cause,
            "unavailable"
        );
        io::Error::other(outage.cause)
    });
    Body::from_stream(pieces.map(move |piece| {
        let _held = &held;
        if Instant::now() > end {
            return Err(io::ErrorKind::TimedOut.into());
        }
        piece
    }))
}
