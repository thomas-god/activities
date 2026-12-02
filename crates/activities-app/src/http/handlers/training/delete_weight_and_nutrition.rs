use crate::http::error_status::ApiErrorStatus;
use std::str::FromStr;

use axum::{
    Extension,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::NaiveDate;

use crate::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::ports::{
            DeleteWeightAndNutritionRequest, ITrainingService, WeightAndNutritionError,
        },
    },
    http::AppState,
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

/// Delete weight and nutrition values for a date.
#[utoipa::path(
    delete,
    path = "/training/weight-and-nutrition/{date}",
    tags = ["Feedback, Weight & Nutrition"],
    params(("date" = String, Path, description = "Date (YYYY-MM-DD)")),
    responses(
        (status = 204, description = "Weight and nutrition entry deleted"),
        (status = 400, body = crate::http::public::error::ApiErrorResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn delete_weight_and_nutrition<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(date): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let date = NaiveDate::from_str(&date).map_err(|_| StatusCode::BAD_REQUEST)?;
    let req = DeleteWeightAndNutritionRequest::new(user.user().clone(), date);

    match state
        .training_metrics_service
        .delete_weight_and_nutrition(req)
        .await
    {
        Ok(_) => Ok(StatusCode::NO_CONTENT),
        Err(err) => {
            if matches!(&err, WeightAndNutritionError::Unknown(_)) {
                tracing::error!("Error deleting weight and nutrition: {}", err);
            }
            Err(err.status_code())
        }
    }
}
