use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::{
    domain::{
        activity::{
            models::DEFAULT_METRICS,
            ports::{IActivityService, ListActivitiesFilters},
        },
        preferences::ports::IPreferencesService,
        shared::DateRange,
        training::ports::ITrainingService,
    },
    http::AppState,
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

use super::activity_schema::PublicActivity;

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct Filters {
    limit: Option<usize>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
}

impl From<Filters> for ListActivitiesFilters {
    fn from(value: Filters) -> Self {
        let date_range = match (value.start_date, value.end_date) {
            (Some(start), Some(end)) => Some(DateRange::new(start, end)),
            _ => None,
        };
        Self::empty()
            .set_limit(value.limit)
            .set_date_range(date_range)
    }
}

/// List activities, most recent first, with optional limit and date range.
#[utoipa::path(
    get,
    path = "/activities",
    tags = ["Activities"],
    params(Filters),
    responses(
        (status = 200, body = [PublicActivity]),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn list_activities<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Query(filters): Query<Filters>,
) -> Result<Json<Vec<PublicActivity>>, StatusCode> {
    let activities = match state
        .activity_service
        .list_activities_with_metrics(user.user(), &filters.into(), &DEFAULT_METRICS)
        .await
    {
        Ok(activities) => activities,
        Err(err) => {
            tracing::error!("Error while getting all activities: {}", err.to_string());
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    Ok(Json(
        activities
            .iter()
            .map(|(activity, metrics)| PublicActivity::from(activity, metrics))
            .collect(),
    ))
}
