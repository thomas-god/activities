use crate::http::error_status::ApiErrorStatus;
use std::str::FromStr;

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::{
            models::HooperIndexPatch,
            ports::{HooperIndexError, ITrainingService, SaveHooperIndexRequest},
        },
    },
    http::{AppState, handlers::training::types::APIHooperIndexPatch},
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

/// Body of the `PATCH /app/api/training/hooper-index/{date}` request.
///
/// Fields are optional and follow the patch semantics described on [`APIHooperIndexPatch`]:
/// omitted fields are left untouched, `null` clears them and a value in `1..=10` sets them.
#[derive(Debug, Deserialize)]
pub struct UpdateHooperIndexBody {
    #[serde(flatten)]
    patch: APIHooperIndexPatch,
}

/// Save or update the Hooper index for a date.
#[utoipa::path(
    patch,
    path = "/training/hooper-index/{date}",
    tags = ["Feedback, Weight & Nutrition"],
    params(("date" = String, Path, description = "Date (YYYY-MM-DD)")),
    request_body = APIHooperIndexPatch,
    responses(
        (status = 204, description = "Feedback saved"),
        (status = 400, body = crate::http::public::error::ApiErrorResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn save_hooper_index<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(date): Path<String>,
    Json(payload): Json<UpdateHooperIndexBody>,
) -> Result<StatusCode, StatusCode> {
    let date = NaiveDate::from_str(&date).map_err(|_| StatusCode::BAD_REQUEST)?;
    let patch = HooperIndexPatch::try_from(payload.patch).map_err(|_| StatusCode::BAD_REQUEST)?;
    let req = SaveHooperIndexRequest::new(user.user().clone(), date, patch);

    match state.training_metrics_service.save_hooper_index(req).await {
        Ok(_) => Ok(StatusCode::NO_CONTENT),
        Err(err) => {
            if matches!(&err, HooperIndexError::Unknown(_)) {
                tracing::error!("Error updating hooper index: {}", err);
            }
            Err(err.status_code())
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::http::shared::PatchField;

    use super::*;

    #[test]
    fn test_payload_distinguishes_absent_null_and_value() {
        let body: UpdateHooperIndexBody =
            serde_json::from_str(r#"{ "fatigue": 5, "sleep": null }"#).unwrap();

        assert_eq!(body.patch.fatigue, PatchField::Set(5));
        assert_eq!(body.patch.sleep, PatchField::Clear);
        assert_eq!(body.patch.pain, PatchField::Absent);
        assert_eq!(body.patch.stress, PatchField::Absent);
        assert_eq!(body.patch.mood, PatchField::Absent);
    }

    #[test]
    fn test_payload_accepts_empty_object() {
        let body: UpdateHooperIndexBody = serde_json::from_str(r#"{}"#).unwrap();

        assert_eq!(body.patch, APIHooperIndexPatch::default());
    }
}
