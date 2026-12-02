use std::collections::HashMap;

use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::{DateTime, FixedOffset, Local, NaiveDate};
use serde::{Deserialize, Serialize, de};

use crate::{
    domain::{
        activity::{
            models::{ActivityMetricSource, ActivityStatistic, TimeseriesMetric, ToUnit, Unit},
            ports::IActivityService,
        },
        preferences::ports::IPreferencesService,
        training::{
            models::{
                SportFilter, TrainingMetricDefinition, TrainingMetricGranularity,
                TrainingMetricValues, TrainingPeriod, TrainingPeriodSports,
            },
            ports::ITrainingService,
        },
    },
    http::{AppState, handlers::training::types::SportsResponse},
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

#[derive(Debug, Clone, Serialize)]
pub struct ResponseBody(Vec<ResponseBodyItem>);

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[schema(as = TrainingPeriodListItem)]
pub struct ResponseBodyItem {
    id: String,
    start: NaiveDate,
    end: Option<NaiveDate>,
    name: String,
    sports: SportsResponse,
    note: Option<String>,
}

impl From<TrainingPeriod> for ResponseBodyItem {
    fn from(value: TrainingPeriod) -> Self {
        Self {
            id: value.id().to_string(),
            start: *value.start(),
            end: *value.end(),
            name: value.name().to_string(),
            sports: SportsResponse::from(value.sports()),
            note: value.note().clone(),
        }
    }
}

/// List training periods.
#[utoipa::path(
    get,
    path = "/training/periods",
    tags = ["Training Periods"],
    responses(
        (status = 200, body = [ResponseBodyItem]),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_training_periods<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
) -> Result<impl IntoResponse, StatusCode> {
    let res = state
        .training_metrics_service
        .get_training_periods(user.user())
        .await;

    let body = ResponseBody(res.into_iter().map(ResponseBodyItem::from).collect());

    Ok(Json(body))
}
