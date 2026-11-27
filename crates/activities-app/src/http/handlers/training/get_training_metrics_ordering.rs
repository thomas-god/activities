use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::{
            models::TrainingMetricId,
            ports::{GetTrainingMetricsOrderingError, ITrainingService},
        },
    },
    http::{AppState, handlers::training::types::APITrainingMetricScope},
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

#[derive(Debug, Deserialize)]
pub struct GetTrainingMetricsOrderingQuery {
    #[serde(flatten)]
    scope: APITrainingMetricScope,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct GetTrainingMetricsOrderingResponse {
    metric_ids: Vec<String>,
}

/// # Example
/// GET /app/api/training/metrics/ordering?type=global
/// GET /app/api/training/metrics/ordering?type=trainingPeriod&trainingPeriodId=5e410a51-9274-4a1d-bdaa-db69a1c4874b
#[utoipa::path(
    get,
    path = "/training/metrics/ordering",
    params(
        ("type" = String, Query, description = "global or trainingPeriod"),
        ("trainingPeriodId" = Option<String>, Query, description = "Required when type is trainingPeriod")
    ),
    responses(
        (status = 200, body = GetTrainingMetricsOrderingResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err(Debug))]
pub async fn get_training_metrics_ordering<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Query(query): Query<GetTrainingMetricsOrderingQuery>,
) -> Result<Json<GetTrainingMetricsOrderingResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = query.scope.into();

    let ordering = match state
        .training_metrics_service
        .get_training_metrics_ordering(user.user(), &scope)
        .await
    {
        Ok(ordering) => ordering,
        Err(err) => {
            if matches!(&err, GetTrainingMetricsOrderingError::Unknown(_)) {
                tracing::error!(
                    "Error getting training metrics ordering: {}",
                    err.to_string()
                );
            }
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": format!("Failed to get metrics ordering: {}", err) }),
                ),
            ));
        }
    };

    Ok(Json(GetTrainingMetricsOrderingResponse {
        metric_ids: ordering.ids().iter().map(|id| id.to_string()).collect(),
    }))
}
