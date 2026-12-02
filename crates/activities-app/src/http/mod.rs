use std::{
    convert::Infallible,
    future::Future,
    marker::PhantomData,
    net::SocketAddr,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context as TaskContext, Poll},
};

use anyhow::Context;
use axum::{
    extract::{DefaultBodyLimit, Request},
    http::{
        HeaderValue, Method, StatusCode,
        header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, COOKIE, SET_COOKIE},
    },
    middleware::{self, Next, from_fn_with_state},
    response::Response,
};

use axum::{
    Json, Router,
    response::IntoResponse,
    routing::{delete, get, patch, post},
};
use serde_json::json;
use tokio::net;
use tower::Service;
use tower_http::{
    compression::{
        CompressionLayer,
        predicate::{NotForContentType, Predicate, SizeAbove},
    },
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};
use utoipa_swagger_ui::SwaggerUi;

use crate::config::BaseConfig;
use activities_core::{
    domain::{
        activity::ports::IActivityService, preferences::ports::IPreferencesService,
        search::ports::ISearchService, training::ports::ITrainingService,
    },
    infra::config::UserAuthConfig,
};

use activities_auth::{
    auth::UserAuthStrategy,
    domain::{IUserService, admin::IAdminService, api_key::IAPIKeyService},
    infra::http::{
        ApiKeyAuthState, add_auth_router, api_key_auth_middleware, handlers::admin::admin_routes,
    },
};

use crate::http::handlers::{
    get_default_activity_metrics, get_training_metric_templates, upload_bulk_weight_and_nutrition,
};
use activities_core::infra::parser::ParseFile;
use handlers::{
    compute_training_metric_values, copy_training_metric, create_standalone_activity,
    create_training_metric, create_training_note, create_training_period, delete_activity,
    delete_hooper_index, delete_preference, delete_training_metric, delete_training_note,
    delete_training_period, delete_weight_and_nutrition, get_active_training_periods, get_activity,
    get_all_preferences, get_all_raw_activities, get_hooper_index, get_preference,
    get_raw_activity, get_training_metrics, get_training_metrics_ordering, get_training_note,
    get_training_notes, get_training_period, get_training_period_metrics,
    get_training_period_notes, get_training_periods, get_weight_and_nutrition, list_activities,
    patch_activity, save_hooper_index, save_weight_and_nutrition, search, set_preference,
    set_training_metrics_ordering, update_training_metric, update_training_note,
    update_training_period, upload_activities,
};

mod error_status;
mod handlers;
mod public;
mod shared;

#[derive(Debug, Clone)]
pub struct AppState<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
> {
    pub activity_service: Arc<AS>,
    pub file_parser: Arc<PF>,
    pub training_metrics_service: Arc<TMS>,
    #[allow(dead_code)]
    pub preferences_service: Arc<PS>,
}

pub struct HttpServer<AS, PF, TMS, UR, PS, AD> {
    router: axum::Router,
    listener: net::TcpListener,
    _marker_activity: PhantomData<AS>,
    _marker_parser: PhantomData<PF>,
    _marker_training_metrics: PhantomData<TMS>,
    _marker_user_service: PhantomData<UR>,
    _marker_preferences_service: PhantomData<PS>,
    _marker_admin_service: PhantomData<AD>,
}

impl<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    US: IUserService + IAPIKeyService,
    PS: IPreferencesService,
    AD: IAdminService,
> HttpServer<AS, PF, TMS, US, PS, AD>
{
    #[allow(clippy::too_many_arguments)]
    pub async fn new<SS: ISearchService>(
        activity_service: AS,
        file_parser: PF,
        training_metric_service: TMS,
        user_service: US,
        admin_service: AD,
        preferences_service: PS,
        search_service: SS,
        config: BaseConfig,
        user_config: UserAuthConfig,
    ) -> anyhow::Result<Self> {
        let trace_layer = tower_http::trace::TraceLayer::new_for_http().make_span_with(
            |request: &axum::extract::Request<_>| {
                let uri = request.uri().to_string();
                tracing::info_span!("http_request", method = ?request.method(), uri)
            },
        );

        let state = AppState {
            activity_service: Arc::new(activity_service),
            training_metrics_service: Arc::new(training_metric_service),
            file_parser: Arc::new(file_parser),
            preferences_service: Arc::new(preferences_service),
        };

        let origin = config
            .allow_origin
            .parse::<HeaderValue>()
            .with_context(|| format!("Not a valid origin {}", config.allow_origin))?;

        let client_router = build_client_router(
            &state,
            &user_service,
            admin_service,
            &search_service,
            UserAuthStrategy::from(&user_config),
            origin,
        );

        let public_api_router = build_public_api_router(
            state,
            user_service,
            search_service,
            user_config.allow_api_keys,
        );

        // Mount /health *after* the auth routers to keeps the healthcheck outside the auth
        // middlewares.
        let mut router = client_router
            .merge(public_api_router)
            .route("/health", get(health));

        if let Some(static_path) = &config.static_assets_path {
            router = router.fallback_service(StaticFiles::try_new(static_path)?);
        }

        router = router
            .layer(middleware::from_fn(static_cache_control))
            .layer(trace_layer)
            .layer(compression_layer());

        let listener = net::TcpListener::bind(format!("0.0.0.0:{}", config.server_port))
            .await
            .with_context(|| format!("failed to listen on {}", config.server_port))?;

        Ok(Self {
            router,
            listener,
            _marker_activity: PhantomData,
            _marker_parser: PhantomData,
            _marker_training_metrics: PhantomData,
            _marker_user_service: PhantomData,
            _marker_preferences_service: PhantomData,
            _marker_admin_service: PhantomData,
        })
    }

    pub async fn run(self) -> anyhow::Result<()> {
        tracing::debug!("listening on {}", self.listener.local_addr().unwrap());
        axum::serve(
            self.listener,
            self.router
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .context("received error from running server")?;
        Ok(())
    }
}

/// The API for the client/frontend is cookie-authenticated and cross-origin only from the
/// configured client origin.
fn build_client_router<AS, PF, TMS, US, PS, AD, SS>(
    state: &AppState<AS, PF, TMS, PS>,
    user_service: &US,
    admin_service: AD,
    search_service: &SS,
    auth_strategy: UserAuthStrategy,
    origin: HeaderValue,
) -> Router
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    US: IUserService + IAPIKeyService,
    PS: IPreferencesService,
    AD: IAdminService,
    SS: ISearchService,
{
    let browser_api_routes =
        core_routes((*state).clone()).merge(search_routes((*search_service).clone()));
    let browser_router = Router::new().nest("/app/api", browser_api_routes).nest(
        "/app/api",
        admin_routes((*user_service).clone(), admin_service),
    );

    add_auth_router(
        auth_strategy,
        browser_router,
        (*user_service).clone(),
        "/app/api",
    )
    .layer(
        CorsLayer::new()
            .allow_headers([CONTENT_TYPE, COOKIE, SET_COOKIE, CONTENT_DISPOSITION])
            .expose_headers([CONTENT_DISPOSITION])
            .allow_origin([origin])
            .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::PATCH])
            .allow_credentials(true),
    )
}

/// The public API is API-key-authenticated and has no CORS policy since it is meant for scripts and
/// agents. When API keys are disabled it is not exposed at all.
fn build_public_api_router<AS, PF, TMS, US, PS, SS>(
    state: AppState<AS, PF, TMS, PS>,
    user_service: US,
    search_service: SS,
    allow_api_keys: bool,
) -> Router
where
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    US: IUserService + IAPIKeyService,
    PS: IPreferencesService,
    SS: ISearchService,
{
    if allow_api_keys {
        let (public_v1_router, openapi_document) = public::routes(state, search_service);
        let authenticated_public_router = Router::new()
            .nest("/api/v1", public_v1_router)
            .route_layer(from_fn_with_state(
                ApiKeyAuthState::new(user_service),
                api_key_auth_middleware,
            ));

        // Swagger UI and the OpenAPI document are public: they must stay outside the API-key
        // middleware.
        let docs_router: Router = SwaggerUi::new("/api/v1/docs")
            .url("/api/v1/openapi.json", openapi_document)
            .into();

        Router::new()
            .merge(authenticated_public_router)
            .merge(docs_router)
            .layer(middleware::from_fn(public::api_v1_no_store))
            .layer(middleware::from_fn(public::api_v1_error_envelope))
    } else {
        Router::new()
            .nest(
                "/api/v1",
                Router::new().fallback(public::error::api_disabled),
            )
            .layer(middleware::from_fn(public::api_v1_no_store))
            .layer(middleware::from_fn(public::api_v1_error_envelope))
    }
}

/// Dedicated health-check endpoint, used by the Docker `HEALTHCHECK`.
///
/// Mounted at the router root (outside `/app/api`) and *after* the auth router is
/// applied, so it stays unauthenticated and reachable by infrastructure
/// probes.
pub async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

/// Serves the built client as the router's fallback.
///
/// Because this is mounted as the fallback, it is also reached by `/api/...`
/// and `/app/api/...` requests for which no API route matched. Those must keep
/// returning an (empty) `404` rather than being answered with the SPA shell, so
/// reserved paths short-circuit before delegating to `ServeDir`.
#[derive(Clone)]
pub struct StaticFiles {
    serve_dir: ServeDir<ServeFile>,
}

impl StaticFiles {
    pub fn try_new(static_path: &str) -> anyhow::Result<Self> {
        let root = PathBuf::from(static_path);
        anyhow::ensure!(
            root.is_dir(),
            "ACTIVITIES_STATIC_ASSETS_PATH points to `{}`, which is not a directory",
            root.display()
        );
        let index = root.join("index.html");
        anyhow::ensure!(
            index.is_file(),
            "ACTIVITIES_STATIC_ASSETS_PATH `{}` does not contain an `index.html`",
            root.display()
        );

        Ok(Self {
            serve_dir: ServeDir::new(&root)
                .append_index_html_on_directories(true)
                .html_as_default_extension(true)
                .fallback(ServeFile::new(index)),
        })
    }
}

impl Service<Request> for StaticFiles {
    type Response = Response;
    type Error = Infallible;
    // The two branches (API's 404 and static files) produce different future types (`ServeDir`'s
    // is opaque), so the future is boxed rather than boxing the whole service.
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut TaskContext<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request) -> Self::Future {
        if is_reserved_path(request.uri().path()) {
            return Box::pin(async { Ok(StatusCode::NOT_FOUND.into_response()) });
        }

        let mut serve_dir = self.serve_dir.clone();
        Box::pin(async move {
            let response = serve_dir
                .call(request)
                .await
                .expect("serving a file from disk is infallible");
            Ok(response.map(axum::body::Body::new))
        })
    }
}

/// Paths owned by the server rather than the static client. Requests below
/// these prefixes must never fall through to the SPA shell.
fn is_reserved_path(path: &str) -> bool {
    ["/api", "/app", "/health"].iter().any(|prefix| {
        path == *prefix
            || path
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

pub async fn static_cache_control(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;

    let cache_control = if is_reserved_path(&path) {
        None
    } else if path.starts_with("/_app/immutable/") {
        // Client's immutable build artifacts
        Some("public, max-age=31536000, immutable")
    } else {
        Some("no-cache")
    };

    if let Some(value) = cache_control {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static(value));
    }

    response
}

pub fn compression_layer() -> CompressionLayer<impl Predicate + Clone + Send + Sync + 'static> {
    CompressionLayer::new().compress_when(
        SizeAbove::new(1024)
            .and(NotForContentType::GRPC)
            .and(NotForContentType::IMAGES)
            .and(NotForContentType::SSE)
            .and(NotForContentType::new("application/zip"))
            .and(NotForContentType::new("application/octet-stream")),
    )
}

pub fn search_routes<SS: ISearchService>(search_service: SS) -> Router<()> {
    Router::new()
        .route("/search", get(search::<SS>))
        .with_state(Arc::new(search_service))
}

pub fn core_routes<
    AS: IActivityService,
    PF: ParseFile,
    TS: ITrainingService,
    PS: IPreferencesService,
    S,
>(
    state: AppState<AS, PF, TS, PS>,
) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    let router = Router::new()
        .route(
            "/activity",
            post(upload_activities::<AS, PF, TS, PS>)
                .route_layer(DefaultBodyLimit::max(1024 * 1024 * 1024)),
        )
        .route(
            "/activity/standalone",
            post(create_standalone_activity::<AS, PF, TS, PS>),
        )
        .route("/activities", get(list_activities::<AS, PF, TS, PS>))
        .route(
            "/activities/download",
            get(get_all_raw_activities::<AS, PF, TS, PS>),
        )
        .route(
            "/activity/{activity_id}/download",
            get(get_raw_activity::<AS, PF, TS, PS>),
        )
        .route(
            "/activity/{activity_id}",
            get(get_activity::<AS, PF, TS, PS>),
        )
        .route(
            "/activity/{activity_id}",
            patch(patch_activity::<AS, PF, TS, PS>),
        )
        .route(
            "/activity/{activity_id}",
            delete(delete_activity::<AS, PF, TS, PS>),
        )
        .route(
            "/activity/default_metrics",
            get(get_default_activity_metrics),
        )
        .route(
            "/training/metrics",
            get(get_training_metrics::<AS, PF, TS, PS>),
        )
        .route(
            "/training/metrics/ordering",
            get(get_training_metrics_ordering::<AS, PF, TS, PS>)
                .post(set_training_metrics_ordering::<AS, PF, TS, PS>),
        )
        .route(
            "/training/metrics/templates",
            get(get_training_metric_templates),
        )
        .route(
            "/training/metric",
            post(create_training_metric::<AS, PF, TS, PS>),
        )
        .route(
            "/training/metric/{metric_id}",
            delete(delete_training_metric::<AS, PF, TS, PS>)
                .patch(update_training_metric::<AS, PF, TS, PS>),
        )
        .route(
            "/training/metric/{metric_id}/copy",
            post(copy_training_metric::<AS, PF, TS, PS>),
        )
        .route(
            "/training/metric/values",
            post(compute_training_metric_values::<AS, PF, TS, PS>),
        )
        .route(
            "/training/hooper-index/{date}",
            get(get_hooper_index::<AS, PF, TS, PS>)
                .patch(save_hooper_index::<AS, PF, TS, PS>)
                .delete(delete_hooper_index::<AS, PF, TS, PS>),
        )
        .route(
            "/training/weight-and-nutrition/{date}",
            get(get_weight_and_nutrition::<AS, PF, TS, PS>)
                .patch(save_weight_and_nutrition::<AS, PF, TS, PS>)
                .delete(delete_weight_and_nutrition::<AS, PF, TS, PS>),
        )
        .route(
            "/training/weight-and-nutrition/history",
            post(upload_bulk_weight_and_nutrition::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period",
            post(create_training_period::<AS, PF, TS, PS>),
        )
        .route(
            "/training/note",
            post(create_training_note::<AS, PF, TS, PS>),
        )
        .route("/training/notes", get(get_training_notes::<AS, PF, TS, PS>))
        .route(
            "/training/note/{note_id}",
            get(get_training_note::<AS, PF, TS, PS>),
        )
        .route(
            "/training/note/{note_id}",
            patch(update_training_note::<AS, PF, TS, PS>),
        )
        .route(
            "/training/note/{note_id}",
            delete(delete_training_note::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period/{period_id}",
            get(get_training_period::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period/{period_id}",
            delete(delete_training_period::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period/{period_id}",
            patch(update_training_period::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period/{period_id}/notes",
            get(get_training_period_notes::<AS, PF, TS, PS>),
        )
        .route(
            "/training/period/{period_id}/metrics",
            get(get_training_period_metrics::<AS, PF, TS, PS>),
        )
        .route(
            "/training/periods",
            get(get_training_periods::<AS, PF, TS, PS>),
        )
        .route(
            "/training/periods/active",
            get(get_active_training_periods::<AS, PF, TS, PS>),
        )
        .route("/preferences", get(get_all_preferences::<AS, PF, TS, PS>))
        .route("/preferences", post(set_preference::<AS, PF, TS, PS>))
        .route("/preferences/{key}", get(get_preference::<AS, PF, TS, PS>))
        .route(
            "/preferences/{key}",
            delete(delete_preference::<AS, PF, TS, PS>),
        );

    router.with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use activities_core::domain::shared::UserId;
    use axum::middleware::from_extractor;
    use axum_test::TestServer;

    use crate::parser::test_utils::MockFileParser;
    use activities_auth::{
        auth::{UserRegistration, test_utils::DefaultUserExtractor},
        domain::{
            AuthMethods, CheckSessionResult,
            admin::admin_test_utils::MockAdminService,
            api_key::{
                APIKeyId, APIPermission, HashedAPIKey, HashedAPIKeyValue, MaskedAPIKeyValue,
            },
            test_utils::MockFullUserService,
        },
    };
    use activities_core::domain::{
        activity::{models::ActivityId, services::test_utils::MockActivityService},
        preferences::services::tests_utils::MockPreferencesService,
        search::ports::{SearchResult, search_test_utils::MockSearchService},
        training::services::test_utils::MockTrainingService,
    };

    fn auth_strategy(email: bool) -> UserAuthStrategy {
        UserAuthStrategy::new(AuthMethods::new(email), UserRegistration::Allowed, true)
    }

    fn user_service(session_valid: bool, api_key: Option<HashedAPIKey>) -> MockFullUserService {
        let mut service = MockFullUserService::new();

        if let Some(key) = api_key {
            service
                .expect_match_value_to_key()
                .returning(move |_| Ok(key.clone()));
        }

        service.expect_clone().returning(move || {
            let mut clone = MockFullUserService::new();
            if session_valid {
                clone
                    .expect_check_session_token()
                    .returning(|_| Ok(CheckSessionResult::new(UserId::default(), None)));
            }
            clone
        });

        service
    }

    fn hashed_key(permission: APIPermission) -> HashedAPIKey {
        HashedAPIKey::new(
            UserId::default(),
            APIKeyId::from("key-1"),
            "test key".to_string(),
            permission,
            HashedAPIKeyValue::new("hash".to_string()),
            MaskedAPIKeyValue::new("act***xyz".to_string()),
            None,
            None,
        )
    }

    async fn full_app(
        user_service: MockFullUserService,
        activity_service: MockActivityService,
    ) -> TestServer {
        full_app_with_api_keys(user_service, activity_service, true).await
    }

    async fn full_app_with_api_keys(
        user_service: MockFullUserService,
        activity_service: MockActivityService,
        allow_api_keys: bool,
    ) -> TestServer {
        let config = BaseConfig {
            server_port: "0".to_string(),
            allow_origin: "http://localhost".to_string(),
            activities_data_path: "/tmp".to_string(),
            static_assets_path: None,
        };
        let user_config = UserAuthConfig {
            email: None,
            allow_registration: true,
            allow_api_keys,
            admin_bootstrap: None,
        };

        let mut search_service = MockSearchService::new();
        search_service
            .expect_clone()
            .returning(MockSearchService::new);

        let server = HttpServer::new(
            activity_service,
            MockFileParser::test_default(),
            MockTrainingService::test_default(),
            user_service,
            MockAdminService::new(),
            MockPreferencesService::new(),
            search_service,
            config,
            user_config,
        )
        .await
        .expect("server should build");

        TestServer::new(server.router)
    }

    #[tokio::test]
    async fn health_returns_ok() {
        let app = Router::new().route("/health", get(health));
        let server = TestServer::new(app);

        let response = server.get("/health").await;
        response.assert_status(StatusCode::OK);
        assert_eq!(response.json::<serde_json::Value>()["status"], "ok");
    }

    #[tokio::test]
    async fn openapi_document_is_public_on_the_full_router() {
        let server = full_app(user_service(false, None), MockActivityService::new()).await;

        let response = server.get("/api/v1/openapi.json").await;

        response.assert_status_ok();
        assert_eq!(response.json::<serde_json::Value>()["openapi"], "3.2.0");
    }

    #[tokio::test]
    async fn swagger_ui_is_public_on_the_full_router() {
        let server = full_app(user_service(false, None), MockActivityService::new()).await;

        let response = server.get("/api/v1/docs/").await;

        response.assert_status_ok();
        assert!(
            response.headers()[CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
    }

    #[tokio::test]
    async fn swagger_ui_serves_embedded_assets() {
        let server = full_app(user_service(false, None), MockActivityService::new()).await;

        let response = server.get("/api/v1/docs/swagger-ui.css").await;

        response.assert_status_ok();
        assert!(
            response.headers()[CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/css")
        );
    }

    #[tokio::test]
    async fn public_api_is_disabled_when_api_keys_are_disabled() {
        let server =
            full_app_with_api_keys(user_service(false, None), MockActivityService::new(), false)
                .await;

        for path in [
            "/api/v1/activities",
            "/api/v1/openapi.json",
            "/api/v1/docs/",
        ] {
            let response = server
                .get(path)
                .add_header("authorization", "ApiKey-v1 test-token")
                .await;

            response.assert_status(StatusCode::FORBIDDEN);
            assert_eq!(response.headers()["cache-control"], "no-store");
            let body: serde_json::Value = response.json();
            assert_eq!(body["error"]["code"], "forbidden");
            assert_eq!(
                body["error"]["message"],
                "The public API is disabled on this instance."
            );
        }
    }

    #[tokio::test]
    async fn api_key_management_is_forbidden_when_api_keys_are_disabled() {
        let server =
            full_app_with_api_keys(user_service(false, None), MockActivityService::new(), false)
                .await;

        server
            .get("/app/api/account/api-keys")
            .await
            .assert_status(StatusCode::FORBIDDEN);
        server
            .post("/app/api/account/api-keys")
            .json(&serde_json::json!({
                "name": "test",
                "permission": "read",
                "duration_seconds": null
            }))
            .await
            .assert_status(StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn auth_info_reports_api_keys_disabled() {
        let server =
            full_app_with_api_keys(user_service(false, None), MockActivityService::new(), false)
                .await;

        let response = server.get("/app/api/auth_info").await;
        response.assert_status_ok();
        assert_eq!(
            response.json::<serde_json::Value>()["api_keys_enabled"],
            false
        );
    }

    #[tokio::test]
    async fn public_api_rejects_session_cookies() {
        let server = full_app(user_service(false, None), MockActivityService::new()).await;

        let response = server
            .get("/api/v1/activities")
            .add_header("cookie", "session_token=valid-session")
            .await;

        response.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn public_api_accepts_api_keys_without_cors() {
        let user_service = user_service(false, Some(hashed_key(APIPermission::Read)));

        let mut activity_service = MockActivityService::new();
        activity_service
            .expect_list_activities_with_metrics()
            .times(1)
            .returning(|_, _, _| Ok(vec![]));

        let server = full_app(user_service, activity_service).await;
        let response = server
            .get("/api/v1/activities")
            .add_header("authorization", "ApiKey-v1 test-token")
            .add_header("origin", "http://localhost")
            .await;

        response.assert_status_ok();
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert!(
            response
                .headers()
                .get("access-control-allow-origin")
                .is_none()
        );
    }

    #[tokio::test]
    async fn browser_api_rejects_api_keys_without_a_session() {
        let server = full_app(user_service(false, None), MockActivityService::new()).await;

        let response = server
            .get("/app/api/activities")
            .add_header("authorization", "ApiKey-v1 test-token")
            .await;

        response.assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn browser_api_applies_cors_for_the_configured_origin() {
        let user_service = user_service(true, None);

        let mut activity_service = MockActivityService::new();
        activity_service
            .expect_list_activities_with_metrics()
            .times(1)
            .returning(|_, _, _| Ok(vec![]));

        let server = full_app(user_service, activity_service).await;
        let response = server
            .get("/app/api/activities")
            .add_header("cookie", "session_token=valid-session")
            .add_header("origin", "http://localhost")
            .await;

        response.assert_status_ok();
        assert_eq!(
            response.headers()["access-control-allow-origin"],
            "http://localhost"
        );
    }

    #[tokio::test]
    async fn search_route_is_mounted_and_protected() {
        let state = AppState {
            activity_service: Arc::new(MockActivityService::test_default()),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(MockTrainingService::test_default()),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        let router = add_auth_router(
            auth_strategy(true),
            Router::new().nest(
                "/app/api",
                core_routes(state).merge(search_routes(MockSearchService::new())),
            ),
            MockFullUserService::new(),
            "/app/api",
        );
        let app = router.route("/health", get(health));
        let server = TestServer::new(app);

        server
            .get("/app/api/search?pattern=ride")
            .await
            .assert_status(StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn search_route_returns_results() {
        let state = AppState {
            activity_service: Arc::new(MockActivityService::test_default()),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(MockTrainingService::test_default()),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        let mut search_service = MockSearchService::new();
        search_service
            .expect_search()
            .times(1)
            .withf(|user, pattern| user == &UserId::default() && pattern == "ride")
            .returning(|_, _| Ok(vec![SearchResult::Activity(ActivityId::from("activity-1"))]));

        let app = Router::new()
            .nest(
                "/app/api",
                core_routes(state).merge(search_routes(search_service)),
            )
            .route_layer(from_extractor::<DefaultUserExtractor>());
        let server = TestServer::new(app);

        let response = server.get("/app/api/search?pattern=ride").await;

        response.assert_status(StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>(),
            serde_json::json!([{ "kind": "activity", "id": "activity-1" }])
        );
    }

    /// Regression test: /health must be mounted *after* the auth router so the
    /// auth middleware (added via `route_layer` inside `add_auth_router`) does
    /// not wrap it, even with an auth strategy enabled.
    #[tokio::test]
    async fn health_bypasses_auth_middleware() {
        let state = AppState {
            activity_service: Arc::new(MockActivityService::test_default()),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(MockTrainingService::test_default()),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        let router = add_auth_router(
            auth_strategy(true),
            Router::new().nest("/app/api", core_routes(state)),
            MockFullUserService::new(),
            "/app/api",
        );
        let app = router.route("/health", get(health));
        let server = TestServer::new(app);

        // The healthcheck must work without any auth cookie...
        let response = server.get("/health").await;
        response.assert_status(StatusCode::OK);
        assert_eq!(response.json::<serde_json::Value>()["status"], "ok");

        // ...while the API itself is still protected.
        server
            .get("/app/api/activities")
            .await
            .assert_status(StatusCode::UNAUTHORIZED);
    }

    fn build_test_app(training_service: MockTrainingService) -> Router {
        let state = AppState {
            activity_service: Arc::new(MockActivityService::test_default()),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(training_service),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        Router::new()
            .nest("/app/api", core_routes(state))
            .route_layer(from_extractor::<DefaultUserExtractor>())
    }

    fn test_date() -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()
    }

    #[tokio::test]
    async fn create_hooper_index_route_calls_service() {
        use activities_core::domain::training::models::SubjectiveScale;

        let mut training_service = MockTrainingService::new();
        training_service
            .expect_save_hooper_index()
            .times(1)
            .withf(|req| {
                req.user() == &UserId::default()
                    && req.date() == &test_date()
                    && req.patch().fatigue() == &Some(Some(SubjectiveScale::try_from(5).unwrap()))
                    && req.patch().sleep() == &None
                    && req.patch().pain() == &None
            })
            .returning(|_| Ok(()));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/hooper-index/2026-01-15")
            .json(&serde_json::json!({ "fatigue": 5 }))
            .await;

        response.assert_status(StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn create_hooper_index_route_rejects_out_of_range_value() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_save_hooper_index().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/hooper-index/2026-01-15")
            .json(&serde_json::json!({ "fatigue": 11 }))
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn update_hooper_index_route_calls_service() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_save_hooper_index()
            .times(1)
            .withf(|req| req.user() == &UserId::default() && req.date() == &test_date())
            .returning(|_| Ok(()));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/hooper-index/2026-01-15")
            .json(&serde_json::json!({ "fatigue": 5, "sleep": null }))
            .await;

        response.assert_status(StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn update_hooper_index_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_save_hooper_index().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/hooper-index/not-a-date")
            .json(&serde_json::json!({ "fatigue": 5 }))
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn delete_hooper_index_route_calls_service() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_delete_hooper_index()
            .times(1)
            .withf(|req| req.user() == &UserId::default() && req.date() == &test_date())
            .returning(|_| Ok(()));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .delete("/app/api/training/hooper-index/2026-01-15")
            .await;

        response.assert_status(StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn delete_hooper_index_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_delete_hooper_index().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .delete("/app/api/training/hooper-index/not-a-date")
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn get_hooper_index_route_returns_values() {
        use activities_core::domain::training::models::{HooperIndex, SubjectiveScale};

        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_hooper_index()
            .times(1)
            .withf(|user, date| user == &UserId::default() && date == &test_date())
            .returning(|_, _| {
                Ok(Some(HooperIndex::new(
                    Some(SubjectiveScale::try_from(5).unwrap()),
                    None,
                    None,
                    None,
                    Some(SubjectiveScale::try_from(8).unwrap()),
                )))
            });

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/hooper-index/2026-01-15")
            .await;

        response.assert_status(StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>(),
            serde_json::json!({
                "fatigue": 5,
                "sleep": null,
                "pain": null,
                "stress": null,
                "mood": 8
            })
        );
    }

    #[tokio::test]
    async fn get_hooper_index_route_returns_empty_when_missing() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_hooper_index()
            .times(1)
            .returning(|_, _| Ok(None));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/hooper-index/2026-01-15")
            .await;

        response.assert_status(StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>(),
            serde_json::json!({
                "fatigue": null,
                "sleep": null,
                "pain": null,
                "stress": null,
                "mood": null
            })
        );
    }

    #[tokio::test]
    async fn get_hooper_index_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_get_hooper_index().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/hooper-index/not-a-date")
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn save_weight_and_nutrition_route_calls_service() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_save_weight_and_nutrition()
            .times(1)
            .withf(|req| {
                req.user() == &UserId::default()
                    && req.date() == &test_date()
                    && req.patch().weight == Some(Some(70.5))
                    && req.patch().fat == None
                    && req.patch().muscle == Some(None)
            })
            .returning(|_| Ok(()));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/weight-and-nutrition/2026-01-15")
            .json(&serde_json::json!({ "weight": 70.5, "muscle": null }))
            .await;

        response.assert_status(StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn save_weight_and_nutrition_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_save_weight_and_nutrition().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .patch("/app/api/training/weight-and-nutrition/not-a-date")
            .json(&serde_json::json!({ "weight": 70.5 }))
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn delete_weight_and_nutrition_route_calls_service() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_delete_weight_and_nutrition()
            .times(1)
            .withf(|req| req.user() == &UserId::default() && req.date() == &test_date())
            .returning(|_| Ok(()));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .delete("/app/api/training/weight-and-nutrition/2026-01-15")
            .await;

        response.assert_status(StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn delete_weight_and_nutrition_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_delete_weight_and_nutrition()
            .times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .delete("/app/api/training/weight-and-nutrition/not-a-date")
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn get_weight_and_nutrition_route_returns_values() {
        use activities_core::domain::training::models::WeightAndNutrition;

        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_weight_and_nutrition()
            .times(1)
            .withf(|user, date| user == &UserId::default() && date == &test_date())
            .returning(|_, _| {
                Ok(Some(WeightAndNutrition::new(
                    Some(70.5),
                    None,
                    None,
                    Some(2000.0),
                    None,
                    None,
                    None,
                    None,
                    Some(0.0),
                )))
            });

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/weight-and-nutrition/2026-01-15")
            .await;

        response.assert_status(StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>(),
            serde_json::json!({
                "weight": 70.5,
                "fat": null,
                "muscle": null,
                "calories": 2000.0,
                "lipid": null,
                "carbs": null,
                "protein": null,
                "water": null,
                "alcohol": 0.0
            })
        );
    }

    #[tokio::test]
    async fn get_weight_and_nutrition_route_returns_empty_when_missing() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_weight_and_nutrition()
            .times(1)
            .returning(|_, _| Ok(None));

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/weight-and-nutrition/2026-01-15")
            .await;

        response.assert_status(StatusCode::OK);
        assert_eq!(
            response.json::<serde_json::Value>(),
            serde_json::json!({
                "weight": null,
                "fat": null,
                "muscle": null,
                "calories": null,
                "lipid": null,
                "carbs": null,
                "protein": null,
                "water": null,
                "alcohol": null
            })
        );
    }

    #[tokio::test]
    async fn get_weight_and_nutrition_route_rejects_invalid_date() {
        let mut training_service = MockTrainingService::new();
        training_service.expect_get_weight_and_nutrition().times(0);

        let server = TestServer::new(build_test_app(training_service));

        let response = server
            .get("/app/api/training/weight-and-nutrition/not-a-date")
            .await;

        response.assert_status(StatusCode::BAD_REQUEST);
    }

    /// Tests for serving the built client from the API process, replacing the
    /// `try_files` behavior once delegated to nginx.
    mod static_files {
        use super::*;
        use axum::http::header::{CONTENT_ENCODING, ETAG};
        use std::path::Path;

        fn write_file(root: &Path, relative: &str, content: &[u8]) {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }

        fn build_dir() -> tempfile::TempDir {
            let dir = tempfile::tempdir().unwrap();
            write_file(dir.path(), "index.html", b"<html>shell</html>");
            write_file(dir.path(), "training/periods.html", b"<html>periods</html>");
            write_file(dir.path(), "service-worker.js", b"self.skipWaiting();");
            write_file(dir.path(), "_app/immutable/app.js", &vec![b'x'; 2048]);
            dir
        }

        fn app(root: &Path) -> Router {
            Router::new()
                .route("/health", get(health))
                .fallback_service(StaticFiles::try_new(root.to_str().unwrap()).unwrap())
                .layer(axum::middleware::from_fn(static_cache_control))
                .layer(compression_layer())
        }

        fn app_with_api(root: &Path) -> Router {
            Router::new()
                .nest(
                    "/app/api",
                    Router::new().route("/ping", get(|| async { "pong" })),
                )
                .fallback_service(StaticFiles::try_new(root.to_str().unwrap()).unwrap())
                .layer(axum::middleware::from_fn(static_cache_control))
                .layer(compression_layer())
        }

        fn cache_control(response: &axum_test::TestResponse) -> Option<&str> {
            response
                .headers()
                .get(CACHE_CONTROL)
                .map(|v| v.to_str().unwrap())
        }

        #[tokio::test]
        async fn serves_the_index_at_root() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/").await;

            response.assert_status_ok();
            assert_eq!(response.text(), "<html>shell</html>");
            assert_eq!(cache_control(&response), Some("no-cache"));
            assert_eq!(
                response.headers()[CONTENT_TYPE].to_str().unwrap(),
                "text/html"
            );
        }

        #[tokio::test]
        async fn serves_prerendered_pages_for_extensionless_paths() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/training/periods").await;

            response.assert_status_ok();
            assert_eq!(response.text(), "<html>periods</html>");
        }

        #[tokio::test]
        async fn serves_the_spa_shell_for_client_side_routes() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/activity/123").await;

            response.assert_status_ok();
            assert_eq!(response.text(), "<html>shell</html>");
            assert_eq!(cache_control(&response), Some("no-cache"));
        }

        #[tokio::test]
        async fn content_hashed_assets_are_immutable() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/_app/immutable/app.js").await;

            response.assert_status_ok();
            assert_eq!(
                cache_control(&response),
                Some("public, max-age=31536000, immutable")
            );
        }

        #[tokio::test]
        async fn the_service_worker_is_not_immutable() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/service-worker.js").await;

            response.assert_status_ok();
            assert_eq!(cache_control(&response), Some("no-cache"));
        }

        #[tokio::test]
        async fn api_routes_take_precedence_over_the_fallback() {
            let dir = build_dir();
            let server = TestServer::new(app_with_api(dir.path()));

            server.get("/app/api/ping").await.assert_text("pong");
            server
                .get("/app/api/does-not-exist")
                .await
                .assert_status_not_found();
        }

        #[tokio::test]
        async fn reserved_paths_never_fall_through_to_the_spa_shell() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            for path in [
                "/api",
                "/api/does-not-exist",
                "/app",
                "/app/api/does-not-exist",
                "/health/extra",
            ] {
                let response = server.get(path).await;

                response.assert_status_not_found();
                assert_eq!(response.text(), "", "unexpected body for {path}");
                assert_eq!(
                    cache_control(&response),
                    None,
                    "unexpected cache-control for {path}"
                );
            }
        }

        #[tokio::test]
        async fn health_is_not_given_a_cache_control_header() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server.get("/health").await;

            response.assert_status_ok();
            assert_eq!(cache_control(&response), None);
        }

        #[tokio::test]
        async fn conditional_requests_are_answered_with_not_modified() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let first = server.get("/").await;
            let etag = first.headers()[ETAG].clone();

            let second = server.get("/").add_header("if-none-match", etag).await;

            second.assert_status(StatusCode::NOT_MODIFIED);
        }

        #[tokio::test]
        async fn large_text_assets_are_compressed() {
            let dir = build_dir();
            let server = TestServer::new(app(dir.path()));

            let response = server
                .get("/_app/immutable/app.js")
                .add_header("accept-encoding", "gzip")
                .await;

            response.assert_status_ok();
            assert_eq!(
                response.headers()[CONTENT_ENCODING].to_str().unwrap(),
                "gzip"
            );
        }

        #[test]
        fn missing_static_root_fails_to_build_the_service() {
            let dir = tempfile::tempdir().unwrap();
            let missing = dir.path().join("nope");

            assert!(StaticFiles::try_new(missing.to_str().unwrap()).is_err());
        }

        #[test]
        fn static_root_without_index_html_fails_to_build_the_service() {
            let dir = tempfile::tempdir().unwrap();

            assert!(StaticFiles::try_new(dir.path().to_str().unwrap()).is_err());
        }
    }
}
