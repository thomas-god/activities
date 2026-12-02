//! Common response handling for the public `/api/v1` API.

use axum::{
    Json,
    body::{Body, to_bytes},
    http::{
        HeaderValue, Method, StatusCode,
        header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE},
    },
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct ApiErrorResponse {
    pub error: ApiErrorBody,
}

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct ApiErrorBody {
    /// Stable, machine-readable error code.
    pub code: String,
    /// Human-readable error message.
    pub message: String,
}

/// Maximum error body inspected by the envelope middleware. Error responses are
/// expected to be small; anything larger falls back to a generic message.
const MAX_ERROR_BODY_SIZE: usize = 64 * 1024;

/// Sets `Cache-Control: no-store` on every public API response.
pub async fn api_v1_no_store(request: axum::extract::Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Normalizes error responses into the stable public API envelope:
///
/// ```json
/// { "error": { "code": "not_found", "message": "Resource not found" } }
/// ```
///
/// Handlers that already returned their own JSON error body keep their message
/// when it follows the legacy `{"error": "..."}` shape.
pub async fn api_v1_error_envelope(request: axum::extract::Request, next: Next) -> Response {
    let is_head = request.method() == Method::HEAD;
    let response = next.run(request).await;

    if response.status().is_success() || response.status().is_redirection() {
        return response;
    }

    let status = response.status();
    let (mut parts, body) = response.into_parts();
    let bytes = to_bytes(body, MAX_ERROR_BODY_SIZE)
        .await
        .unwrap_or_default();
    let message = existing_message(&bytes).unwrap_or_else(|| default_message(status));

    let payload = json!({
        "error": {
            "code": code_for_status(status),
            "message": message,
        }
    });

    parts
        .headers
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    parts.headers.remove(CONTENT_LENGTH);

    let body = if is_head {
        Body::empty()
    } else {
        Body::from(payload.to_string())
    };

    Response::from_parts(parts, body)
}

/// Fallback for unknown `/api/v1/*` paths. The error envelope middleware turns
/// this into the standard JSON 404 body.
pub async fn not_found() -> impl IntoResponse {
    StatusCode::NOT_FOUND
}

/// Fallback for every `/api/v1/*` path when the public API is disabled. The
/// error envelope middleware turns this into the standard JSON body.
pub async fn api_disabled() -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "error": "The public API is disabled on this instance." })),
    )
}

fn existing_message(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }

    let value: Value = serde_json::from_slice(bytes).ok()?;
    let error = value.get("error")?;

    match error {
        Value::String(message) => Some(message.clone()),
        Value::Object(object) => object
            .get("message")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        _ => None,
    }
}

fn code_for_status(status: StatusCode) -> &'static str {
    match status {
        StatusCode::BAD_REQUEST => "bad_request",
        StatusCode::UNAUTHORIZED => "unauthorized",
        StatusCode::FORBIDDEN => "forbidden",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
        StatusCode::UNPROCESSABLE_ENTITY => "unprocessable_entity",
        StatusCode::TOO_MANY_REQUESTS => "too_many_requests",
        StatusCode::SERVICE_UNAVAILABLE => "service_unavailable",
        status if status.is_server_error() => "internal_error",
        _ => "error",
    }
}

fn default_message(status: StatusCode) -> String {
    match status {
        StatusCode::BAD_REQUEST => "Bad request".to_string(),
        StatusCode::UNAUTHORIZED => "Authentication required".to_string(),
        StatusCode::FORBIDDEN => "Insufficient permission".to_string(),
        StatusCode::NOT_FOUND => "Resource not found".to_string(),
        StatusCode::METHOD_NOT_ALLOWED => "Method not allowed".to_string(),
        StatusCode::UNPROCESSABLE_ENTITY => "Unprocessable entity".to_string(),
        StatusCode::TOO_MANY_REQUESTS => "Too many requests".to_string(),
        StatusCode::SERVICE_UNAVAILABLE => "Service unavailable".to_string(),
        status if status.is_server_error() => "Internal server error".to_string(),
        status => status
            .canonical_reason()
            .unwrap_or("Request failed")
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        http::{Method, StatusCode},
        middleware,
        routing::get,
    };
    use axum_test::TestServer;
    use serde_json::json;

    use super::*;

    async fn ad_hoc_error() -> impl IntoResponse {
        (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({ "error": "invalid request shape" })),
        )
    }

    fn app() -> Router {
        Router::new()
            .route("/ok", get(|| async { "ok" }))
            .route("/empty-error", get(|| async { StatusCode::NOT_FOUND }))
            .route("/ad-hoc-error", get(ad_hoc_error))
            .route(
                "/head-error",
                get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
            )
            .layer(middleware::from_fn(api_v1_no_store))
            .layer(middleware::from_fn(api_v1_error_envelope))
    }

    #[tokio::test]
    async fn success_responses_are_untouched_and_have_no_store() {
        let server = TestServer::new(app());
        let response = server.get("/ok").await;

        response.assert_status_ok();
        response.assert_text("ok");
        assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    }

    #[tokio::test]
    async fn empty_errors_are_wrapped_in_the_standard_envelope() {
        let server = TestServer::new(app());
        let response = server.get("/empty-error").await;

        response.assert_status(StatusCode::NOT_FOUND);
        response.assert_json(&json!({
            "error": {
                "code": "not_found",
                "message": "Resource not found"
            }
        }));
        assert_eq!(response.headers()[CONTENT_TYPE], "application/json");
        assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    }

    #[tokio::test]
    async fn legacy_error_messages_are_preserved() {
        let server = TestServer::new(app());
        let response = server.get("/ad-hoc-error").await;

        response.assert_status(StatusCode::BAD_REQUEST);
        response.assert_json(&json!({
            "error": {
                "code": "bad_request",
                "message": "invalid request shape"
            }
        }));
    }

    #[tokio::test]
    async fn head_errors_have_no_body() {
        let server = TestServer::new(app());
        let response = server.method(Method::HEAD, "/head-error").await;

        response.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        assert!(response.text().is_empty());
        assert_eq!(response.headers()[CONTENT_TYPE], "application/json");
    }
}
