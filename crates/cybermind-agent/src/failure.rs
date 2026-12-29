//! What went wrong, in words that help the person at the map.

use anthropic::{ApiErrorKind, CallError, StreamError};
use anyhow::{Error, anyhow};

pub fn call(error: CallError) -> Error {
    match &error {
        CallError::Api(api) => explain(api.kind(), api.message()),
        CallError::Timeout(_) => anyhow!(SLOW),
        CallError::Connection(_) => anyhow!(OFFLINE),
        _ => anyhow!("The request failed: {error}"),
    }
}

pub fn stream(error: StreamError) -> Error {
    match &error {
        StreamError::Event(event) => explain(event.kind(), event.message()),
        StreamError::Timeout(_) => anyhow!(SLOW),
        StreamError::Connection(_) => anyhow!(OFFLINE),
        _ => anyhow!("The answer could not be read: {error}"),
    }
}

const SLOW: &str = "Claude took too long to answer. Try again";
const OFFLINE: &str = "Claude cannot be reached. Check the internet connection";

fn explain(kind: ApiErrorKind, message: Option<&str>) -> Error {
    let message = message.unwrap_or("no reason was given");
    match kind {
        ApiErrorKind::Authentication => anyhow!("The API key was not accepted"),
        ApiErrorKind::PaymentRequired => anyhow!("There is a problem with billing: {message}"),
        ApiErrorKind::PermissionDenied => anyhow!("The API key may not do this: {message}"),
        ApiErrorKind::RateLimit => anyhow!("Too many requests for this API key. Wait a moment"),
        ApiErrorKind::ContentTooLarge => anyhow!("The document or conversation is too large"),
        ApiErrorKind::InternalServerError
        | ApiErrorKind::ServiceUnavailable
        | ApiErrorKind::Overloaded => {
            anyhow!("Claude is overloaded or has a problem. Try again in a minute")
        }
        _ => anyhow!("Claude did not accept the request: {message}"),
    }
}
