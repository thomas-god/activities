use crate::http::error_status::ApiErrorStatus;
use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        shared::UserId,
        training::{
            models::TrainingNoteContent,
            ports::{CreateTrainingNoteError, CreateTrainingNoteRequest, ITrainingService},
        },
    },
    http::AppState,
};
use activities_auth::infra::http::AuthenticatedUser;
use activities_core::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::models::{TrainingNoteDate, TrainingNoteTitle},
    },
    infra::parser::ParseFile,
};

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateTrainingNoteBody {
    title: Option<String>,
    content: String,
    date: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct CreateTrainingNoteResponse {
    id: String,
}

fn build_request(
    body: CreateTrainingNoteBody,
    user: &UserId,
) -> Result<CreateTrainingNoteRequest, StatusCode> {
    let date = TrainingNoteDate::try_from(body.date).map_err(|_| StatusCode::BAD_REQUEST)?;

    Ok(CreateTrainingNoteRequest::new(
        user.clone(),
        body.title.map(TrainingNoteTitle::from),
        TrainingNoteContent::from(body.content),
        date,
    ))
}

impl ApiErrorStatus for CreateTrainingNoteError {
    fn status_code(self) -> StatusCode {
        StatusCode::UNPROCESSABLE_ENTITY
    }
}

/// Create a training note.
#[utoipa::path(
    post,
    path = "/training/notes",
    tags = ["Training Notes"],
    request_body = CreateTrainingNoteBody,
    responses(
        (status = 201, body = CreateTrainingNoteResponse),
        (status = 400, body = crate::http::public::error::ApiErrorResponse),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn create_training_note<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Json(payload): Json<CreateTrainingNoteBody>,
) -> Result<Json<CreateTrainingNoteResponse>, StatusCode> {
    let req = build_request(payload, user.user())?;

    match state
        .training_metrics_service
        .create_training_note(req)
        .await
    {
        Ok(note_id) => Ok(Json(CreateTrainingNoteResponse {
            id: note_id.to_string(),
        })),
        Err(err) => {
            if matches!(&err, CreateTrainingNoteError::Unknown(_)) {
                tracing::error!("Error creating training note: {}", err.to_string());
            }
            Err(err.status_code())
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn test_payload_format() {
        assert!(
            serde_json::from_str::<CreateTrainingNoteBody>(
                r#"{
            "content": "This is a test training note",
            "date": "2025-10-27"
        }"#,
            )
            .is_ok()
        );

        assert!(
            serde_json::from_str::<CreateTrainingNoteBody>(
                r#"{
            "content": "",
            "date": "2025-10-27"
        }"#,
            )
            .is_ok()
        );
    }

    #[test]
    fn test_payload_format_missing_content() {
        assert!(serde_json::from_str::<CreateTrainingNoteBody>(r#"{}"#,).is_err());
    }

    #[test]
    fn test_payload_format_missing_date() {
        assert!(
            serde_json::from_str::<CreateTrainingNoteBody>(
                r#"{
            "content": "This is a test training note"
        }"#,
            )
            .is_err()
        );
    }

    #[test]
    fn test_build_request_with_invalid_date() {
        let body = CreateTrainingNoteBody {
            title: None,
            content: "Test content".to_string(),
            date: "invalid-date".to_string(),
        };
        let user = UserId::new();
        let result = build_request(body, &user);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), StatusCode::BAD_REQUEST);
    }
}
