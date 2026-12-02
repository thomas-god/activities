use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::http::{
    AppState,
    handlers::training::types::{
        APITimeseriesWindow, APITrainingMetricFilters, APITrainingMetricScope,
        APITrainingMetricSource, APITrainingMetricSummary, APITrainingMetricTarget,
    },
};
use activities_auth::infra::http::AuthenticatedUser;
use activities_core::{
    domain::{
        activity::{models::ActivityMetric, ports::IActivityService},
        preferences::ports::IPreferencesService,
        shared::UserId,
        training::{
            models::{
                TrainingMetricActivityFilters, TrainingMetricId, TrainingMetricName,
                TrainingMetricScope, TrainingMetricSource, TrainingMetricTarget,
                TrainingMetricWindow, TrainingPeriodId,
            },
            ports::{
                ITrainingService, UpdateTrainingMetricError, UpdateTrainingMetricNameError,
                UpdateTrainingMetricNameRequest, UpdateTrainingMetricRequest,
            },
        },
    },
    infra::parser::ParseFile,
};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct UpdateTrainingMetricBody {
    name: String,
    source: APITrainingMetricSource,
    window: Option<APITimeseriesWindow>,
    #[serde(default)]
    summary: APITrainingMetricSummary,
    #[serde(default)]
    target: Option<APITrainingMetricTarget>,
}

/// Update a training metric definition.
#[utoipa::path(
    patch,
    path = "/training/metrics/{metric_id}",
    tags = ["Training Metrics"],
    params(("metric_id" = String, Path, description = "Training metric identifier")),
    request_body = UpdateTrainingMetricBody,
    responses(
        (status = 201, description = "Training metric updated"),
        (status = 400, body = crate::http::public::error::ApiErrorResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse),
        (status = 404, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all)]
pub async fn update_training_metric<
    AS: IActivityService,
    PF: ParseFile,
    TS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TS, PS>>,
    Path(metric_id): Path<Uuid>,
    axum::Json(body): axum::Json<UpdateTrainingMetricBody>,
) -> StatusCode {
    let metric_id = TrainingMetricId::from(&metric_id.to_string());

    let Ok(request) = build_request(user.user().clone(), metric_id, body) else {
        return StatusCode::BAD_REQUEST;
    };

    match state
        .training_metrics_service
        .update_training_metric(request)
        .await
    {
        Ok(_) => StatusCode::CREATED,
        Err(UpdateTrainingMetricError::MetricDoesNotExist(_)) => StatusCode::NOT_FOUND,
        Err(err) => {
            if matches!(&err, UpdateTrainingMetricError::Unknown(_)) {
                tracing::error!("Error updating training metric: {}", err.to_string());
            }
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

fn build_request(
    user: UserId,
    metric: TrainingMetricId,
    body: UpdateTrainingMetricBody,
) -> Result<UpdateTrainingMetricRequest, String> {
    let name = TrainingMetricName::from(body.name);

    let target = body
        .target
        .map(TrainingMetricTarget::try_from)
        .transpose()
        .map_err(|_| "Invalid target unit".to_string())?;

    Ok(UpdateTrainingMetricRequest::new(
        user,
        metric,
        name,
        TrainingMetricSource::try_from(&body.source)?,
        body.window.map(TrainingMetricWindow::from),
        body.summary.into(),
        target,
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    use crate::{
        domain::activity::models::Unit,
        http::handlers::training::types::{APIActivitySource, APITrainingMetricActivityGroupBy},
    };

    #[test]
    fn test_deserialize_required_fields_only() {
        let json = r#"{
            "name": "New Metric Name",
            "source": {
                "type": "activity",
                "metric": {"metric": "Calories"}
            }
        }"#;
        let body: UpdateTrainingMetricBody = serde_json::from_str(json).unwrap();
        assert_eq!(body.name, "New Metric Name".to_string());
        assert_eq!(
            body.source,
            APITrainingMetricSource::Activity(APIActivitySource::new(
                ActivityMetric::Calories,
                APITrainingMetricActivityGroupBy::none(),
                APITrainingMetricFilters::default()
            ))
        );
        assert!(body.window.is_none());
    }

    #[test]
    fn test_deserialize_missing_required_metric_fails() {
        let json = r#"{"name": "New Metric Name"}"#;
        let result: Result<UpdateTrainingMetricBody, _> = serde_json::from_str(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_scope_payload_conversion_to_global() {
        let payload = APITrainingMetricScope::Global;
        let scope: TrainingMetricScope = payload.into();
        assert!(matches!(scope, TrainingMetricScope::Global));
    }

    #[test]
    fn test_build_request_with_target() {
        let json = r#"{
            "name": "New Metric Name",
            "source": {"type": "activity", "metric": {"metric": "Calories"}},
            "target": {"value": 2000.0, "unit": "kcal"}
        }"#;
        let body: UpdateTrainingMetricBody = serde_json::from_str(json).unwrap();

        let req = build_request(
            UserId::test_default(),
            TrainingMetricId::from("metric-id"),
            body,
        )
        .unwrap();

        let target = req.target().as_ref().expect("target should be set");
        assert_eq!(target.value(), 2000.0);
        assert_eq!(target.unit(), Unit::KiloCalorie);
    }

    #[test]
    fn test_build_request_with_invalid_target_unit_rejected() {
        let json = r#"{
            "name": "New Metric Name",
            "source": {"type": "activity", "metric": {"metric": "Calories"}},
            "target": {"value": 2000.0, "unit": "parsec"}
        }"#;
        let body: UpdateTrainingMetricBody = serde_json::from_str(json).unwrap();

        assert!(
            build_request(
                UserId::test_default(),
                TrainingMetricId::from("metric-id"),
                body,
            )
            .is_err()
        );
    }
}
