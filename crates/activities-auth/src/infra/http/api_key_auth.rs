//! API-key authentication for the public API.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{Request, State},
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{ALLOW, AUTHORIZATION, RETRY_AFTER, WWW_AUTHENTICATE},
    },
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::Utc;

use crate::{
    domain::api_key::{APIKeyValue, APIPermission, IAPIKeyService},
    infra::http::{AuthenticatedApiKey, AuthenticatedUser, rate_limit::KeyedRateLimitStore},
};

pub const DEFAULT_API_KEY_RATE_LIMIT: u32 = 120;
pub const DEFAULT_API_KEY_RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub struct ApiKeyAuthState<AK> {
    service: Arc<AK>,
    rate_limit: KeyedRateLimitStore<String>,
    rate_limit_limit: u32,
    rate_limit_window: Duration,
}

impl<AK> ApiKeyAuthState<AK> {
    pub fn new(service: AK) -> Self {
        Self::with_rate_limit(
            service,
            DEFAULT_API_KEY_RATE_LIMIT,
            DEFAULT_API_KEY_RATE_LIMIT_WINDOW,
        )
    }

    pub fn with_rate_limit(service: AK, limit: u32, window: Duration) -> Self {
        Self {
            service: Arc::new(service),
            rate_limit: KeyedRateLimitStore::new(),
            rate_limit_limit: limit,
            rate_limit_window: window,
        }
    }
}

/// Authenticates public API requests with `Authorization: ApiKey-v1 <key>`.
///
/// The middleware intentionally ignores cookies: public endpoints must not be reachable with a
/// browser session.
pub async fn api_key_auth_middleware<AK>(
    State(state): State<ApiKeyAuthState<AK>>,
    mut request: Request,
    next: Next,
) -> Response
where
    AK: IAPIKeyService,
{
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    let Some(required) = required_permission(&method) else {
        return method_not_allowed();
    };

    let Some(token) = api_key_token(request.headers()) else {
        return unauthorized();
    };

    let key = match state
        .service
        .match_value_to_key(APIKeyValue::from(token))
        .await
    {
        Ok(key) => key,
        Err(err) => {
            tracing::debug!(error = %err, "API key authentication failed");
            return unauthorized();
        }
    };

    if !key.permission().allows(required) {
        tracing::debug!(
            key_id = key.id().as_str(),
            "API key does not allow this operation"
        );
        return StatusCode::FORBIDDEN.into_response();
    }

    if !state
        .rate_limit
        .is_allowed(
            key.id().as_str().to_string(),
            state.rate_limit_limit,
            state.rate_limit_window,
        )
        .await
    {
        return rate_limited(state.rate_limit_window);
    }

    let key_id = key.id().clone();
    let key_permission = *key.permission();

    request
        .extensions_mut()
        .insert(AuthenticatedUser::new(key.user().clone()));
    request
        .extensions_mut()
        .insert(AuthenticatedApiKey::new(key_id.clone(), key_permission));

    let response = next.run(request).await;

    if is_mutating(&method) && response.status().is_success() {
        let service = state.service.clone();
        let activity = format!("{method} {path}");

        tokio::spawn(async move {
            if let Err(err) = service
                .log_key_activity(&key_id, activity, Utc::now())
                .await
            {
                tracing::warn!(error = %err, "Failed to record API key activity");
            }
        });
    }

    response
}

fn required_permission(method: &Method) -> Option<APIPermission> {
    match *method {
        Method::GET | Method::HEAD | Method::QUERY => Some(APIPermission::Read),
        Method::POST | Method::PUT | Method::PATCH => Some(APIPermission::Write),
        Method::DELETE => Some(APIPermission::Delete),
        _ => None,
    }
}

fn is_mutating(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn api_key_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;

    if !scheme.eq_ignore_ascii_case("ApiKey-v1") {
        return None;
    }

    let token = token.trim();
    if token.is_empty() || token.contains(char::is_whitespace) {
        return None;
    }

    Some(token)
}

fn unauthorized() -> Response {
    let mut response = StatusCode::UNAUTHORIZED.into_response();
    response.headers_mut().insert(
        WWW_AUTHENTICATE,
        HeaderValue::from_static("ApiKey-v1 realm=\"activities\""),
    );
    response
}

fn method_not_allowed() -> Response {
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    response.headers_mut().insert(
        ALLOW,
        HeaderValue::from_static("GET, HEAD, QUERY, POST, PUT, PATCH, DELETE"),
    );
    response
}

fn rate_limited(window: Duration) -> Response {
    let retry_after = window.as_secs().max(1).to_string();
    let mut response = StatusCode::TOO_MANY_REQUESTS.into_response();

    if let Ok(value) = HeaderValue::from_str(&retry_after) {
        response.headers_mut().insert(RETRY_AFTER, value);
    }

    response
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::{
        Extension, Router,
        http::{Method, StatusCode, header::WWW_AUTHENTICATE},
        middleware::from_fn_with_state,
        routing::any,
    };
    use axum_test::TestServer;
    use chrono::{TimeDelta, Utc};

    use activities_core::domain::shared::UserId;

    use crate::{
        domain::{
            api_key::{
                APIKeyError, APIKeyId, APIPermission, HashedAPIKey, HashedAPIKeyValue,
                MaskedAPIKeyValue,
            },
            test_utils::MockAPIKeyService,
        },
        infra::http::{
            AuthenticatedApiKey, AuthenticatedUser,
            api_key_auth::{ApiKeyAuthState, api_key_auth_middleware},
        },
    };

    fn hashed_key(permission: APIPermission) -> HashedAPIKey {
        HashedAPIKey::new(
            UserId::from("user-1"),
            APIKeyId::from("key-1"),
            "test key".to_string(),
            permission,
            HashedAPIKeyValue::new("hash".to_string()),
            MaskedAPIKeyValue::new("abc***xyz".to_string()),
            Some(Utc::now() + TimeDelta::days(30)),
            None,
        )
    }

    async fn handler(
        Extension(user): Extension<AuthenticatedUser>,
        Extension(key): Extension<AuthenticatedApiKey>,
    ) -> String {
        format!("{}:{}", user.user(), key.id().as_str())
    }

    fn app(service: MockAPIKeyService, limit: u32) -> TestServer {
        let state = ApiKeyAuthState::with_rate_limit(service, limit, Duration::from_secs(60));

        let app = Router::new()
            .route("/", any(handler))
            .route_layer(from_fn_with_state(state, api_key_auth_middleware));
        TestServer::new(app)
    }

    fn service_returning(key: HashedAPIKey) -> MockAPIKeyService {
        let mut service = MockAPIKeyService::new();
        service
            .expect_match_value_to_key()
            .returning(move |_| Ok(key.clone()));
        service
    }

    #[tokio::test]
    async fn missing_authorization_header_is_unauthorized() {
        let mut service = MockAPIKeyService::new();
        service.expect_match_value_to_key().times(0);
        let server = app(service, 10);

        let response = server.get("/").await;

        response.assert_status(StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers()[WWW_AUTHENTICATE],
            "ApiKey-v1 realm=\"activities\""
        );
    }

    #[tokio::test]
    async fn non_api_key_scheme_is_unauthorized() {
        let mut service = MockAPIKeyService::new();
        service.expect_match_value_to_key().times(0);
        let server = app(service, 10);

        for value in ["Basic abc", "Bearer abc"] {
            let response = server.get("/").add_header("authorization", value).await;

            response.assert_status(StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn unknown_key_is_unauthorized() {
        let mut service = MockAPIKeyService::new();
        service
            .expect_match_value_to_key()
            .returning(|_| Err(APIKeyError::KeyDoesNotExist));
        let server = app(service, 10);

        let response = server
            .get("/")
            .add_header("authorization", "ApiKey-v1 nope")
            .await;

        response.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn read_key_can_read_and_gets_both_extensions() {
        let server = app(service_returning(hashed_key(APIPermission::Read)), 10);

        let response = server
            .get("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::OK);
        response.assert_text("user-1:key-1");
    }

    #[tokio::test]
    async fn read_key_cannot_write_or_delete() {
        let server = app(service_returning(hashed_key(APIPermission::Read)), 10);

        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            let response = server
                .method(method.clone(), "/")
                .add_header("authorization", "ApiKey-v1 test-token")
                .await;

            response.assert_status(StatusCode::FORBIDDEN);
        }
    }

    #[tokio::test]
    async fn write_key_can_read_and_write_but_not_delete() {
        let server = app(service_returning(hashed_key(APIPermission::Write)), 10);

        for method in [Method::GET, Method::POST, Method::PUT, Method::PATCH] {
            let response = server
                .method(method.clone(), "/")
                .add_header("authorization", "ApiKey-v1 test-token")
                .await;

            response.assert_status(StatusCode::OK);
        }

        let response = server
            .delete("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;
        response.assert_status(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn delete_key_can_delete() {
        let server = app(service_returning(hashed_key(APIPermission::Delete)), 10);

        let response = server
            .delete("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::OK);
    }

    #[tokio::test]
    async fn query_requires_read_permission() {
        let server = app(service_returning(hashed_key(APIPermission::Read)), 10);

        let response = server
            .method(Method::QUERY, "/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::OK);
    }

    #[tokio::test]
    async fn requests_are_rate_limited_per_key() {
        let mut service = service_returning(hashed_key(APIPermission::Write));
        service
            .expect_log_key_activity()
            .returning(|_, _, _| Ok(()));
        let server = app(service, 1);

        let first = server
            .post("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;
        first.assert_status(StatusCode::OK);

        let second = server
            .post("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;
        second.assert_status(StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(second.headers()["retry-after"], "60");
    }

    #[tokio::test]
    async fn mutating_requests_are_logged() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

        let mut service = service_returning(hashed_key(APIPermission::Write));
        service
            .expect_log_key_activity()
            .times(1)
            .returning(move |key, activity, _| {
                let _ = tx.send((key.clone(), activity.clone()));
                Ok(())
            });

        let server = app(service, 10);
        server
            .post("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await
            .assert_status(StatusCode::OK);

        let (key, activity) = tokio::time::timeout(Duration::from_secs(1), rx.recv())
            .await
            .expect("activity should be logged")
            .expect("activity should be sent");

        assert_eq!(key, APIKeyId::from("key-1"));
        assert_eq!(activity, "POST /");
    }

    #[tokio::test]
    async fn read_requests_are_not_logged() {
        let mut service = service_returning(hashed_key(APIPermission::Read));
        service.expect_log_key_activity().times(0);

        let server = app(service, 10);
        server
            .get("/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await
            .assert_status(StatusCode::OK);
    }

    #[tokio::test]
    async fn unsupported_methods_are_rejected() {
        let mut service = MockAPIKeyService::new();
        service.expect_match_value_to_key().times(0);
        let server = app(service, 10);

        let response = server
            .method(Method::OPTIONS, "/")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::METHOD_NOT_ALLOWED);
    }
}
