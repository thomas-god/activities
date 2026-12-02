use crate::http::error_status::ApiErrorStatus;
use axum::{
    Extension,
    extract::{Path, State},
    http::StatusCode,
};

use crate::{
    domain::{
        activity::{
            models::ActivityId,
            ports::{DeleteActivityError, DeleteActivityRequest, IActivityService},
        },
        preferences::ports::IPreferencesService,
        training::ports::ITrainingService,
    },
    http::AppState,
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

impl ApiErrorStatus for DeleteActivityError {
    fn status_code(self) -> StatusCode {
        match self {
            DeleteActivityError::ActivityDoesNotExist(_) => StatusCode::NOT_FOUND,
            DeleteActivityError::UserDoesNotOwnActivity(_, _) => StatusCode::FORBIDDEN,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }
}

/// Delete an activity.
#[utoipa::path(
    delete,
    path = "/activities/{activity_id}",
    tags = ["Activities"],
    params(("activity_id" = String, Path, description = "Activity identifier")),
    responses(
        (status = 200, description = "Activity deleted"),
        (status = 401, body = crate::http::public::error::ApiErrorResponse),
        (status = 404, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all)]
pub async fn delete_activity<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(activity_id): Path<String>,
) -> StatusCode {
    let req = DeleteActivityRequest::new(user.user().clone(), ActivityId::from(&activity_id));
    match state.activity_service.delete_activity(req).await {
        Ok(()) => StatusCode::OK,
        Err(err) => {
            if matches!(err, DeleteActivityError::Unknown(_)) {
                tracing::error!(
                    "Error while deleting activity {}: {}",
                    activity_id,
                    err.to_string()
                )
            }
            err.status_code()
        }
    }
}
