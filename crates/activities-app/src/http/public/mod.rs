//! Public, API-key-authenticated HTTP API mounted at `/api/v1`.

mod error;

pub use error::{api_v1_error_envelope, api_v1_no_store};

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};

use crate::{
    domain::{
        activity::ports::IActivityService, preferences::ports::IPreferencesService,
        search::ports::ISearchService, training::ports::ITrainingService,
    },
    parser::ParseFile,
};

use super::{
    AppState,
    handlers::{
        create_standalone_activity, delete_activity, get_activity, get_all_raw_activities,
        get_default_activity_metrics, get_raw_activity, list_activities, patch_activity,
        upload_activities,
    },
    search_routes,
};

fn activity_routes<AS, PF, TMS, PS>(state: AppState<AS, PF, TMS, PS>) -> Router
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
{
    Router::new()
        .route(
            "/activities",
            get(list_activities::<AS, PF, TMS, PS>)
                .post(upload_activities::<AS, PF, TMS, PS>)
                .route_layer(DefaultBodyLimit::max(1024 * 1024 * 1024)),
        )
        .route(
            "/activities/standalone",
            post(create_standalone_activity::<AS, PF, TMS, PS>),
        )
        .route(
            "/activities/default-metrics",
            get(get_default_activity_metrics),
        )
        .route(
            "/activities/export",
            get(get_all_raw_activities::<AS, PF, TMS, PS>),
        )
        .route(
            "/activities/{activity_id}",
            get(get_activity::<AS, PF, TMS, PS>)
                .patch(patch_activity::<AS, PF, TMS, PS>)
                .delete(delete_activity::<AS, PF, TMS, PS>),
        )
        .route(
            "/activities/{activity_id}/raw",
            get(get_raw_activity::<AS, PF, TMS, PS>),
        )
        .with_state(state)
}

/// Builds the `/api/v1` router. Authentication and response normalization are
/// applied by the caller, so the routes stay reusable in tests.
pub fn routes<AS, PF, TMS, PS, SS>(state: AppState<AS, PF, TMS, PS>, search_service: SS) -> Router
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
    SS: ISearchService,
{
    Router::new()
        .merge(activity_routes(state))
        .merge(search_routes(search_service))
        .fallback(error::not_found)
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use axum::{Router, http::StatusCode, middleware::from_fn_with_state};
    use axum_test::TestServer;
    use chrono::{TimeDelta, Utc};
    use serde_json::json;

    use activities_auth::{
        domain::{
            api_key::{
                APIKeyId, APIPermission, HashedAPIKey, HashedAPIKeyValue, MaskedAPIKeyValue,
            },
            test_utils::MockAPIKeyService,
        },
        infra::http::{ApiKeyAuthState, api_key_auth_middleware},
    };
    use activities_core::domain::{
        activity::services::test_utils::MockActivityService,
        preferences::services::tests_utils::MockPreferencesService,
        search::ports::search_test_utils::MockSearchService, shared::UserId,
        training::services::test_utils::MockTrainingService,
    };

    use crate::{
        http::{
            AppState,
            public::{api_v1_error_envelope, api_v1_no_store, routes},
        },
        parser::test_utils::MockFileParser,
    };

    fn hashed_key(permission: APIPermission) -> HashedAPIKey {
        HashedAPIKey::new(
            UserId::default(),
            APIKeyId::from("key-1"),
            "test key".to_string(),
            permission,
            HashedAPIKeyValue::new("hash".to_string()),
            MaskedAPIKeyValue::new("act***xyz".to_string()),
            Some(Utc::now() + TimeDelta::days(30)),
            None,
        )
    }

    fn app(activity_service: MockActivityService, permission: APIPermission) -> TestServer {
        let state = AppState {
            activity_service: Arc::new(activity_service),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(MockTrainingService::test_default()),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        let mut keys = MockAPIKeyService::new();
        keys.expect_match_value_to_key()
            .returning(move |_| Ok(hashed_key(permission)));

        let router = Router::new()
            .nest("/api/v1", routes(state, MockSearchService::new()))
            .route_layer(from_fn_with_state(
                ApiKeyAuthState::with_rate_limit(keys, 100, Duration::from_secs(60)),
                api_key_auth_middleware,
            ))
            .layer(axum::middleware::from_fn(api_v1_no_store))
            .layer(axum::middleware::from_fn(api_v1_error_envelope));

        TestServer::new(router)
    }

    #[tokio::test]
    async fn list_activities_is_available_with_a_read_key() {
        let mut activity_service = MockActivityService::new();
        activity_service
            .expect_list_activities_with_metrics()
            .times(1)
            .withf(|user, _, _| user == &UserId::default())
            .returning(|_, _, _| Ok(vec![]));

        let server = app(activity_service, APIPermission::Read);
        let response = server
            .get("/api/v1/activities")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status_ok();
        response.assert_json(&json!([]));
        assert_eq!(response.headers()["cache-control"], "no-store");
    }

    #[tokio::test]
    async fn read_keys_cannot_create_activities() {
        let server = app(MockActivityService::new(), APIPermission::Read);
        let response = server
            .post("/api/v1/activities")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::FORBIDDEN);
        response.assert_json(&json!({
            "error": {
                "code": "forbidden",
                "message": "Insufficient permission"
            }
        }));
    }

    #[tokio::test]
    async fn write_keys_cannot_delete_activities() {
        let server = app(MockActivityService::new(), APIPermission::Write);
        let response = server
            .delete("/api/v1/activities/activity-1")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn unauthenticated_requests_are_rejected_with_the_envelope() {
        let server = app(MockActivityService::new(), APIPermission::Read);
        let response = server.get("/api/v1/activities").await;

        response.assert_status(StatusCode::UNAUTHORIZED);
        response.assert_json(&json!({
            "error": {
                "code": "unauthorized",
                "message": "Authentication required"
            }
        }));
        assert_eq!(
            response.headers()["www-authenticate"],
            "ApiKey-v1 realm=\"activities\""
        );
    }

    #[tokio::test]
    async fn session_cookies_are_not_accepted() {
        let server = app(MockActivityService::new(), APIPermission::Read);
        let response = server
            .get("/api/v1/activities")
            .add_header("cookie", "session_token=valid-session")
            .await;

        response.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn unknown_v1_paths_return_a_json_404() {
        let server = app(MockActivityService::new(), APIPermission::Read);
        let response = server
            .get("/api/v1/does-not-exist")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::NOT_FOUND);
        response.assert_json(&json!({
            "error": {
                "code": "not_found",
                "message": "Resource not found"
            }
        }));
    }

    #[tokio::test]
    async fn static_activity_routes_take_precedence_over_the_id_route() {
        let server = app(MockActivityService::new(), APIPermission::Read);
        let response = server
            .get("/api/v1/activities/default-metrics")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status_ok();
        assert!(response.json::<serde_json::Value>().is_array());
    }
}
