use std::collections::HashMap;

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize, de};

use crate::{
    domain::{
        activity::{
            models::{ActivityMetricSource, DEFAULT_METRICS, TimeseriesMetric, ToUnit, Unit},
            ports::IActivityService,
        },
        preferences::ports::IPreferencesService,
        training::{
            models::{
                SportFilter, TrainingMetricDefinition, TrainingMetricGranularity,
                TrainingMetricValues, TrainingPeriod, TrainingPeriodId, TrainingPeriodSports,
            },
            ports::ITrainingService,
        },
    },
    http::{
        AppState,
        handlers::{activities::activity_schema::PublicActivity, training::types::SportsResponse},
    },
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[schema(as = TrainingPeriodDetails)]
pub struct ResponseBody {
    id: String,
    start: NaiveDate,
    end: Option<NaiveDate>,
    name: String,
    sports: SportsResponse,
    note: Option<String>,
    activities: Vec<PublicActivity>,
}

/// Get a training period with its activities.
#[utoipa::path(
    get,
    path = "/training/periods/{period_id}",
    tags = ["Training Periods"],
    params(("period_id" = String, Path, description = "Training period identifier")),
    responses(
        (status = 200, body = ResponseBody),
        (status = 401, body = crate::http::public::error::ApiErrorResponse),
        (status = 404, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_training_period<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(period_id): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let Some(period_with_activities) = state
        .training_metrics_service
        .get_training_period_with_activities_with_metrics(
            user.user(),
            &TrainingPeriodId::from(&period_id),
            &DEFAULT_METRICS,
        )
        .await
    else {
        return Err(StatusCode::NOT_FOUND);
    };

    let period = period_with_activities.period();
    let activities: Vec<PublicActivity> = period_with_activities
        .activities()
        .iter()
        .map(|(activity, metrics)| PublicActivity::from(activity, metrics))
        .collect();

    let body = ResponseBody {
        id: period.id().to_string(),
        start: *period.start(),
        end: *period.end(),
        name: period.name().to_string(),
        sports: SportsResponse::from(period.sports()),
        note: period.note().clone(),
        activities,
    };

    Ok(Json(body))
}
