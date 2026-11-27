use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        activity::ports::IActivityService,
        preferences::ports::IPreferencesService,
        training::{
            models::{SportFilter, TrainingPeriod, TrainingPeriodSports},
            ports::ITrainingService,
        },
    },
    http::{AppState, handlers::training::types::SportsResponse},
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

#[derive(Debug, Clone, Deserialize)]
pub struct QueryParams {
    ref_date: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseBody(Vec<ResponseBodyItem>);

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[schema(as = ActiveTrainingPeriodItem)]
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

#[utoipa::path(
    get,
    path = "/training/periods/active",
    params(("ref_date" = String, Query, description = "Reference date (YYYY-MM-DD)")),
    responses(
        (status = 200, body = [ResponseBodyItem]),
        (status = 401, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_active_training_periods<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Query(params): Query<QueryParams>,
) -> Result<impl IntoResponse, StatusCode> {
    let res = state
        .training_metrics_service
        .get_active_training_periods(user.user(), &params.ref_date)
        .await;

    let body = ResponseBody(res.into_iter().map(ResponseBodyItem::from).collect());

    Ok(Json(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use serde_json::from_str;

    #[test]
    fn test_query_params_deserialize() {
        let json = r#"{"ref_date": "2025-11-15"}"#;
        let params: QueryParams = from_str(json).unwrap();
        assert_eq!(
            params.ref_date,
            NaiveDate::from_ymd_opt(2025, 11, 15).unwrap()
        );
    }

    #[test]
    fn test_response_body_item_serialize() {
        use activities_core::domain::{
            shared::UserId,
            training::models::{TrainingPeriodId, TrainingPeriodSports},
        };

        let period = TrainingPeriod::new(
            TrainingPeriodId::new(),
            UserId::from("test_user".to_string()),
            NaiveDate::from_ymd_opt(2025, 10, 1).unwrap(),
            Some(NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()),
            "Q4 2025".to_string(),
            TrainingPeriodSports::new(None),
            Some("Test note".to_string()),
        )
        .unwrap();

        let item = ResponseBodyItem::from(period.clone());

        assert_eq!(item.id, period.id().to_string());
        assert_eq!(item.start, *period.start());
        assert_eq!(item.end, *period.end());
        assert_eq!(item.name, period.name());
        assert_eq!(item.note, period.note().clone());
    }
}
