use axum::{Extension, Json, response::IntoResponse};

use crate::domain::activity::models::DEFAULT_METRICS;
use activities_auth::infra::http::AuthenticatedUser;

#[utoipa::path(
    get,
    path = "/activities/default-metrics",
    responses(
        (status = 200, description = "Default activity metric definitions"),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all)]
pub async fn get_default_activity_metrics(
    Extension(_user): Extension<AuthenticatedUser>,
) -> impl IntoResponse {
    Json(&DEFAULT_METRICS)
}
