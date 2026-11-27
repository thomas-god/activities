//! Public, API-key-authenticated HTTP API mounted at `/api/v1`.

pub mod error;
pub mod openapi;
mod query;

pub use error::{api_v1_error_envelope, api_v1_no_store};

use std::sync::Arc;

use axum::{Router, extract::DefaultBodyLimit, middleware::from_fn, routing::any};
use utoipa::OpenApi;
use utoipa_axum::{
    router::{OpenApiRouter, UtoipaMethodRouterExt},
    routes,
};

use self::query::require_query_method;
use super::AppState;
use crate::{
    domain::{
        activity::ports::IActivityService, preferences::ports::IPreferencesService,
        search::ports::ISearchService, training::ports::ITrainingService,
    },
    parser::ParseFile,
};

/// Builds the `/api/v1` router and the OpenAPI document collected from the
/// annotated handlers. Authentication and response normalization are applied by
/// the caller, so the pair stays reusable in tests.
pub fn routes<AS, PF, TMS, PS, SS>(
    state: AppState<AS, PF, TMS, PS>,
    search_service: SS,
) -> (Router, utoipa::openapi::OpenApi)
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
    SS: ISearchService,
{
    let mut api_router: OpenApiRouter<AppState<AS, PF, TMS, PS>> =
        OpenApiRouter::with_openapi(openapi::ApiDoc::openapi());

    api_router = api_router
        .routes(routes!(
            crate::http::handlers::activities::list_activities::list_activities
        ))
        .routes(
            routes!(
                crate::http::handlers::activities::upload_activity::upload_activities
            )
            .layer(DefaultBodyLimit::max(1024 * 1024 * 1024)),
        )
        .routes(routes!(
            crate::http::handlers::activities::create_standalone_activity::create_standalone_activity
        ))
        .routes(routes!(
            crate::http::handlers::activities::get_default_activity_metrics::get_default_activity_metrics
        ))
        .routes(routes!(
            crate::http::handlers::activities::get_raw::get_all_raw_activities
        ))
        .routes(routes!(
            crate::http::handlers::activities::get_activity::get_activity,
            crate::http::handlers::activities::patch_activity::patch_activity,
            crate::http::handlers::activities::delete_activity::delete_activity
        ))
        .routes(routes!(
            crate::http::handlers::activities::get_raw::get_raw_activity
        ))
        // Training metrics
        .routes(routes!(
            crate::http::handlers::training::get_training_metrics::get_training_metrics,
            crate::http::handlers::training::create_training_metric::create_training_metric
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_metric_templates::get_training_metric_templates
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_metrics_ordering::get_training_metrics_ordering,
            crate::http::handlers::training::set_training_metrics_ordering::set_training_metrics_ordering
        ))
        .routes(routes!(
            crate::http::handlers::training::update_training_metric::update_training_metric,
            crate::http::handlers::training::delete_training_metric::delete_training_metric
        ))
        .routes(routes!(
            crate::http::handlers::training::copy_training_metric::copy_training_metric
        ))
        // Feedback, weight and nutrition
        .routes(routes!(
            crate::http::handlers::training::get_hooper_index::get_hooper_index,
            crate::http::handlers::training::save_hooper_index::save_hooper_index,
            crate::http::handlers::training::delete_hooper_index::delete_hooper_index
        ))
        .routes(routes!(
            crate::http::handlers::training::get_weight_and_nutrition::get_weight_and_nutrition,
            crate::http::handlers::training::save_weight_and_nutrition::save_weight_and_nutrition,
            crate::http::handlers::training::delete_weight_and_nutrition::delete_weight_and_nutrition
        ))
        .routes(routes!(
            crate::http::handlers::training::save_weight_and_nutrition::upload_bulk_weight_and_nutrition
        ))
        // Training periods
        .routes(routes!(
            crate::http::handlers::training::get_training_periods::get_training_periods,
            crate::http::handlers::training::create_training_period::create_training_period
        ))
        .routes(routes!(
            crate::http::handlers::training::get_active_training_periods::get_active_training_periods
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_period::get_training_period,
            crate::http::handlers::training::update_training_period::update_training_period,
            crate::http::handlers::training::delete_training_period::delete_training_period
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_notes::get_training_period_notes
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_metrics::get_training_period_metrics
        ))
        // Training notes
        .routes(routes!(
            crate::http::handlers::training::get_training_notes::get_training_notes,
            crate::http::handlers::training::create_training_note::create_training_note
        ))
        .routes(routes!(
            crate::http::handlers::training::get_training_note::get_training_note,
            crate::http::handlers::training::update_training_note::update_training_note,
            crate::http::handlers::training::delete_training_note::delete_training_note
        ));

    // TODO: The actual `QUERY` route is registered without OpenAPI collection: the
    // spec operation is collected separately below from the handler's `post`
    // annotation.
    // https://github.com/juhaku/utoipa/issues/1564
    api_router = api_router.route(
        "/training/metrics/values",
        any(
            crate::http::handlers::training::compute_training_metric_values::compute_training_metric_values::<
                AS,
                PF,
                TMS,
                PS,
            >,
        )
        .layer(from_fn(require_query_method)),
    );

    let (mut router, mut openapi): (Router, utoipa::openapi::OpenApi) =
        api_router.with_state(state).split_for_parts();

    // Search has its own state (`Arc<SS>`), so it gets a separate router whose
    // paths and schemas are merged into the main document.
    let search_router: OpenApiRouter<Arc<SS>> = OpenApiRouter::new();
    let (search_router, search_openapi) = search_router
        .routes(routes!(crate::http::handlers::search::search))
        .with_state(Arc::new(search_service))
        .split_for_parts();

    router = router.merge(search_router);
    openapi.merge(search_openapi);

    // `utoipa`'s path macro has no `QUERY` method yet, so the values operation
    // is collected from its `post` annotation and moved to `query`. The actual
    // Axum route is registered manually with an `any` method router.
    let values_router: OpenApiRouter<AppState<AS, PF, TMS, PS>> = OpenApiRouter::new();
    let (_, values_openapi) = values_router
        .routes(routes!(
            crate::http::handlers::training::compute_training_metric_values::compute_training_metric_values
        ))
        .split_for_parts();
    openapi.merge(values_openapi);
    openapi::move_query_operation(&mut openapi);

    router = router.fallback(error::not_found);

    (router, openapi)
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

        let (v1_router, _) = routes(state, MockSearchService::new());
        let router = Router::new()
            .nest("/api/v1", v1_router)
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
