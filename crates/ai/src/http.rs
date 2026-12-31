//! What both providers share: a careful HTTP client and one way to read errors.

use crate::AiError;
use reqwest::{Client, RequestBuilder, StatusCode, redirect};
use serde_json::Value;
use std::time::Duration;

/// Never follows redirects, so a key or text can't be passed on to another site.
pub fn client(timeout: Duration, use_proxy: bool) -> Client {
    let mut builder = Client::builder()
        .timeout(timeout)
        .redirect(redirect::Policy::none());
    if !use_proxy {
        builder = builder.no_proxy();
    }
    builder.build().expect("Windows provides TLS")
}

pub async fn send(request: RequestBuilder) -> Result<Value, AiError> {
    let response = request.send().await.map_err(connection_error)?;
    let status = response.status();
    let body = response.bytes().await.map_err(connection_error)?;
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    if status.is_success() {
        return Ok(body);
    }
    Err(match status {
        // Gemini answers a bad key with 400, not 401.
        StatusCode::BAD_REQUEST if is_bad_key(&body) => AiError::BadKey,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => AiError::BadKey,
        StatusCode::NOT_FOUND => AiError::ModelMissing,
        StatusCode::TOO_MANY_REQUESTS => AiError::LimitReached,
        s if s.is_server_error() => AiError::Busy,
        _ => AiError::Unusable,
    })
}

fn is_bad_key(body: &Value) -> bool {
    body["error"]["details"]
        .as_array()
        .is_some_and(|details| details.iter().any(|d| d["reason"] == "API_KEY_INVALID"))
}

fn connection_error(error: reqwest::Error) -> AiError {
    if error.is_builder() {
        // The key has characters that can't be sent.
        AiError::BadKey
    } else if error.is_timeout() {
        AiError::TimedOut
    } else {
        AiError::Offline
    }
}
