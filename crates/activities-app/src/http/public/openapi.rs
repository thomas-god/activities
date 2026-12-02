//! OpenAPI document for the public `/api/v1` API.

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
    tags(
        (name = "Activities", description = "Import, browse, and edit activities."),
        (
            name = "Training Metrics",
            description = "Define metrics and retrieve their computed values."
        ),
        (
            name = "Training Periods",
            description = "Organize training into periods and read their metrics and notes."
        ),
        (name = "Training Notes", description = "Create and manage free-form training notes."),
        (
            name = "Feedback, Weight & Nutrition",
            description = "Record subjective feedback, weight, and nutrition."
        ),
        (name = "Search", description = "Search across activities and training notes.")
    ),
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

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
            ("/activities/{activity_id}", "get"),
            ("/activities/{activity_id}", "patch"),
            ("/activities/{activity_id}", "delete"),
            ("/activities/{activity_id}/raw", "get"),
            ("/training/metrics", "get"),
            ("/training/metrics", "post"),
            ("/training/metrics/templates", "get"),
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

    #[test]
    fn domain_enums_are_represented_as_enums() {
        let document = document();

        let sport = &document["components"]["schemas"]["Sport"]["enum"];
        assert!(sport.as_array().unwrap().iter().any(|v| v == "Running"));
        assert!(sport.as_array().unwrap().iter().any(|v| v == "Cycling"));

        let activity_metric = &document["components"]["schemas"]["ActivityMetric"]["enum"];
        assert!(
            activity_metric
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "AvgPower")
        );

        let workout_type = &document["components"]["schemas"]["WorkoutType"]["enum"];
        assert!(
            workout_type
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "LongRun")
        );

        let sport_filter = &document["components"]["schemas"]["SportFilter"];
        assert_eq!(
            sport_filter["oneOf"][0]["properties"]["Sport"]["$ref"],
            "#/components/schemas/Sport"
        );
        assert_eq!(
            sport_filter["oneOf"][1]["properties"]["SportCategory"]["$ref"],
            "#/components/schemas/SportCategory"
        );

        // Patch request enums use the lowercase snake case values accepted by the API.
        assert_eq!(
            document["components"]["schemas"]["PatchWorkoutType"]["enum"],
            serde_json::json!([
                "easy",
                "tempo",
                "intervals",
                "long_run",
                "race",
                "cross_training"
            ])
        );
        assert_eq!(
            document["components"]["schemas"]["PatchBonkStatus"]["enum"],
            serde_json::json!(["none", "bonked"])
        );
        assert_eq!(
            document["components"]["schemas"]["PatchNutrition"]["properties"]["bonk_status"]["$ref"],
            "#/components/schemas/PatchBonkStatus"
        );
        assert_eq!(
            document["components"]["schemas"]["PatchActivityBody"]["properties"]["workout_type"]["oneOf"]
                [0]["$ref"],
            "#/components/schemas/PatchWorkoutType"
        );
    }

    #[test]
    fn response_bodies_reference_typed_schemas() {
        let document = document();

        assert_eq!(
            document["paths"]["/training/metrics"]["get"]["responses"]["200"]["content"]["application/json"]
                ["schema"]["items"]["$ref"],
            "#/components/schemas/TrainingMetricBody"
        );
        assert_eq!(
            document["paths"]["/training/periods/{period_id}/metrics"]["get"]["responses"]["200"]["content"]
                ["application/json"]["schema"]["items"]["$ref"],
            "#/components/schemas/TrainingMetricBody"
        );
        assert_eq!(
            document["paths"]["/training/metrics/values"]["query"]["responses"]["200"]["content"]["application/json"]
                ["schema"]["$ref"],
            "#/components/schemas/TrainingMetricBody"
        );
        assert_eq!(
            document["paths"]["/training/metrics/templates"]["get"]["responses"]["200"]["content"]
                ["application/json"]["schema"]["items"]["$ref"],
            "#/components/schemas/TrainingMetricTemplateBody"
        );
    }

    #[test]
    fn every_operation_is_grouped_by_a_declared_tag() {
        let document = document();

        let declared_tags: Vec<&str> = document["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            declared_tags,
            [
                "Activities",
                "Training Metrics",
                "Training Periods",
                "Training Notes",
                "Feedback, Weight & Nutrition",
                "Search",
            ]
        );

        for (path, item) in document["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                let tags = operation["tags"].as_array().unwrap_or_else(|| {
                    panic!("{method} {path} has no OpenAPI tags");
                });

                assert_eq!(
                    tags.len(),
                    1,
                    "{method} {path} should belong to exactly one category"
                );

                let tag = tags[0].as_str().unwrap();
                assert!(
                    declared_tags.contains(&tag),
                    "{method} {path} uses undeclared tag {tag:?}"
                );
            }
        }
    }

    #[test]
    fn every_operation_has_a_summary() {
        let document = document();

        for (path, item) in document["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                let summary = operation["summary"].as_str().unwrap_or_default();

                assert!(
                    !summary.is_empty(),
                    "{method} {path} is missing an OpenAPI summary/description"
                );
                assert!(
                    summary.len() <= 120,
                    "{method} {path} summary is too long ({} chars): {summary}",
                    summary.len()
                );
            }
        }
    }
}
