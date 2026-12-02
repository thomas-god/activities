use crate::http::error_status::ApiErrorStatus;
use std::str::FromStr;

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::NaiveDate;

use crate::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::ports::{ITrainingService, WeightAndNutritionError},
    },
    http::{AppState, handlers::training::types::APIWeightAndNutrition},
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

/// Returns the weight and nutrition values for a given date.
///
/// A date without stored values is reported as an entry with every measure unset rather than a
/// `404`, so callers can always treat the response shape the same way.
#[utoipa::path(
    get,
    path = "/training/weight-and-nutrition/{date}",
    tags = ["Feedback, Weight & Nutrition"],
    params(("date" = String, Path, description = "Date (YYYY-MM-DD)")),
    responses(
        (status = 200, body = APIWeightAndNutrition),
        (status = 400, body = crate::http::public::error::ApiErrorResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_weight_and_nutrition<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(date): Path<String>,
) -> Result<Json<APIWeightAndNutrition>, StatusCode> {
    let date = NaiveDate::from_str(&date).map_err(|_| StatusCode::BAD_REQUEST)?;

    match state
        .training_metrics_service
        .get_weight_and_nutrition(user.user(), &date)
        .await
    {
        Ok(value) => Ok(Json(APIWeightAndNutrition::from(
            &value.unwrap_or_default(),
        ))),
        Err(err) => {
            if matches!(&err, WeightAndNutritionError::Unknown(_)) {
                tracing::error!("Error getting weight and nutrition: {}", err);
            }
            Err(err.status_code())
        }
    }
}
