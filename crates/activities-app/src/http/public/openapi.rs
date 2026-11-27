//! OpenAPI document for the public `/api/v1` API.

use axum::Json;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};

/// Adds the `ApiKey-v1` header security scheme to the generated document.
struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        openapi.openapi = utoipa::openapi::OpenApiVersion::Version32;

        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "api_key",
                SecurityScheme::ApiKey(ApiKey::Header(ApiKeyValue::with_description(
                    "Authorization",
                    "API key sent as `Authorization: ApiKey-v1 <key>`.",
                ))),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Activities API",
        version = "v1",
        description = "API-key-authenticated public API."
    ),
    servers((url = "/api/v1", description = "Public API")),
    modifiers(&SecurityAddon)
)]
pub struct ApiDoc;

/// `utoipa` 6 supports OpenAPI 3.2 but its path macro has no `query` method
/// yet. The metrics-values handler is annotated as `post` and converted here.
pub fn move_query_operation(openapi: &mut utoipa::openapi::OpenApi) {
    if let Some(path) = openapi.paths.paths.get_mut("/training/metrics/values")
        && let Some(operation) = path.post.take()
    {
        path.query = Some(operation);
    }
}

pub async fn openapi_json(
    axum::extract::State(document): axum::extract::State<std::sync::Arc<utoipa::openapi::OpenApi>>,
) -> Json<std::sync::Arc<utoipa::openapi::OpenApi>> {
    Json(document)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{Router, routing::get};
    use axum_test::TestServer;
    use serde_json::Value;

    use activities_core::domain::{
        activity::services::test_utils::MockActivityService,
        preferences::services::tests_utils::MockPreferencesService,
        search::ports::search_test_utils::MockSearchService,
        training::services::test_utils::MockTrainingService,
    };

    use crate::{
        http::{AppState, public::routes},
        parser::test_utils::MockFileParser,
    };

    use super::*;

    fn build_document() -> utoipa::openapi::OpenApi {
        let state = AppState {
            activity_service: Arc::new(MockActivityService::new()),
            file_parser: Arc::new(MockFileParser::test_default()),
            training_metrics_service: Arc::new(MockTrainingService::test_default()),
            preferences_service: Arc::new(MockPreferencesService::new()),
        };

        routes(state, MockSearchService::new()).1
    }

    fn document() -> Value {
        serde_json::to_value(build_document()).expect("spec should serialize")
    }

    #[test]
    fn generated_document_contains_the_paths_and_security_scheme() {
        let document = document();

        assert_eq!(document["openapi"], "3.2.0");
        assert!(document["paths"]["/search"]["get"].is_object());
        assert!(document["paths"]["/activities"]["get"].is_object());
        assert!(document["paths"]["/activities"]["post"].is_object());
        assert!(document["paths"]["/activities/standalone"]["post"].is_object());
        assert!(document["paths"]["/activities/{activity_id}"]["get"].is_object());
        assert!(document["paths"]["/activities/{activity_id}"]["patch"].is_object());
        assert!(document["paths"]["/activities/export"]["get"].is_object());
        assert!(document["paths"]["/activities/{activity_id}/raw"]["get"].is_object());
        assert!(document["paths"]["/activities/{activity_id}"]["delete"].is_object());

        assert!(document["paths"]["/training/metrics"]["get"].is_object());
        assert!(document["paths"]["/training/metrics"]["post"].is_object());
        assert!(document["paths"]["/training/periods"]["get"].is_object());
        assert!(document["paths"]["/training/periods"]["post"].is_object());
        assert!(document["paths"]["/training/periods/{period_id}"]["patch"].is_object());
        assert!(document["paths"]["/training/notes/{note_id}"]["delete"].is_object());
        assert!(document["paths"]["/training/hooper-index/{date}"]["get"].is_object());
        assert!(document["paths"]["/training/weight-and-nutrition/{date}"]["patch"].is_object());
        assert!(document["paths"]["/training/metrics/values"]["query"].is_object());
        assert!(document["paths"]["/training/metrics/values"]["post"].is_null());

        assert!(document["components"]["schemas"]["PublicActivity"].is_object());
        assert!(document["components"]["schemas"]["PublicActivityWithTimeseries"].is_object());
        assert!(document["components"]["schemas"]["PatchActivityBody"].is_object());
        assert!(document["components"]["schemas"]["CreateStandaloneActivityResponse"].is_object());
        assert!(document["components"]["schemas"]["UploadActivitiesResponse"].is_object());
        assert!(document["components"]["schemas"]["APIHooperIndex"].is_object());
        assert!(document["components"]["schemas"]["TrainingNoteResponse"].is_object());
        assert!(document["components"]["schemas"]["TrainingPeriodListItem"].is_object());
        assert_eq!(document["servers"][0]["url"], "/api/v1");
        assert_eq!(
            document["components"]["securitySchemes"]["api_key"]["type"],
            "apiKey"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["api_key"]["in"],
            "header"
        );
        assert_eq!(
            document["components"]["securitySchemes"]["api_key"]["name"],
            "Authorization"
        );
    }

    #[test]
    fn every_v1_route_is_documented() {
        let document = document();
        let routes = [
            ("/search", "get"),
            ("/activities", "get"),
            ("/activities", "post"),
            ("/activities/standalone", "post"),
            ("/activities/default-metrics", "get"),
            ("/activities/export", "get"),
            ("/activities/{activity_id}", "get"),
            ("/activities/{activity_id}", "patch"),
            ("/activities/{activity_id}", "delete"),
            ("/activities/{activity_id}/raw", "get"),
            ("/training/metrics", "get"),
            ("/training/metrics", "post"),
            ("/training/metrics/templates", "get"),
            ("/training/metrics/ordering", "get"),
            ("/training/metrics/ordering", "post"),
            ("/training/metrics/values", "query"),
            ("/training/metrics/{metric_id}", "patch"),
            ("/training/metrics/{metric_id}", "delete"),
            ("/training/metrics/{metric_id}/copy", "post"),
            ("/training/hooper-index/{date}", "get"),
            ("/training/hooper-index/{date}", "patch"),
            ("/training/hooper-index/{date}", "delete"),
            ("/training/weight-and-nutrition/{date}", "get"),
            ("/training/weight-and-nutrition/{date}", "patch"),
            ("/training/weight-and-nutrition/{date}", "delete"),
            ("/training/weight-and-nutrition/history", "post"),
            ("/training/periods", "get"),
            ("/training/periods", "post"),
            ("/training/periods/active", "get"),
            ("/training/periods/{period_id}", "get"),
            ("/training/periods/{period_id}", "patch"),
            ("/training/periods/{period_id}", "delete"),
            ("/training/periods/{period_id}/notes", "get"),
            ("/training/periods/{period_id}/metrics", "get"),
            ("/training/notes", "get"),
            ("/training/notes", "post"),
            ("/training/notes/{note_id}", "get"),
            ("/training/notes/{note_id}", "patch"),
            ("/training/notes/{note_id}", "delete"),
        ];

        for (path, method) in routes {
            assert!(
                document["paths"][path][method].is_object(),
                "{method} {path} is missing from the OpenAPI document"
            );
        }
    }

    #[tokio::test]
    async fn document_is_served_as_json() {
        let app: Router = Router::new()
            .route("/api/v1/openapi.json", get(openapi_json))
            .with_state(Arc::new(build_document()));
        let server = TestServer::new(app);

        let response = server.get("/api/v1/openapi.json").await;

        response.assert_status_ok();
        let body: Value = response.json();
        assert_eq!(body["openapi"], "3.2.0");
        assert_eq!(body["info"]["title"], "Activities API");
    }
}
