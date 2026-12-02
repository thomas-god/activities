use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::{
    domain::{
        activity::{
            models::{ActivityId, DEFAULT_METRICS},
            ports::{GetActivityError, IActivityService},
        },
        preferences::ports::IPreferencesService,
        training::{
            models::TrainingPeriodId,
            ports::{ActivityWithTrainingContextError, ITrainingService},
        },
    },
    http::AppState,
    parser::ParseFile,
};
use activities_auth::infra::http::AuthenticatedUser;

use super::activity_schema::PublicActivityWithTimeseries;

#[derive(Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct GetActivityQuery {
    /// Enrich activity in the context of this training period
    pub period_id: Option<String>,
}

/// Get a single activity, including its timeseries and duration curves.
#[utoipa::path(
    get,
    path = "/activities/{activity_id}",
    tags = ["Activities"],
    params(
        ("activity_id" = String, Path, description = "Activity identifier"),
        GetActivityQuery
    ),
    responses(
        (status = 200, body = PublicActivityWithTimeseries),
        (status = 401, body = crate::http::public::error::ApiErrorResponse),
        (status = 404, body = crate::http::public::error::ApiErrorResponse)
    ),
    security(("api_key" = []))
)]
#[tracing::instrument(skip_all, err)]
pub async fn get_activity<
    AS: IActivityService,
    PF: ParseFile,
    TMS: ITrainingService,
    PS: IPreferencesService,
>(
    Extension(user): Extension<AuthenticatedUser>,
    State(state): State<AppState<AS, PF, TMS, PS>>,
    Path(activity_id): Path<String>,
    Query(query): Query<GetActivityQuery>,
) -> Result<Json<PublicActivityWithTimeseries>, StatusCode> {
    let period_id = query.period_id.as_deref().map(TrainingPeriodId::from);

    match state
        .training_metrics_service
        .get_activity_with_training_context(
            user.user(),
            &ActivityId::from(&activity_id),
            &DEFAULT_METRICS,
            period_id,
        )
        .await
    {
        Ok(activity) => Ok(Json(PublicActivityWithTimeseries::from(&activity))),
        Err(ActivityWithTrainingContextError::ActivityDoesNotExist(_id)) => {
            Err(StatusCode::NOT_FOUND)
        }
        Err(ActivityWithTrainingContextError::Unknown(err)) => {
            tracing::error!(
                "Error while getting activity {}: {}",
                activity_id,
                err.to_string()
            );
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Arc, vec};

    use axum::extract::Path;
    use chrono::{DateTime, FixedOffset};
    use mockall::predicate::eq;

    use crate::{
        domain::{
            activity::{
                models::{
                    ActiveTime, Activity, ActivityDuration, ActivityDurationCurves, ActivityId,
                    ActivityMetric, ActivityMetrics, ActivityStartTime, ActivityStatistic,
                    ActivityStatistics, ActivityTimeseries, ActivityWithParsedData, Sport,
                    Timeseries, TimeseriesActiveTime, TimeseriesMetric, TimeseriesTime,
                    TimeseriesValue,
                },
                ports::GetActivityError,
                services::test_utils::MockActivityService,
            },
            preferences::services::tests_utils::MockPreferencesService,
            shared::UserId,
            training::{
                models::{
                    ActivityWithTrainingContext, HooperIndex, SubjectiveScale, TrainingContext,
                },
                services::test_utils::MockTrainingService,
            },
        },
        http::handlers::activities::activity_schema::{
            PublicActivity, PublicActivityTimeseries, PublicHooperIndex, PublicMetricValue,
            PublicTimeseries, PublicTimeseriesValue, PublicTrainingContext,
        },
        parser::test_utils::MockFileParser,
    };

    use super::{PublicActivityWithTimeseries, *};

    #[tokio::test]
    async fn test_get_activity_exists() {
        let target_id = "target_id".to_string();
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_activity_with_training_context()
            .returning(|_, _, _, _| {
                Ok(ActivityWithTrainingContext::new(
                    ActivityWithParsedData::new(
                        Activity::new_empty(
                            ActivityId::from("target_id"),
                            UserId::test_default(),
                            ActivityStartTime::new(
                                "2025-09-03T00:00:00Z"
                                    .parse::<DateTime<FixedOffset>>()
                                    .unwrap(),
                            ),
                            ActivityDuration::from(1200.),
                            Sport::IndoorCycling,
                        ),
                        ActivityTimeseries::new(
                            TimeseriesTime::new(vec![0, 1, 2]),
                            TimeseriesActiveTime::new(vec![
                                ActiveTime::Running(0),
                                ActiveTime::Running(1),
                                ActiveTime::Running(2),
                            ]),
                            vec![],
                            vec![Timeseries::new(
                                TimeseriesMetric::Power,
                                vec![
                                    Some(TimeseriesValue::Int(120)),
                                    None,
                                    Some(TimeseriesValue::Int(130)),
                                ],
                            )],
                        )
                        .unwrap(),
                        ActivityStatistics::new(HashMap::from([(
                            ActivityStatistic::Duration,
                            1200.,
                        )])),
                        ActivityDurationCurves::default(),
                    ),
                    TrainingContext::new(
                        Some(70.0),
                        vec![],
                        HooperIndex::new(
                            Some(SubjectiveScale::try_from(6).unwrap()),
                            None,
                            Some(SubjectiveScale::try_from(3).unwrap()),
                            None,
                            Some(SubjectiveScale::try_from(8).unwrap()),
                        ),
                    ),
                    ActivityMetrics::new(HashMap::from([(ActivityMetric::Duration, Some(1200.))])),
                ))
            });
        let file_parser = MockFileParser::test_default();
        let activity_service = MockActivityService::test_default();

        let state = axum::extract::State(AppState {
            activity_service: Arc::new(activity_service),
            training_metrics_service: Arc::new(training_service),
            file_parser: Arc::new(file_parser),
            preferences_service: Arc::new(MockPreferencesService::new()),
        });
        let path = Path("target_id".to_string());

        let response = get_activity(
            Extension(AuthenticatedUser::new(UserId::test_default())),
            state,
            path,
            Query(GetActivityQuery::default()),
        )
        .await;
        assert!(response.is_ok());
        let response = response.unwrap();
        assert_eq!(
            response.0,
            PublicActivityWithTimeseries {
                activity: PublicActivity {
                    id: target_id,
                    name: None,
                    sport: "IndoorCycling".to_string(),
                    sport_category: Some("Cycling".to_string()),
                    start_time: "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                    rpe: None,
                    workout_type: None,
                    nutrition: None,
                    feedback: None,
                    metrics: HashMap::from([(
                        "Duration".to_string(),
                        PublicMetricValue::new(1200., "s".to_string())
                    )]),
                },
                timeseries: PublicActivityTimeseries {
                    time: vec![0, 1, 2],
                    active_time: vec![Some(0), Some(1), Some(2)],
                    metrics: HashMap::from([(
                        "Power".to_string(),
                        PublicTimeseries {
                            unit: "W".to_string(),
                            values: vec![
                                Some(PublicTimeseriesValue::Int(120)),
                                None,
                                Some(PublicTimeseriesValue::Int(130))
                            ]
                        }
                    )]),
                    laps: vec![]
                },
                training_context: PublicTrainingContext {
                    weight: Some(70.0),
                    best_duration_curves: vec![],
                    hooper_index: PublicHooperIndex {
                        fatigue: Some(6),
                        sleep: None,
                        pain: Some(3),
                        stress: None,
                        mood: Some(8),
                    }
                },
                duration_curves: vec![],
            }
        );
    }

    #[tokio::test]
    async fn test_get_activity_does_not_exist() {
        let mut training_service = MockTrainingService::new();
        training_service
            .expect_get_activity_with_training_context()
            .with(
                eq(UserId::test_default()),
                eq(ActivityId::from("target_id")),
                eq(DEFAULT_METRICS),
                eq(None),
            )
            .returning(|_, _, _, _| {
                Err(ActivityWithTrainingContextError::ActivityDoesNotExist(
                    ActivityId::from("target_id"),
                ))
            });

        let file_parser = MockFileParser::test_default();
        let activity_service = MockActivityService::test_default();

        let state = axum::extract::State(AppState {
            activity_service: Arc::new(activity_service),
            training_metrics_service: Arc::new(training_service),
            file_parser: Arc::new(file_parser),
            preferences_service: Arc::new(MockPreferencesService::new()),
        });
        let path = Path("target_id".to_string());

        let response = get_activity(
            Extension(AuthenticatedUser::new(UserId::test_default())),
            state,
            path,
            Query(GetActivityQuery::default()),
        )
        .await;
        assert!(response.is_err());
        let response = response.unwrap_err();
        assert_eq!(response, StatusCode::NOT_FOUND);
    }
}
