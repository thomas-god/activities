//! Public, API-key-authenticated HTTP API mounted at `/api/v1`.

mod error;
mod query;

pub use error::{api_v1_error_envelope, api_v1_no_store};

use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware::from_fn,
    routing::{any, get, patch, post},
};

use self::query::require_query_method;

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
        compute_training_metric_values, copy_training_metric, create_standalone_activity,
        create_training_metric, create_training_note, create_training_period, delete_activity,
        delete_hooper_index, delete_training_metric, delete_training_note, delete_training_period,
        delete_weight_and_nutrition, get_active_training_periods, get_activity,
        get_all_raw_activities, get_default_activity_metrics, get_hooper_index, get_raw_activity,
        get_training_metric_templates, get_training_metrics, get_training_metrics_ordering,
        get_training_note, get_training_notes, get_training_period, get_training_period_metrics,
        get_training_period_notes, get_training_periods, get_weight_and_nutrition, list_activities,
        patch_activity, save_hooper_index, save_weight_and_nutrition,
        set_training_metrics_ordering, update_training_metric, update_training_note,
        update_training_period, upload_activities, upload_bulk_weight_and_nutrition,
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

fn training_routes<AS, PF, TMS, PS>(state: AppState<AS, PF, TMS, PS>) -> Router
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
{
    Router::new()
        // Metric definitions and values
        .route(
            "/training/metrics",
            get(get_training_metrics::<AS, PF, TMS, PS>)
                .post(create_training_metric::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/metrics/templates",
            get(get_training_metric_templates),
        )
        .route(
            "/training/metrics/ordering",
            get(get_training_metrics_ordering::<AS, PF, TMS, PS>)
                .post(set_training_metrics_ordering::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/metrics/values",
            // TODO: QUERY should be added in axum 0.9 (yet to be released)
            any(compute_training_metric_values::<AS, PF, TMS, PS>)
                .layer(from_fn(require_query_method)),
        )
        .route(
            "/training/metrics/{metric_id}",
            patch(update_training_metric::<AS, PF, TMS, PS>)
                .delete(delete_training_metric::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/metrics/{metric_id}/copy",
            post(copy_training_metric::<AS, PF, TMS, PS>),
        )
        // Subjective feedback
        .route(
            "/training/hooper-index/{date}",
            get(get_hooper_index::<AS, PF, TMS, PS>)
                .patch(save_hooper_index::<AS, PF, TMS, PS>)
                .delete(delete_hooper_index::<AS, PF, TMS, PS>),
        )
        // Weight and nutrition
        .route(
            "/training/weight-and-nutrition/{date}",
            get(get_weight_and_nutrition::<AS, PF, TMS, PS>)
                .patch(save_weight_and_nutrition::<AS, PF, TMS, PS>)
                .delete(delete_weight_and_nutrition::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/weight-and-nutrition/history",
            post(upload_bulk_weight_and_nutrition::<AS, PF, TMS, PS>),
        )
        // Training periods
        .route(
            "/training/periods",
            get(get_training_periods::<AS, PF, TMS, PS>)
                .post(create_training_period::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/periods/active",
            get(get_active_training_periods::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/periods/{period_id}",
            get(get_training_period::<AS, PF, TMS, PS>)
                .patch(update_training_period::<AS, PF, TMS, PS>)
                .delete(delete_training_period::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/periods/{period_id}/notes",
            get(get_training_period_notes::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/periods/{period_id}/metrics",
            get(get_training_period_metrics::<AS, PF, TMS, PS>),
        )
        // Training notes
        .route(
            "/training/notes",
            get(get_training_notes::<AS, PF, TMS, PS>)
                .post(create_training_note::<AS, PF, TMS, PS>),
        )
        .route(
            "/training/notes/{note_id}",
            get(get_training_note::<AS, PF, TMS, PS>)
                .patch(update_training_note::<AS, PF, TMS, PS>)
                .delete(delete_training_note::<AS, PF, TMS, PS>),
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
        .merge(activity_routes(state.clone()))
        .merge(training_routes(state))
        .merge(search_routes(search_service))
        .fallback(error::not_found)
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use axum::{
        Router,
        http::{Method, StatusCode},
        middleware::from_fn_with_state,
    };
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
        build_app(
            activity_service,
            MockTrainingService::test_default(),
            permission,
        )
    }

    fn app_with_training(
        training_service: MockTrainingService,
        permission: APIPermission,
    ) -> TestServer {
        build_app(MockActivityService::new(), training_service, permission)
    }

    fn build_app(
        activity_service: MockActivityService,
        training_service: MockTrainingService,
        permission: APIPermission,
    ) -> TestServer {
        let state = AppState {
            activity_service: Arc::new(activity_service),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(training_service),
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

    #[tokio::test]
    async fn list_training_periods_is_available_with_a_read_key() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_training_periods()
            .times(1)
            .withf(|user| user == &UserId::default())
            .returning(|_| vec![]);

        let server = app_with_training(training_service, APIPermission::Read);
        let response = server
            .get("/api/v1/training/periods")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status_ok();
        response.assert_json(&json!([]));
        assert_eq!(response.headers()["content-type"], "application/json");
    }

    #[tokio::test]
    async fn active_training_periods_take_precedence_over_the_id_route() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_active_training_periods()
            .times(1)
            .returning(|_, _| vec![]);

        let server = app_with_training(training_service, APIPermission::Read);
        let response = server
            .get("/api/v1/training/periods/active?ref_date=2024-01-01")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status_ok();
        response.assert_json(&json!([]));
    }

    #[tokio::test]
    async fn metric_templates_take_precedence_over_the_metric_id_route() {
        let server = app_with_training(MockTrainingService::new(), APIPermission::Read);
        let response = server
            .get("/api/v1/training/metrics/templates")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status_ok();
        assert!(response.json::<serde_json::Value>().is_array());
    }

    #[tokio::test]
    async fn read_keys_cannot_create_training_metrics() {
        let server = app_with_training(MockTrainingService::new(), APIPermission::Read);
        let response = server
            .post("/api/v1/training/metrics")
            .add_header("authorization", "ApiKey-v1 test-token")
            .json(&json!({}))
            .await;

        response.assert_status(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn metrics_values_accepts_query_with_a_read_key() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_training_metric_values()
            .times(1)
            .returning(|_, _| {
                Ok(
                    activities_core::domain::training::models::TrainingMetricValues::empty(
                        activities_core::domain::activity::models::Unit::Kilogram,
                    ),
                )
            });

        let server = app_with_training(training_service, APIPermission::Read);
        let response = server
            .method(Method::QUERY, "/api/v1/training/metrics/values")
            .add_header("authorization", "ApiKey-v1 test-token")
            .json(&json!({
                "source": {
                    "type": "activity",
                    "metric": { "metric": "Calories" }
                },
                "start": "2024-01-01"
            }))
            .await;

        response.assert_status_ok();
    }

    #[tokio::test]
    async fn metrics_values_rejects_non_query_methods() {
        let server = app_with_training(MockTrainingService::new(), APIPermission::Write);
        let response = server
            .post("/api/v1/training/metrics/values")
            .add_header("authorization", "ApiKey-v1 test-token")
            .json(&json!({
                "source": {
                    "type": "activity",
                    "metric": { "metric": "Calories" }
                },
                "start": "2024-01-01"
            }))
            .await;

        response.assert_status(StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()["allow"], "QUERY");
        response.assert_json(&json!({
            "error": {
                "code": "method_not_allowed",
                "message": "Method not allowed"
            }
        }));
    }
}
