use axum::{
    Extension,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use uuid::Uuid;

use crate::http::AppState;
use activities_auth::infra::http::AuthenticatedUser;
use activities_core::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::{
            models::TrainingPeriodId,
            ports::{DeleteTrainingPeriodError, DeleteTrainingPeriodRequest, ITrainingService},
        },
    },
    infra::parser::ParseFile,
};

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

/// Delete a training period.
#[utoipa::path(
    delete,
    path = "/training/periods/{period_id}",
    tags = ["Training Periods"],
    params(("period_id" = String, Path, description = "Training period identifier")),
    responses(
        (status = 204, description = "Training period deleted"),
        (status = 401, body = crate::http::public::error::ApiErrorResponse),
        (status = 404, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all)]
pub async fn delete_training_period<
    AS: IActivityService,
    PF: ParseFile,
    TS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TS, PS>>,
    Path(period_id): Path<Uuid>,
) -> Response {
    let request = DeleteTrainingPeriodRequest::new(
        user.user().clone(),
        TrainingPeriodId::from(&period_id.to_string()),
    );

    match state
        .training_metrics_service
        .delete_training_period(request)
        .await
    {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(DeleteTrainingPeriodError::PeriodDoesNotExist(_)) => (
            StatusCode::NOT_FOUND,
            axum::Json(ErrorResponse {
                error: "Training period does not exist".to_string(),
            }),
        )
            .into_response(),
        Err(DeleteTrainingPeriodError::Unknown(e)) => {
            tracing::error!("Error deleting training period: {:?}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(ErrorResponse {
                    error: "Internal server error".to_string(),
                }),
            )
                .into_response()
        }
    }
}
