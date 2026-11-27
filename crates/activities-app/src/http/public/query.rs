//! Helpers for routes using the HTTP `QUERY` method.
//!
//! Axum 0.8's `MethodFilter` does not expose `QUERY`, so such routes are
//! mounted with `any(...)` and guarded by this middleware.

use axum::{
    extract::Request,
    http::{HeaderValue, Method, StatusCode, header::ALLOW},
    middleware::Next,
    response::{IntoResponse, Response},
};

/// Rejects every method except `QUERY` with `405 Method Not Allowed`.
pub async fn require_query_method(request: Request, next: Next) -> Response {
    if request.method() != Method::QUERY {
        let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
        response
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static("QUERY"));
        return response;
    }

    next.run(request).await
}
