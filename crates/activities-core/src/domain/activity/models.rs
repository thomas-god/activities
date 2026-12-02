use std::{
    collections::{HashMap, hash_map::Iter},
    fmt::{self},
    hash::Hash,
    ops::Div,
    str::FromStr,
};

use chrono::{DateTime, FixedOffset};
use derive_more::{AsRef, Constructor, Display, From, Into};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{
    search::models::{SearchDocument, SearchDocumentEvent, SearchDocumentType},
    shared::UserId,
};

pub const DEFAULT_METRICS: [ActivityMetric; 11] = [
    ActivityMetric::Calories,
    ActivityMetric::Duration,
    ActivityMetric::Elevation,
    ActivityMetric::Distance,
    ActivityMetric::ActiveDuration,
    ActivityMetric::AvgSpeed,
    ActivityMetric::AvgPace,
    ActivityMetric::AvgHeartRate,
    ActivityMetric::MaxHeartRate,
    ActivityMetric::AvgPower,
    ActivityMetric::NormalizedPower,
];

///////////////////////////////////////////////////////////////////
/// ACTIVITY
///////////////////////////////////////////////////////////////////

#[derive(Clone, Debug)]
pub struct Activity {
    id: ActivityId,
    user: UserId,
    name: Option<ActivityName>,
    start_time: ActivityStartTime,
    duration: ActivityDuration,
    sport: Sport,
    rpe: Option<ActivityRpe>,
    workout_type: Option<WorkoutType>,
    nutrition: Option<ActivityNutrition>,
    feedback: Option<ActivityFeedback>,
}

#[allow(clippy::too_many_arguments)]
/// An [Activity] is an entity representing a single sport activity or training session.
impl Activity {
    pub fn new(
        id: ActivityId,
        user: UserId,
        name: Option<ActivityName>,
        start_time: ActivityStartTime,
        duration: ActivityDuration,
        sport: Sport,
        rpe: Option<ActivityRpe>,
        workout_type: Option<WorkoutType>,
        nutrition: Option<ActivityNutrition>,
        feedback: Option<ActivityFeedback>,
    ) -> Self {
        Self {
            id,
            user,
            name,
            start_time,
            sport,
            duration,
            rpe,
            workout_type,
            nutrition,
            feedback,
        }
    }

    /// Create a new [Activity] with its optional fields set to None.
    pub fn new_empty(
        id: ActivityId,
        user: UserId,
        start_time: ActivityStartTime,
        duration: ActivityDuration,
        sport: Sport,
    ) -> Self {
        Self {
            id,
            user,
            name: ActivityName::empty(),
            start_time,
            duration,
            sport,
            rpe: ActivityRpe::empty(),
            workout_type: WorkoutType::empty(),
            nutrition: ActivityNutrition::empty(),
            feedback: ActivityFeedback::empty(),
        }
    }

    /// An [Activity]'s natural key if a key generated from its defining fields. Two activities with
    /// identical natural keys should be considered identical/duplicate regardless of their
    /// technical [Activity::id].
    pub fn natural_key(&self) -> ActivityNaturalKey {
        ActivityNaturalKey(format!(
            "{}:{}:{}:{}",
            self.user,
            self.sport,
            self.start_time,
            self.duration.as_f64()
        ))
    }

    pub fn id(&self) -> &ActivityId {
        &self.id
    }

    pub fn user(&self) -> &UserId {
        &self.user
    }

    pub fn name(&self) -> Option<&ActivityName> {
        self.name.as_ref()
    }

    pub fn start_time(&self) -> &ActivityStartTime {
        &self.start_time
    }

    pub fn duration(&self) -> &ActivityDuration {
        &self.duration
    }

    pub fn sport(&self) -> &Sport {
        &self.sport
    }

    pub fn rpe(&self) -> &Option<ActivityRpe> {
        &self.rpe
    }

    pub fn workout_type(&self) -> &Option<WorkoutType> {
        &self.workout_type
    }

    pub fn nutrition(&self) -> &Option<ActivityNutrition> {
        &self.nutrition
    }

    pub fn feedback(&self) -> &Option<ActivityFeedback> {
        &self.feedback
    }

    pub fn patch(self, patch: ActivityPatch) -> Self {
        Self {
            // Immutable fields
            id: self.id,
            user: self.user,
            start_time: self.start_time,
            duration: self.duration,
            sport: self.sport,
            // Fields that can be patched
            name: patch.name.unwrap_or(self.name),
            rpe: patch.rpe.unwrap_or(self.rpe),
            workout_type: patch.workout_type.unwrap_or(self.workout_type),
            nutrition: patch.nutrition.unwrap_or(self.nutrition),
            feedback: patch.feedback.unwrap_or(self.feedback),
        }
    }

    pub fn to_search_document(
        &self,
        event: SearchDocumentEvent,
        now: chrono::DateTime<chrono::Utc>,
    ) -> SearchDocument {
        let content = [
            self.name()
                .as_ref()
                .map(|name| name.to_string())
                .unwrap_or_default(),
            self.feedback()
                .as_ref()
                .map(|feedback| feedback.to_string())
                .unwrap_or_default(),
            self.nutrition()
                .as_ref()
                .map(|nutrition| nutrition.details.clone().unwrap_or_default())
                .unwrap_or_default(),
        ]
        .join(" ")
        .trim()
        .to_string();
        SearchDocument::new(
            SearchDocumentType::Activity,
            self.id().to_string(),
            self.user.clone(),
            event,
            content,
            now,
        )
    }
}

/// Optionnally patch an activity's fields.
/// Double Option<Option<...>> to allow partial update, i.e. without needing to specify fields that
/// are not patched.
#[derive(Debug, Clone, Constructor, Default)]
pub struct ActivityPatch {
    name: Option<Option<ActivityName>>,
    rpe: Option<Option<ActivityRpe>>,
    workout_type: Option<Option<WorkoutType>>,
    nutrition: Option<Option<ActivityNutrition>>,
    feedback: Option<Option<ActivityFeedback>>,
}

impl ActivityPatch {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.rpe.is_none()
            && self.workout_type.is_none()
            && self.nutrition.is_none()
            && self.feedback.is_none()
    }

    pub fn name(name: Option<ActivityName>) -> Self {
        Self {
            name: Some(name),
            ..Default::default()
        }
    }

    pub fn rpe(rpe: Option<ActivityRpe>) -> Self {
        Self {
            rpe: Some(rpe),
            ..Default::default()
        }
    }

    pub fn workout(workout: Option<WorkoutType>) -> Self {
        Self {
            workout_type: Some(workout),
            ..Default::default()
        }
    }

    pub fn nutrition(nutrition: Option<ActivityNutrition>) -> Self {
        Self {
            nutrition: Some(nutrition),
            ..Default::default()
        }
    }

    pub fn feedback(feedback: Option<ActivityFeedback>) -> Self {
        Self {
            feedback: Some(feedback),
            ..Default::default()
        }
    }
}

/// [Activity] enriched with data parsed from the raw file ([ActivityTimeseries], [ActivityStatistics]).
#[derive(Clone, Debug, Constructor)]
pub struct ActivityWithParsedData {
    activity: Activity,
    timeseries: ActivityTimeseries,
    statistics: ActivityStatistics,
    duration_curves: ActivityDurationCurves,
}

impl ActivityWithParsedData {
    pub fn activity(&self) -> &Activity {
        &self.activity
    }

    pub fn id(&self) -> &ActivityId {
        self.activity.id()
    }

    pub fn natural_key(&self) -> ActivityNaturalKey {
        self.activity.natural_key()
    }

    pub fn user(&self) -> &UserId {
        self.activity.user()
    }

    pub fn name(&self) -> Option<&ActivityName> {
        self.activity.name()
    }

    pub fn start_time(&self) -> &ActivityStartTime {
        self.activity.start_time()
    }

    pub fn duration(&self) -> &ActivityDuration {
        self.activity.duration()
    }

    pub fn sport(&self) -> &Sport {
        self.activity.sport()
    }

    pub fn statistics(&self) -> &ActivityStatistics {
        &self.statistics
    }

    pub fn rpe(&self) -> &Option<ActivityRpe> {
        &self.activity.rpe
    }

    pub fn workout_type(&self) -> &Option<WorkoutType> {
        &self.activity.workout_type
    }

    pub fn nutrition(&self) -> &Option<ActivityNutrition> {
        &self.activity.nutrition
    }

    pub fn feedback(&self) -> &Option<ActivityFeedback> {
        &self.activity.feedback
    }

    pub fn timeseries(&self) -> &ActivityTimeseries {
        &self.timeseries
    }

    pub fn active_duration(&self) -> ActivityDuration {
        self.timeseries.active_time.duration().map_or_else(
            || self.activity.duration,
            |duration| ActivityDuration::from(duration as f64),
        )
    }

    pub fn duration_curves(&self) -> &ActivityDurationCurves {
        &self.duration_curves
    }

    pub fn patch(self, patch: ActivityPatch) -> Self {
        Self {
            activity: self.activity.patch(patch),
            timeseries: self.timeseries,
            statistics: self.statistics,
            duration_curves: self.duration_curves,
        }
    }

    pub fn recompute_duration_curves(self) -> Self {
        let curves = ActivityDurationCurves::from(&self.activity, &self.timeseries);

        Self {
            activity: self.activity,
            timeseries: self.timeseries,
            statistics: self.statistics,
            duration_curves: curves,
        }
    }
}

/// Technical ID of an [Activity].
#[derive(Clone, Debug, Display, PartialEq, Eq, PartialOrd, Ord, AsRef, Hash)]
pub struct ActivityId(String);

impl ActivityId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl Default for ActivityId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Constructor)]
pub struct ActivityName(String);

impl fmt::Display for ActivityName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<&str> for ActivityName {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl ActivityName {
    pub fn empty() -> Option<ActivityName> {
        None
    }
}

/// Rate of Perceived Exertion (RPE) - a value from 1 to 10
#[derive(Clone, Debug, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ActivityRpe {
    One = 1,
    Two = 2,
    Three = 3,
    Four = 4,
    Five = 5,
    Six = 6,
    Seven = 7,
    Eight = 8,
    Nine = 9,
    Ten = 10,
}

impl ActivityRpe {
    pub fn empty() -> Option<ActivityRpe> {
        None
    }

    pub fn range(&self) -> ActivityRpeRange {
        ActivityRpeRange::from(self)
    }

    pub fn value(&self) -> u8 {
        *self as u8
    }
}

impl From<ActivityRpe> for u8 {
    fn from(rpe: ActivityRpe) -> Self {
        rpe as u8
    }
}

impl TryFrom<u8> for ActivityRpe {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(ActivityRpe::One),
            2 => Ok(ActivityRpe::Two),
            3 => Ok(ActivityRpe::Three),
            4 => Ok(ActivityRpe::Four),
            5 => Ok(ActivityRpe::Five),
            6 => Ok(ActivityRpe::Six),
            7 => Ok(ActivityRpe::Seven),
            8 => Ok(ActivityRpe::Eight),
            9 => Ok(ActivityRpe::Nine),
            10 => Ok(ActivityRpe::Ten),
            _ => Err(format!(
                "Invalid RPE value: {}. Must be between 1 and 10",
                value
            )),
        }
    }
}

impl fmt::Display for ActivityRpe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActivityRpeRange {
    Easy,
    Moderate,
    Hard,
    VeryHard,
    Maximum,
}

impl From<&ActivityRpe> for ActivityRpeRange {
    fn from(value: &ActivityRpe) -> Self {
        match *value {
            ActivityRpe::One | ActivityRpe::Two | ActivityRpe::Three => Self::Easy,
            ActivityRpe::Four | ActivityRpe::Five | ActivityRpe::Six => Self::Moderate,
            ActivityRpe::Seven | ActivityRpe::Eight => Self::Hard,
            ActivityRpe::Nine => Self::VeryHard,
            ActivityRpe::Ten => Self::Maximum,
        }
    }
}

impl fmt::Display for ActivityRpeRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match *self {
            Self::Easy => "easy",
            Self::Moderate => "moderate",
            Self::Hard => "hard",
            Self::VeryHard => "very_hard",
            Self::Maximum => "maximum",
        };
        write!(f, "{}", s)
    }
}

/// Workout type categorizes the nature of a training session.
#[derive(Clone, Debug, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum WorkoutType {
    Easy,
    Tempo,
    Intervals,
    LongRun,
    Race,
    CrossTraining,
}

impl WorkoutType {
    pub fn empty() -> Option<WorkoutType> {
        None
    }
}

impl FromStr for WorkoutType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "easy" => Ok(WorkoutType::Easy),
            "tempo" => Ok(WorkoutType::Tempo),
            "intervals" => Ok(WorkoutType::Intervals),
            "long_run" | "longrun" => Ok(WorkoutType::LongRun),
            "race" => Ok(WorkoutType::Race),
            "cross_training" => Ok(WorkoutType::CrossTraining),
            _ => Err(format!(
                "Invalid training type: '{}'. Must be one of: easy, tempo, intervals, long_run, race",
                s
            )),
        }
    }
}

impl fmt::Display for WorkoutType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            WorkoutType::Easy => "easy",
            WorkoutType::Tempo => "tempo",
            WorkoutType::Intervals => "intervals",
            WorkoutType::LongRun => "long_run",
            WorkoutType::Race => "race",
            WorkoutType::CrossTraining => "cross_training",
        };
        write!(f, "{}", s)
    }
}

/// Bonk status indicates whether the athlete experienced a bonk (energy depletion) during the activity.
#[derive(Clone, Debug, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum BonkStatus {
    /// No bonk occurred
    None,
    /// Bonk occurred - athlete experienced energy depletion
    Bonked,
}

impl FromStr for BonkStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "none" => Ok(BonkStatus::None),
            "bonked" => Ok(BonkStatus::Bonked),
            _ => Err(format!(
                "Invalid bonk status: '{}'. Must be one of: none, bonked",
                s
            )),
        }
    }
}

impl fmt::Display for BonkStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            BonkStatus::None => "none",
            BonkStatus::Bonked => "bonked",
        };
        write!(f, "{}", s)
    }
}

/// Nutrition and hydration tracking for an activity.
/// Includes bonk status and optional details about nutrition/hydration intake.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Constructor, Serialize, Deserialize)]
pub struct ActivityNutrition {
    bonk_status: BonkStatus,
    details: Option<String>,
}

impl ActivityNutrition {
    pub fn empty() -> Option<ActivityNutrition> {
        None
    }
}

impl ActivityNutrition {
    pub fn bonk_status(&self) -> BonkStatus {
        self.bonk_status
    }

    pub fn details(&self) -> Option<&str> {
        self.details.as_deref()
    }
}

/// Free-form text feedback about an activity.
/// Can include subjective impressions, training notes, or any other commentary.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActivityFeedback(String);

impl fmt::Display for ActivityFeedback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl From<&str> for ActivityFeedback {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for ActivityFeedback {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl ActivityFeedback {
    pub fn empty() -> Option<ActivityFeedback> {
        None
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Display, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActivityNaturalKey(String);

impl From<&str> for ActivityNaturalKey {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

#[derive(Clone, Debug, Display, PartialEq, Eq, PartialOrd, Ord, Hash, From, Into, Copy)]
pub struct ActivityStartTime(DateTime<FixedOffset>);

impl ActivityStartTime {
    pub fn new(datetime: DateTime<FixedOffset>) -> Self {
        Self(datetime)
    }

    pub fn from_timestamp(timestamp: usize) -> Option<Self> {
        DateTime::from_timestamp(timestamp as i64, 0).map(|dt| Self(dt.fixed_offset()))
    }

    pub fn datetime(&self) -> &DateTime<FixedOffset> {
        &self.0
    }

    pub fn naive_date(&self) -> chrono::NaiveDate {
        self.0.date_naive()
    }
}

#[derive(Clone, Debug, Display, PartialEq, PartialOrd, From, Into, Copy, Constructor, Default)]
pub struct ActivityDuration(f64);

impl ActivityDuration {
    pub fn as_f64(&self) -> &f64 {
        &self.0
    }
}

#[derive(Clone, Debug, Copy, PartialEq, Display, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Sport {
    Running,
    TrailRunning,
    IndoorRunning,
    TrackRunning,

    Walking,
    Hiking,
    Mountaineering,
    IndoorWalking,
    Snowshoeing,

    Cycling,
    IndoorCycling,
    MountainBiking,
    Cyclocross,
    TrackCycling,
    EBiking,
    GravelCycling,

    Rowing,
    IndoorRowing,

    Swimming,
    OpenWaterSwimming,

    StandUpPaddleboarding,
    Surfing,
    Wakeboarding,
    WaterSkiing,
    Windsurfing,
    Kitesurfing,
    Wakesurfing,
    Sailing,
    Snorkeling,

    Whitewater,
    Paddling,
    Kayaking,
    Rafting,

    AlpineSki,
    CrossCountrySkiing,
    Snowboarding,

    InlineSkating,

    Hiit,
    CardioTraining,
    StrengthTraining,
    Yoga,
    Pilates,

    Climbing,
    IndoorClimbing,
    Bouldering,

    Soccer,
    Baseball,
    Cricket,
    AmericanFootball,
    Basketball,
    Rugby,
    Hockey,
    Lacrosse,
    Volleyball,

    Racket,
    Tennis,
    Pickleball,
    Padel,
    Squash,
    Badminton,
    Racquetball,
    TableTennis,

    Boxing,
    MixedMartialArts,
    Golf,

    Other,
}

pub struct InvalidSport {}

impl FromStr for Sport {
    type Err = InvalidSport;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "Running" => Ok(Self::Running),
            "TrailRunning" => Ok(Self::TrailRunning),
            "IndoorRunning" => Ok(Self::IndoorRunning),
            "TrackRunning" => Ok(Self::TrackRunning),

            "Walking" => Ok(Self::Walking),
            "Hiking" => Ok(Self::Hiking),
            "Mountaineering" => Ok(Self::Mountaineering),
            "IndoorWalking" => Ok(Self::IndoorWalking),
            "Snowshoeing" => Ok(Self::Snowshoeing),

            "Cycling" => Ok(Self::Cycling),
            "IndoorCycling" => Ok(Self::IndoorCycling),
            "MountainBiking" => Ok(Self::MountainBiking),
            "Cyclocross" => Ok(Self::Cyclocross),
            "TrackCycling" => Ok(Self::TrackCycling),
            "EBiking" => Ok(Self::EBiking),
            "GravelCycling" => Ok(Self::GravelCycling),

            "Rowing" => Ok(Self::Rowing),
            "IndoorRowing" => Ok(Self::IndoorRowing),

            "Swimming" => Ok(Self::Swimming),
            "OpenWaterSwimming" => Ok(Self::OpenWaterSwimming),

            "StandUpPaddleboarding" => Ok(Self::StandUpPaddleboarding),
            "Surfing" => Ok(Self::Surfing),
            "Wakeboarding" => Ok(Self::Wakeboarding),
            "WaterSkiing" => Ok(Self::WaterSkiing),
            "Windsurfing" => Ok(Self::Windsurfing),
            "Kitesurfing" => Ok(Self::Kitesurfing),
            "Wakesurfing" => Ok(Self::Wakesurfing),
            "Sailing" => Ok(Self::Sailing),
            "Snorkeling" => Ok(Self::Snorkeling),

            "Whitewater" => Ok(Self::Whitewater),
            "Paddling" => Ok(Self::Paddling),
            "Kayaking" => Ok(Self::Kayaking),
            "Rafting" => Ok(Self::Rafting),

            "AlpineSki" => Ok(Self::AlpineSki),
            "CrossCountrySkiing" => Ok(Self::CrossCountrySkiing),
            "Snowboarding" => Ok(Self::Snowboarding),

            "InlineSkating" => Ok(Self::InlineSkating),

            "Hiit" => Ok(Self::Hiit),
            "CardioTraining" => Ok(Self::CardioTraining),
            "StrengthTraining" => Ok(Self::StrengthTraining),
            "Yoga" => Ok(Self::Yoga),
            "Pilates" => Ok(Self::Pilates),

            "Climbing" => Ok(Self::Climbing),
            "IndoorClimbing" => Ok(Self::IndoorClimbing),
            "Bouldering" => Ok(Self::Bouldering),

            "Soccer" => Ok(Self::Soccer),
            "Baseball" => Ok(Self::Baseball),
            "Basketball" => Ok(Self::Basketball),
            "Rugby" => Ok(Self::Rugby),
            "Hockey" => Ok(Self::Hockey),
            "Lacrosse" => Ok(Self::Lacrosse),
            "Volleyball" => Ok(Self::Volleyball),
            "Cricket" => Ok(Self::Cricket),
            "AmericanFootball" => Ok(Self::AmericanFootball),

            "Racket" => Ok(Self::Racket),
            "Tennis" => Ok(Self::Tennis),
            "Pickleball" => Ok(Self::Pickleball),
            "Padel" => Ok(Self::Padel),
            "Squash" => Ok(Self::Squash),
            "Badminton" => Ok(Self::Badminton),
            "Racquetball" => Ok(Self::Racquetball),
            "TableTennis" => Ok(Self::TableTennis),

            "Boxing" => Ok(Self::Boxing),
            "MixedMartialArts" => Ok(Self::MixedMartialArts),
            "Golf" => Ok(Self::Golf),

            "Other" => Ok(Self::Other),
            _ => Err(InvalidSport {}),
        }
    }
}

impl Sport {
    pub fn category(&self) -> Option<SportCategory> {
        match self {
            Self::Running | Self::TrailRunning | Self::IndoorRunning | Self::TrackRunning => {
                Some(SportCategory::Running)
            }

            Self::Walking
            | Self::Hiking
            | Self::Mountaineering
            | Self::IndoorWalking
            | Self::Snowshoeing => Some(SportCategory::Walking),

            Self::Cycling
            | Self::IndoorCycling
            | Self::MountainBiking
            | Self::Cyclocross
            | Self::TrackCycling
            | Self::EBiking
            | Self::GravelCycling => Some(SportCategory::Cycling),

            Self::Rowing | Self::IndoorRowing => Some(SportCategory::Rowing),

            Self::Swimming | Self::OpenWaterSwimming => Some(SportCategory::Swimming),

            Self::StandUpPaddleboarding
            | Self::Surfing
            | Self::Wakeboarding
            | Self::WaterSkiing
            | Self::Windsurfing
            | Self::Kitesurfing
            | Self::Wakesurfing
            | Self::Sailing
            | Self::Snorkeling => Some(SportCategory::WaterSports),

            Self::Whitewater | Self::Paddling | Self::Kayaking | Self::Rafting => {
                Some(SportCategory::WaterSports)
            }

            Self::AlpineSki | Self::CrossCountrySkiing | Self::Snowboarding => {
                Some(SportCategory::Ski)
            }

            Self::InlineSkating => None,

            Self::Hiit
            | Self::CardioTraining
            | Self::StrengthTraining
            | Self::Yoga
            | Self::Pilates => Some(SportCategory::Cardio),

            Self::Climbing | Self::IndoorClimbing | Self::Bouldering => {
                Some(SportCategory::Climbing)
            }

            Self::Soccer
            | Self::Baseball
            | Self::Basketball
            | Self::Rugby
            | Self::Hockey
            | Self::Lacrosse
            | Self::Volleyball
            | Self::AmericanFootball
            | Self::Cricket => Some(SportCategory::TeamSports),

            Self::Racket
            | Self::Tennis
            | Self::Pickleball
            | Self::Padel
            | Self::Squash
            | Self::Badminton
            | Self::Racquetball
            | Self::TableTennis => Some(SportCategory::Racket),

            Self::Boxing => None,
            Self::MixedMartialArts => None,
            Self::Golf => None,

            Self::Other => None,
        }
    }
}

#[derive(Clone, Debug, Copy, PartialEq, Display, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SportCategory {
    Running,
    Cycling,
    Swimming,
    Walking,
    Rowing,
    WaterSports,
    Ski,
    Cardio,
    Climbing,
    TeamSports,
    Racket,
}

#[derive(Clone, Debug, Constructor, Default, Serialize, Deserialize, PartialEq)]
pub struct ActivityStatistics(HashMap<ActivityStatistic, f64>);

impl ActivityStatistics {
    pub fn get(&self, stat: &ActivityStatistic) -> Option<&f64> {
        self.0.get(stat)
    }

    pub fn items(&self) -> HashMap<String, f64> {
        HashMap::from_iter(
            self.0
                .iter()
                .map(|(stat, value)| (stat.to_string(), *value)),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Display, Serialize, Deserialize)]
pub enum ActivityStatistic {
    Duration,
    Calories,
    Elevation,
    Distance,
    NormalizedPower,
}

impl ToUnit for ActivityStatistic {
    fn unit(&self) -> Unit {
        match self {
            Self::Duration => Unit::Second,
            Self::Calories => Unit::KiloCalorie,
            Self::Elevation => Unit::Meter,
            Self::Distance => Unit::Meter,
            Self::NormalizedPower => Unit::Watt,
        }
    }
}

/// Trait to represent the associated physical unit (e.g., meters, watt) of some value.
pub trait ToUnit {
    fn unit(&self) -> Unit;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    KiloCalorie,
    Meter,
    Kilometer,
    MeterPerSecond,
    KilometerPerHour,
    SecondPerMeter,
    SecondPerKilometer,
    Watt,
    BeatPerMinute,
    RevolutionPerMinute,
    Second,
    NumberOfActivities,
    Degree,
    Gram,
    Kilogram,
    Liter,
    AlcoholUnit,
    Null,
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = match self {
            Self::KiloCalorie => "kcal",
            Self::Meter => "m",
            Self::Kilometer => "km",
            Self::MeterPerSecond => "m/s",
            Self::KilometerPerHour => "km/h",
            // TODO: typo ? s:m => s/m
            Self::SecondPerMeter => "s:m",
            Self::SecondPerKilometer => "s/km",
            Self::Watt => "W",
            Self::BeatPerMinute => "bpm",
            Self::RevolutionPerMinute => "rpm",
            Self::Second => "s",
            Self::NumberOfActivities => "activities",
            Self::Degree => "°",
            Self::Gram => "g",
            Self::Kilogram => "kg",
            Self::Liter => "L",
            Self::AlcoholUnit => "u",
            Self::Null => "",
        };

        write!(f, "{}", unit)
    }
}

impl FromStr for Unit {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "kcal" => Ok(Self::KiloCalorie),
            "m" => Ok(Self::Meter),
            "km" => Ok(Self::Kilometer),
            "m/s" => Ok(Self::MeterPerSecond),
            "km/h" => Ok(Self::KilometerPerHour),
            "s:m" => Ok(Self::SecondPerMeter),
            "s/km" => Ok(Self::SecondPerKilometer),
            "W" => Ok(Self::Watt),
            "bpm" => Ok(Self::BeatPerMinute),
            "rpm" => Ok(Self::RevolutionPerMinute),
            "s" => Ok(Self::Second),
            "activities" => Ok(Self::NumberOfActivities),
            "g" => Ok(Self::Gram),
            "kg" => Ok(Self::Kilogram),
            "L" => Ok(Self::Liter),
            "u" => Ok(Self::AlcoholUnit),
            "°" => Ok(Self::Degree),
            "" => Ok(Self::Null),
            _ => Err(format!("Unknown Unit: {s}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Display, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ActivityMetric {
    // From activity's raw stats
    Duration,
    Calories,
    Elevation,
    Distance,
    NormalizedPower,

    // Derived from activity's timeseries
    ActiveDuration,

    MaxSpeed,
    MinSpeed,
    AvgSpeed,

    MaxPower,
    MinPower,
    AvgPower,

    MaxHeartRate,
    MinHeartRate,
    AvgHeartRate,

    MaxCadence,
    MinCadence,
    AvgCadence,

    MaxAltitude,
    MinAltitude,
    AvgAltitude,

    MaxPace,
    MinPace,
    AvgPace,

    // Other
    NumberOfActivity,
}

impl ActivityMetric {
    pub fn compute_value(&self, activity: &ActivityWithParsedData) -> Option<f64> {
        match self.source() {
            ActivityMetricSource::Statistic(stat) => activity.statistics().get(&stat).cloned(),
            ActivityMetricSource::Timeseries((metric, aggregate)) => {
                aggregate.value_from_timeseries(&metric, activity)
            }
            ActivityMetricSource::ActiveDuration => Some(*activity.active_duration().as_f64()),
            ActivityMetricSource::NumberOfActivities => Some(1.),
        }
    }

    pub fn source(&self) -> ActivityMetricSource {
        match self {
            // Raw stats
            Self::Duration => ActivityMetricSource::Statistic(ActivityStatistic::Duration),
            Self::Calories => ActivityMetricSource::Statistic(ActivityStatistic::Calories),
            Self::Elevation => ActivityMetricSource::Statistic(ActivityStatistic::Elevation),
            Self::Distance => ActivityMetricSource::Statistic(ActivityStatistic::Distance),
            Self::NormalizedPower => {
                ActivityMetricSource::Statistic(ActivityStatistic::NormalizedPower)
            }

            // Derived from timeseries
            Self::ActiveDuration => ActivityMetricSource::ActiveDuration,

            Self::MaxSpeed => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Speed,
                TimeseriesAggregate::Max,
            )),
            Self::MinSpeed => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Speed,
                TimeseriesAggregate::Min,
            )),
            Self::AvgSpeed => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Speed,
                TimeseriesAggregate::Average,
            )),

            Self::MaxPower => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Power,
                TimeseriesAggregate::Max,
            )),
            Self::MinPower => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Power,
                TimeseriesAggregate::Min,
            )),
            Self::AvgPower => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Power,
                TimeseriesAggregate::Average,
            )),

            Self::MaxHeartRate => ActivityMetricSource::Timeseries((
                TimeseriesMetric::HeartRate,
                TimeseriesAggregate::Max,
            )),
            Self::MinHeartRate => ActivityMetricSource::Timeseries((
                TimeseriesMetric::HeartRate,
                TimeseriesAggregate::Min,
            )),
            Self::AvgHeartRate => ActivityMetricSource::Timeseries((
                TimeseriesMetric::HeartRate,
                TimeseriesAggregate::Average,
            )),

            Self::MaxCadence => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Cadence,
                TimeseriesAggregate::Max,
            )),
            Self::MinCadence => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Cadence,
                TimeseriesAggregate::Min,
            )),
            Self::AvgCadence => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Cadence,
                TimeseriesAggregate::Average,
            )),

            Self::MaxAltitude => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Altitude,
                TimeseriesAggregate::Max,
            )),
            Self::MinAltitude => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Altitude,
                TimeseriesAggregate::Min,
            )),
            Self::AvgAltitude => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Altitude,
                TimeseriesAggregate::Average,
            )),

            Self::MaxPace => {
                ActivityMetricSource::Timeseries((TimeseriesMetric::Pace, TimeseriesAggregate::Max))
            }
            Self::MinPace => {
                ActivityMetricSource::Timeseries((TimeseriesMetric::Pace, TimeseriesAggregate::Min))
            }
            Self::AvgPace => ActivityMetricSource::Timeseries((
                TimeseriesMetric::Pace,
                TimeseriesAggregate::Average,
            )),

            // Other
            Self::NumberOfActivity => ActivityMetricSource::NumberOfActivities,
        }
    }

    pub fn unit(&self) -> Unit {
        self.source().unit()
    }
}

#[derive(Debug, Clone, Constructor, Default, PartialEq)]
pub struct ActivityMetrics(HashMap<ActivityMetric, Option<f64>>);

impl ActivityMetrics {
    pub fn contains_key(&self, metric: &ActivityMetric) -> bool {
        self.0.contains_key(metric)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn insert(&mut self, metric: ActivityMetric, value: Option<f64>) {
        let _ = self.0.insert(metric, value);
    }

    pub fn get(&self, metric: &ActivityMetric) -> Option<&Option<f64>> {
        self.0.get(metric)
    }

    pub fn iter(&self) -> Iter<'_, ActivityMetric, Option<f64>> {
        self.0.iter()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ActivityMetricSource {
    Statistic(ActivityStatistic),
    Timeseries((TimeseriesMetric, TimeseriesAggregate)),
    ActiveDuration,
    NumberOfActivities,
}

impl ToUnit for ActivityMetricSource {
    fn unit(&self) -> Unit {
        match self {
            Self::Statistic(stat) => stat.unit(),
            Self::Timeseries((metric, _)) => metric.unit(),
            Self::ActiveDuration => Unit::Second,
            Self::NumberOfActivities => Unit::NumberOfActivities,
        }
    }
}

impl TryFrom<&ActivityMetricSource> for ActivityMetric {
    type Error = String;

    fn try_from(value: &ActivityMetricSource) -> Result<Self, Self::Error> {
        match value {
            ActivityMetricSource::Statistic(statistic) => Ok(match statistic {
                ActivityStatistic::Calories => ActivityMetric::Calories,
                ActivityStatistic::Distance => ActivityMetric::Distance,
                ActivityStatistic::Duration => ActivityMetric::Duration,
                ActivityStatistic::NormalizedPower => ActivityMetric::NormalizedPower,
                ActivityStatistic::Elevation => ActivityMetric::Elevation,
            }),
            ActivityMetricSource::Timeseries((metric, aggregate)) => match (metric, aggregate) {
                (TimeseriesMetric::Speed, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgSpeed)
                }
                (TimeseriesMetric::Speed, TimeseriesAggregate::Min) => Ok(ActivityMetric::MinSpeed),
                (TimeseriesMetric::Speed, TimeseriesAggregate::Max) => Ok(ActivityMetric::MaxSpeed),

                (TimeseriesMetric::Power, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgPower)
                }
                (TimeseriesMetric::Power, TimeseriesAggregate::Min) => Ok(ActivityMetric::MinPower),
                (TimeseriesMetric::Power, TimeseriesAggregate::Max) => Ok(ActivityMetric::MaxPower),

                (TimeseriesMetric::HeartRate, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgHeartRate)
                }
                (TimeseriesMetric::HeartRate, TimeseriesAggregate::Min) => {
                    Ok(ActivityMetric::MinHeartRate)
                }
                (TimeseriesMetric::HeartRate, TimeseriesAggregate::Max) => {
                    Ok(ActivityMetric::MaxHeartRate)
                }

                (TimeseriesMetric::Cadence, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgCadence)
                }
                (TimeseriesMetric::Cadence, TimeseriesAggregate::Min) => {
                    Ok(ActivityMetric::MinCadence)
                }
                (TimeseriesMetric::Cadence, TimeseriesAggregate::Max) => {
                    Ok(ActivityMetric::MaxCadence)
                }

                (TimeseriesMetric::Altitude, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgAltitude)
                }
                (TimeseriesMetric::Altitude, TimeseriesAggregate::Min) => {
                    Ok(ActivityMetric::MinAltitude)
                }
                (TimeseriesMetric::Altitude, TimeseriesAggregate::Max) => {
                    Ok(ActivityMetric::MaxAltitude)
                }

                (TimeseriesMetric::Pace, TimeseriesAggregate::Average) => {
                    Ok(ActivityMetric::AvgPace)
                }
                (TimeseriesMetric::Pace, TimeseriesAggregate::Min) => Ok(ActivityMetric::MinPace),
                (TimeseriesMetric::Pace, TimeseriesAggregate::Max) => Ok(ActivityMetric::MaxPace),

                (metric, aggregate) => Err(format!(
                    "({},{}) cannot be parsed into an ActivityMetricV2",
                    metric, aggregate
                )),
            },
            ActivityMetricSource::ActiveDuration => Ok(ActivityMetric::ActiveDuration),
            ActivityMetricSource::NumberOfActivities => Ok(ActivityMetric::NumberOfActivity),
        }
    }
}

impl TryFrom<ActivityMetricSource> for ActivityMetric {
    type Error = String;

    fn try_from(value: ActivityMetricSource) -> Result<Self, Self::Error> {
        Self::try_from(&value)
    }
}
///////////////////////////////////////////////////////////////////
// Duration-curve
///////////////////////////////////////////////////////////////////

#[derive(Debug, Clone, Copy, PartialEq, Display)]
pub enum DurationCurveType {
    Power,
    Pace,
}
impl DurationCurveType {
    pub fn unit(&self) -> Unit {
        match self {
            Self::Pace => Unit::MeterPerSecond,
            Self::Power => Unit::Watt,
        }
    }
}

pub const DURATION_CURVE_DURATIONS_SECOND: [usize; 12] = [
    5,
    10,
    30,
    60,
    2 * 60,
    5 * 60,
    10 * 60,
    20 * 60,
    30 * 60,
    60 * 60,
    2 * 60 * 60,
    5 * 60 * 60,
];

/// Duration curve from an activity's timeseries: the highest rolling average values found for
/// a set of durations, i.e. the highest average power or the highest average speed (the pace
/// conversion is left to the consumer).
#[derive(Debug, Clone, Constructor, PartialEq)]
pub struct ActivityDurationCurve {
    curve_type: DurationCurveType,
    values: [Option<f32>; 12],
}

impl ActivityDurationCurve {
    pub fn curve_type(&self) -> DurationCurveType {
        self.curve_type
    }

    pub fn values(&self) -> &[Option<f32>; 12] {
        &self.values
    }

    pub fn unit(&self) -> Unit {
        self.curve_type.unit()
    }

    #[tracing::instrument(skip_all)]
    pub fn from(timeseries: &ActivityTimeseries, curve_type: DurationCurveType) -> Option<Self> {
        let metric = get_target_metric(timeseries, curve_type)?;

        let mut values: [Option<f32>; 12] = [None; 12];

        for (idx, duration) in DURATION_CURVE_DURATIONS_SECOND.iter().enumerate() {
            let mut best = None;
            let continuous_metric = split_values_into_pseudo_continuous_segments(
                metric.values(),
                consecutive_none_threshold(*duration),
            );

            for values in &continuous_metric {
                let local_best = match curve_type {
                    // Average power can be computed as is.
                    DurationCurveType::Power => values
                        .windows(*duration)
                        .map(|values| {
                            values.iter().fold(0.0, |acc, value| acc + value.as_f32())
                                / *duration as f32
                        })
                        .reduce(f32::max),
                    // Average speed does not use the speed metric but instead uses the
                    // monotonically increasing distance metric to compute average speed as
                    // "total distance traveled / duration". duration + 1 samples are taken
                    // to have duration seconds.
                    DurationCurveType::Pace => values
                        .windows(*duration + 1)
                        .filter_map(|values| {
                            let max = values
                                .iter()
                                .fold(f32::MIN, |acc, value| acc.max(value.as_f32()));
                            let min = values
                                .iter()
                                .fold(f32::MAX, |acc, value| acc.min(value.as_f32()));
                            let total = max - min;
                            (total > 0.).then(|| total / *duration as f32)
                        })
                        .reduce(f32::max),
                };

                best = match (best, local_best) {
                    (None, None) => None,
                    (Some(best), None) => Some(best),
                    (None, Some(best)) => Some(best),
                    (Some(best_1), Some(best_2)) => Some(best_1.max(best_2)),
                }
            }
            values[idx] = best;
        }

        Some(Self { curve_type, values })
    }
}

const fn consecutive_none_threshold(duration: usize) -> usize {
    match duration {
        duration if duration <= 10 => 1,
        duration if duration <= 30 => 3,
        duration if duration <= 5 * 60 => 15,
        duration if duration <= 30 * 60 => 30,
        duration if duration <= 60 * 60 => 60,
        _ => 5 * 60,
    }
}

fn get_target_metric(
    timeseries: &ActivityTimeseries,
    curve_type: DurationCurveType,
) -> Option<&Timeseries> {
    let target_metric = match curve_type {
        DurationCurveType::Pace => TimeseriesMetric::Distance,
        DurationCurveType::Power => TimeseriesMetric::Power,
    };

    timeseries
        .metrics()
        .iter()
        .find(|metric| metric.metric == target_metric)
}

/// Split a slice of values into multiple segments each time there are more than `threshold`
/// consecutive None values. The `None` values themselves are stripped from the resulting
/// segments.
fn split_values_into_pseudo_continuous_segments(
    metric: &[Option<TimeseriesValue>],
    threshold: usize,
) -> Vec<Vec<TimeseriesValue>> {
    let mut segments: Vec<Vec<TimeseriesValue>> = Vec::new();
    let mut current: Vec<TimeseriesValue> = Vec::new();
    let mut consecutive_none = 0;

    for value in metric {
        match value {
            Some(value) => {
                consecutive_none = 0;
                current.push(value.clone());
            }
            None => {
                consecutive_none += 1;

                if consecutive_none > threshold && !current.is_empty() {
                    segments.push(std::mem::take(&mut current));
                }
            }
        }
    }

    if !current.is_empty() {
        segments.push(current);
    }

    segments
}

#[derive(Debug, Clone, Constructor, Default)]
pub struct ActivityDurationCurves(Vec<ActivityDurationCurve>);

impl ActivityDurationCurves {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &ActivityDurationCurve> {
        self.0.iter()
    }

    pub fn from(activity: &Activity, timeseries: &ActivityTimeseries) -> Self {
        if activity.sport().category() == Some(SportCategory::Running)
            && let Some(curve) = ActivityDurationCurve::from(timeseries, DurationCurveType::Pace)
        {
            return Self::new(vec![curve]);
        }

        if activity.sport().category() == Some(SportCategory::Cycling)
            && let Some(curve) = ActivityDurationCurve::from(timeseries, DurationCurveType::Power)
        {
            return Self::new(vec![curve]);
        }

        Self::new(vec![])
    }
}

///////////////////////////////////////////////////////////////////
// TIMESERIES
///////////////////////////////////////////////////////////////////

/// An [ActivityTimeseries] is a coherent set of time dependent [TimeseriesMetric]s (plural)
/// from the same [Activity].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActivityTimeseries {
    time: TimeseriesTime,
    active_time: TimeseriesActiveTime,
    metrics: Vec<Timeseries>,
    laps: Vec<Lap>,
}

#[derive(Debug, Clone, Error)]
pub enum NewTimeseriesError {
    #[error("Different lengths for time/metrics")]
    InvalidLengths,
}

impl ActivityTimeseries {
    pub fn new(
        time: TimeseriesTime,
        active_time: TimeseriesActiveTime,
        laps: Vec<Lap>,
        metrics: Vec<Timeseries>,
    ) -> Result<Self, NewTimeseriesError> {
        if time.len() != active_time.len() {
            return Err(NewTimeseriesError::InvalidLengths);
        }

        if metrics.iter().any(|metric| metric.len() != time.len()) {
            return Err(NewTimeseriesError::InvalidLengths);
        }

        Ok(Self {
            time,
            active_time,
            laps,
            metrics,
        })
    }

    pub fn empty() -> Self {
        Self {
            time: TimeseriesTime(Vec::new()),
            active_time: TimeseriesActiveTime(Vec::new()),
            metrics: Vec::new(),
            laps: Vec::new(),
        }
    }

    pub fn time(&self) -> &TimeseriesTime {
        &self.time
    }

    pub fn active_time(&self) -> &TimeseriesActiveTime {
        &self.active_time
    }

    pub fn laps(&self) -> &[Lap] {
        &self.laps
    }

    pub fn metrics(&self) -> &[Timeseries] {
        &self.metrics
    }

    /// Returns the numeric values for the requested metric, filtering out missing entries.
    ///
    /// This scans the stored timeseries for a matching metric and collects only the
    /// present values, converting them to `f64`.
    ///
    /// # Trade-offs
    /// - Missing samples are removed, so the resulting vector may be shorter than the
    ///   original timeseries and no longer align by index with other metrics or time.
    /// - Returning `None` indicates the metric was not found; an empty vector would
    ///   indicate the metric exists but all values are missing.
    pub fn metric_values(&self, metric: &TimeseriesMetric) -> Option<Vec<f64>> {
        self.metrics.iter().find_map(|m| {
            if m.metric() == metric {
                Some(
                    m.values()
                        .iter()
                        .filter_map(|val| val.as_ref().map(f64::from))
                        .collect(),
                )
            } else {
                None
            }
        })
    }
}

/// [TimeseriesTime] represents the relative timestamp of a timeseries, starting from the
/// [Activity::start_time]. This time is strictly increasing, i.e. event when the activity is paused.
#[derive(Debug, Clone, PartialEq, Constructor, AsRef, Default)]
pub struct TimeseriesTime(Vec<usize>);

impl TimeseriesTime {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn values(&self) -> &[usize] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActiveTime {
    Running(usize),
    Paused,
}

impl ActiveTime {
    pub fn is_paused(&self) -> bool {
        matches!(self, Self::Paused)
    }

    pub fn value(&self) -> Option<usize> {
        match self {
            Self::Paused => None,
            Self::Running(dt) => Some(*dt),
        }
    }
}

/// [TimeseriesTime] represents the active time of a timeseries, i.e. it does not increase
/// when the activity is paused.
#[derive(Debug, Clone, PartialEq, Constructor, Default)]
pub struct TimeseriesActiveTime(Vec<ActiveTime>);

impl TimeseriesActiveTime {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn values(&self) -> &[ActiveTime] {
        &self.0
    }

    pub fn duration(&self) -> Option<usize> {
        self.0.iter().rev().find_map(|dt| dt.value())
    }
}

#[derive(Debug, Clone, Constructor, PartialEq)]
pub struct Lap {
    start: usize,
    end: usize,
}

impl Lap {
    pub fn start(&self) -> usize {
        self.start
    }

    pub fn end(&self) -> usize {
        self.end
    }
}

#[derive(Debug, Clone, PartialEq, Constructor)]
pub struct Timeseries {
    metric: TimeseriesMetric,
    values: Vec<Option<TimeseriesValue>>,
}

impl Timeseries {
    pub fn metric(&self) -> &TimeseriesMetric {
        &self.metric
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn values(&self) -> &[Option<TimeseriesValue>] {
        &self.values
    }
}

#[derive(Debug, Clone, PartialEq, Display, Serialize, Deserialize)]
pub enum TimeseriesMetric {
    Speed,
    Power,
    HeartRate,
    Distance,
    Cadence,
    Altitude,
    Pace,
    Latitude,
    Longitude,
}

impl ToUnit for TimeseriesMetric {
    fn unit(&self) -> Unit {
        match self {
            Self::Distance => Unit::Meter,
            Self::Power => Unit::Watt,
            Self::HeartRate => Unit::BeatPerMinute,
            Self::Speed => Unit::MeterPerSecond,
            Self::Altitude => Unit::Meter,
            Self::Cadence => Unit::RevolutionPerMinute,
            Self::Pace => Unit::SecondPerMeter,
            Self::Latitude => Unit::Degree,
            Self::Longitude => Unit::Degree,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TimeseriesValue {
    Int(usize),
    Float(f64),
}

impl From<&TimeseriesValue> for f64 {
    fn from(value: &TimeseriesValue) -> Self {
        match value {
            TimeseriesValue::Int(val) => *val as f64,
            TimeseriesValue::Float(val) => *val,
        }
    }
}

impl TimeseriesValue {
    pub fn as_f32(&self) -> f32 {
        match self {
            Self::Int(value) => *value as f32,
            Self::Float(value) => *value as f32,
        }
    }

    pub fn inverse(&self) -> Option<TimeseriesValue> {
        match self {
            TimeseriesValue::Float(val) => {
                if *val == 0. {
                    return None;
                }
                Some(Self::Float(1. / val))
            }
            TimeseriesValue::Int(val) => {
                if *val == 0 {
                    return None;
                }
                Some(Self::Float(1. / *val as f64))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Display, Serialize, Deserialize)]
pub enum TimeseriesAggregate {
    Min,
    Max,
    Average,
}

impl TimeseriesAggregate {
    pub fn value_from_timeseries(
        &self,
        metric: &TimeseriesMetric,
        activity: &ActivityWithParsedData,
    ) -> Option<f64> {
        let values = activity.timeseries().metric_values(metric)?;
        if values.is_empty() {
            return None;
        }
        let length = values.len();

        match (metric, self) {
            (TimeseriesMetric::Pace, Self::Average) => {
                let (Some(distance), duration) = (
                    activity.statistics().get(&ActivityStatistic::Distance),
                    activity.active_duration(),
                ) else {
                    return None;
                };

                if duration == ActivityDuration::from(0.0) {
                    return None;
                }

                Some(duration.as_f64().div(distance))
            }
            (_, Self::Min) => values.into_iter().reduce(f64::min),
            (_, Self::Max) => values.into_iter().reduce(f64::max),
            (_, Self::Average) => values
                .into_iter()
                .reduce(|acc, e| acc + e)
                .map(|val| val / length as f64),
        }
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn test_different_activities_different_natural_keys() {
        let first_activity = Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
        );
        let second_activity = Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Running,
        );

        assert_ne!(first_activity.natural_key(), second_activity.natural_key());
    }

    #[test]
    fn test_similar_activities_same_natural_keys() {
        let first_activity = Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
        );
        let second_activity = Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
        );

        assert_eq!(first_activity.natural_key(), second_activity.natural_key());
    }

    #[test]
    fn test_same_activity_different_user_natural_keys_not_equal() {
        let first_activity = Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
        );
        let second_activity = Activity::new_empty(
            ActivityId::new(),
            "another_user".to_string().into(),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
        );

        assert_ne!(first_activity.natural_key(), second_activity.natural_key());
    }

    fn activity_with_all_optional_fields() -> Activity {
        Activity::new(
            ActivityId::from("activity-1"),
            UserId::test_default(),
            Some(ActivityName::from("Morning Run")),
            ActivityStartTime::from_timestamp(0).unwrap(),
            ActivityDuration::default(),
            Sport::Cycling,
            Some(ActivityRpe::Five),
            Some(WorkoutType::Tempo),
            Some(ActivityNutrition::new(
                BonkStatus::None,
                Some("one gel".to_string()),
            )),
            Some(ActivityFeedback::from("legs felt good")),
        )
    }

    #[test]
    fn test_apply_patch_updates_patchable_fields() {
        let activity = activity_with_all_optional_fields();
        let patch = ActivityPatch::new(
            Some(Some(ActivityName::from("Interval Session"))),
            Some(Some(ActivityRpe::Eight)),
            Some(Some(WorkoutType::Intervals)),
            Some(Some(ActivityNutrition::new(
                BonkStatus::Bonked,
                Some("ran out of glycogen".to_string()),
            ))),
            Some(Some(ActivityFeedback::from("good session"))),
        );

        let patched = activity.patch(patch);

        assert_eq!(patched.name().unwrap().to_string(), "Interval Session");
        assert_eq!(patched.rpe().unwrap(), ActivityRpe::Eight);
        assert_eq!(patched.workout_type().unwrap(), WorkoutType::Intervals);
        let nutrition = patched.nutrition().as_ref().unwrap();
        assert_eq!(nutrition.bonk_status(), BonkStatus::Bonked);
        assert_eq!(nutrition.details(), Some("ran out of glycogen"));
        assert_eq!(
            patched.feedback().as_ref().unwrap().to_string(),
            "good session"
        );
    }

    #[test]
    fn test_apply_patch_clears_patchable_fields() {
        let activity = activity_with_all_optional_fields();
        let patch = ActivityPatch::new(Some(None), Some(None), Some(None), Some(None), Some(None));

        let patched = activity.patch(patch);

        assert!(patched.name().is_none());
        assert!(patched.rpe().is_none());
        assert!(patched.workout_type().is_none());
        assert!(patched.nutrition().is_none());
        assert!(patched.feedback().is_none());
    }

    #[test]
    fn test_apply_patch_unpatched_fields_are_kept() {
        let activity = activity_with_all_optional_fields();
        // Only the feedback is patched, the rest of the patch is `None`.
        let patch = ActivityPatch::new(
            None,
            None,
            None,
            None,
            Some(Some(ActivityFeedback::from("updated note"))),
        );

        let patched = activity.patch(patch);

        assert_eq!(patched.name().unwrap().to_string(), "Morning Run");
        assert_eq!(patched.rpe().unwrap(), ActivityRpe::Five);
        assert_eq!(patched.workout_type().unwrap(), WorkoutType::Tempo);
        assert_eq!(
            patched.nutrition().as_ref().unwrap().bonk_status(),
            BonkStatus::None
        );
        assert_eq!(
            patched.feedback().as_ref().unwrap().to_string(),
            "updated note"
        );
    }

    #[test]
    fn test_apply_patch_keeps_immutable_fields() {
        let activity = activity_with_all_optional_fields();
        let patch = ActivityPatch::new(
            Some(Some(ActivityName::from("Renamed"))),
            None,
            None,
            None,
            None,
        );

        let patched = activity.clone().patch(patch);

        assert_eq!(patched.id(), activity.id());
        assert_eq!(patched.user(), activity.user());
        assert_eq!(patched.start_time(), activity.start_time());
        assert_eq!(patched.duration(), activity.duration());
        assert_eq!(patched.sport(), activity.sport());
    }

    #[test]
    fn test_rpe_valid_values() {
        assert!(ActivityRpe::try_from(1).is_ok());
        assert!(ActivityRpe::try_from(5).is_ok());
        assert!(ActivityRpe::try_from(10).is_ok());
    }

    #[test]
    fn test_rpe_invalid_values() {
        assert!(ActivityRpe::try_from(0).is_err());
        assert!(ActivityRpe::try_from(11).is_err());
        assert!(ActivityRpe::try_from(255).is_err());
    }

    #[test]
    fn test_rpe_value_getter() {
        let rpe = ActivityRpe::try_from(7).unwrap();
        assert_eq!(rpe.value(), 7);
    }

    #[test]
    fn test_rpe_variants() {
        assert_eq!(ActivityRpe::One.value(), 1);
        assert_eq!(ActivityRpe::Five.value(), 5);
        assert_eq!(ActivityRpe::Ten.value(), 10);
    }

    #[test]
    fn test_rpe_ordering() {
        assert!(ActivityRpe::One < ActivityRpe::Five);
        assert!(ActivityRpe::Five < ActivityRpe::Ten);
        assert_eq!(ActivityRpe::Seven, ActivityRpe::Seven);
    }

    #[test]
    fn test_bonk_status_from_str() {
        assert_eq!(BonkStatus::from_str("none").unwrap(), BonkStatus::None);
        assert_eq!(BonkStatus::from_str("bonked").unwrap(), BonkStatus::Bonked);
        assert_eq!(BonkStatus::from_str("NONE").unwrap(), BonkStatus::None);
        assert_eq!(BonkStatus::from_str("BONKED").unwrap(), BonkStatus::Bonked);
        assert!(BonkStatus::from_str("invalid").is_err());
    }

    #[test]
    fn test_bonk_status_display() {
        assert_eq!(BonkStatus::None.to_string(), "none");
        assert_eq!(BonkStatus::Bonked.to_string(), "bonked");
    }
}

#[cfg(test)]
mod test_timeseries {

    use super::*;

    #[test]
    fn test_new_timeseries_ok() {
        let time = TimeseriesTime::new(vec![1, 2, 3]);
        let active_time = TimeseriesActiveTime::new(vec![
            ActiveTime::Running(1),
            ActiveTime::Running(2),
            ActiveTime::Running(3),
        ]);
        let laps = vec![];
        let metrics = vec![Timeseries::new(
            TimeseriesMetric::Power,
            vec![
                Some(TimeseriesValue::Float(1.)),
                Some(TimeseriesValue::Float(1.)),
                Some(TimeseriesValue::Float(1.)),
            ],
        )];

        assert!(ActivityTimeseries::new(time, active_time, laps, metrics).is_ok());
    }

    #[test]
    fn test_new_timeseries_invalid_active_time_len() {
        let time = TimeseriesTime::new(vec![1, 2, 3]);
        let active_time =
            TimeseriesActiveTime::new(vec![ActiveTime::Running(1), ActiveTime::Running(2)]);

        let laps = vec![];
        let metrics = vec![Timeseries::new(
            TimeseriesMetric::Power,
            vec![
                Some(TimeseriesValue::Float(1.)),
                Some(TimeseriesValue::Float(1.)),
                Some(TimeseriesValue::Float(1.)),
            ],
        )];

        assert!(ActivityTimeseries::new(time, active_time, laps, metrics).is_err());
    }

    #[test]
    fn test_new_timeseries_invalid_metric_len() {
        let time = TimeseriesTime::new(vec![1, 2, 3]);
        let active_time = TimeseriesActiveTime::new(vec![
            ActiveTime::Running(1),
            ActiveTime::Running(2),
            ActiveTime::Running(3),
        ]);
        let laps = vec![];
        let metrics = vec![Timeseries::new(
            TimeseriesMetric::Power,
            vec![
                Some(TimeseriesValue::Float(1.)),
                Some(TimeseriesValue::Float(1.)),
            ],
        )];

        assert!(ActivityTimeseries::new(time, active_time, laps, metrics).is_err());
    }

    #[test]
    fn test_timeseries_value_inverse_float() {
        let value = TimeseriesValue::Float(2.0);
        let inverse = value.inverse().unwrap();
        assert_eq!(inverse, TimeseriesValue::Float(0.5));
    }

    #[test]
    fn test_timeseries_value_inverse_float_zero() {
        let value = TimeseriesValue::Float(0.0);
        let inverse = value.inverse();
        assert!(inverse.is_none());
    }

    #[test]
    fn test_timeseries_value_inverse_int() {
        let value = TimeseriesValue::Int(4);
        let inverse = value.inverse().unwrap();
        assert_eq!(inverse, TimeseriesValue::Float(0.25));
    }

    #[test]
    fn test_timeseries_value_inverse_int_zero() {
        let value = TimeseriesValue::Int(0);
        let inverse = value.inverse();
        assert!(inverse.is_none());
    }

    #[test]
    fn test_timeseries_value_inverse_large_float() {
        let value = TimeseriesValue::Float(1000.0);
        let inverse = value.inverse().unwrap();
        assert_eq!(inverse, TimeseriesValue::Float(0.001));
    }

    #[test]
    fn test_timeseries_value_inverse_small_float() {
        let value = TimeseriesValue::Float(0.25);
        let inverse = value.inverse().unwrap();
        assert_eq!(inverse, TimeseriesValue::Float(4.0));
    }

    fn default_activity() -> ActivityWithParsedData {
        ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Cycling,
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
                        Some(TimeseriesValue::Int(10)),
                        Some(TimeseriesValue::Int(20)),
                        Some(TimeseriesValue::Int(30)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::new(HashMap::from([(ActivityStatistic::Calories, 123.3)])),
            ActivityDurationCurves::default(),
        )
    }

    #[test]
    fn test_extract_aggregated_activity_metric_no_metric_found() {
        let metric = TimeseriesMetric::Speed;
        let aggregate = TimeseriesAggregate::Min;
        let activity = default_activity();

        let res = aggregate.value_from_timeseries(&metric, &activity);
        assert!(res.is_none());
    }

    #[test]
    fn test_extract_aggregated_activity_metric_metric_is_empty() {
        let metric = TimeseriesMetric::Power;
        let aggregate = TimeseriesAggregate::Average;
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Cycling,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![]),
                TimeseriesActiveTime::new(vec![]),
                vec![],
                vec![Timeseries::new(TimeseriesMetric::Power, vec![])],
            )
            .unwrap(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        let res = aggregate.value_from_timeseries(&metric, &activity);
        assert!(res.is_none());
    }

    #[test]
    fn test_extract_aggregated_activity_metric_min_value() {
        let metric = TimeseriesMetric::Power;
        let aggregate = TimeseriesAggregate::Min;
        let activity = default_activity();

        let res = aggregate.value_from_timeseries(&metric, &activity);
        assert!(res.is_some());
        assert_eq!(res.unwrap(), 10.)
    }

    #[test]
    fn test_extract_aggregated_activity_metric_max_value() {
        let metric = TimeseriesMetric::Power;
        let aggregate = TimeseriesAggregate::Max;
        let activity = default_activity();

        let res = aggregate.value_from_timeseries(&metric, &activity);
        assert!(res.is_some());
        assert_eq!(res.unwrap(), 30.)
    }

    #[test]
    fn test_extract_aggregated_activity_metric_average_value() {
        let metric = TimeseriesMetric::Power;
        let aggregate = TimeseriesAggregate::Average;
        let activity = default_activity();

        let res = aggregate.value_from_timeseries(&metric, &activity);
        assert!(res.is_some());
        assert_eq!(res.unwrap(), 20.)
    }

    #[test]
    fn test_metric_values_existing_metric() {
        let timeseries = ActivityTimeseries::new(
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
                    Some(TimeseriesValue::Int(100)),
                    Some(TimeseriesValue::Int(200)),
                    Some(TimeseriesValue::Int(300)),
                ],
            )],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::Power);
        assert!(values.is_some());
        assert_eq!(values.unwrap(), vec![100.0, 200.0, 300.0]);
    }

    #[test]
    fn test_metric_values_nonexistent_metric() {
        let timeseries = ActivityTimeseries::new(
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
                    Some(TimeseriesValue::Int(100)),
                    Some(TimeseriesValue::Int(200)),
                    Some(TimeseriesValue::Int(300)),
                ],
            )],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::HeartRate);
        assert!(values.is_none());
    }

    #[test]
    fn test_metric_values_with_none_values() {
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new(vec![0, 1, 2, 3, 4]),
            TimeseriesActiveTime::new(vec![
                ActiveTime::Running(0),
                ActiveTime::Running(1),
                ActiveTime::Running(2),
                ActiveTime::Running(3),
                ActiveTime::Running(4),
            ]),
            vec![],
            vec![Timeseries::new(
                TimeseriesMetric::HeartRate,
                vec![
                    Some(TimeseriesValue::Int(120)),
                    None,
                    Some(TimeseriesValue::Int(140)),
                    None,
                    Some(TimeseriesValue::Int(150)),
                ],
            )],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::HeartRate);
        assert!(values.is_some());
        assert_eq!(values.unwrap(), vec![120.0, 140.0, 150.0]);
    }

    #[test]
    fn test_metric_values_mixed_int_and_float() {
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new(vec![0, 1, 2, 3]),
            TimeseriesActiveTime::new(vec![
                ActiveTime::Running(0),
                ActiveTime::Running(1),
                ActiveTime::Running(2),
                ActiveTime::Running(3),
            ]),
            vec![],
            vec![Timeseries::new(
                TimeseriesMetric::Speed,
                vec![
                    Some(TimeseriesValue::Float(5.5)),
                    Some(TimeseriesValue::Int(6)),
                    Some(TimeseriesValue::Float(6.5)),
                    Some(TimeseriesValue::Int(7)),
                ],
            )],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::Speed);
        assert!(values.is_some());
        assert_eq!(values.unwrap(), vec![5.5, 6.0, 6.5, 7.0]);
    }

    #[test]
    fn test_metric_values_empty_timeseries() {
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new(vec![]),
            TimeseriesActiveTime::new(vec![]),
            vec![],
            vec![Timeseries::new(TimeseriesMetric::Power, vec![])],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::Power);
        assert!(values.is_some());
        assert_eq!(values.unwrap(), Vec::<f64>::new());
    }

    #[test]
    fn test_metric_values_all_none_values() {
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new(vec![0, 1, 2]),
            TimeseriesActiveTime::new(vec![
                ActiveTime::Running(0),
                ActiveTime::Running(1),
                ActiveTime::Running(2),
            ]),
            vec![],
            vec![Timeseries::new(
                TimeseriesMetric::Cadence,
                vec![None, None, None],
            )],
        )
        .unwrap();

        let values = timeseries.metric_values(&TimeseriesMetric::Cadence);
        assert!(values.is_some());
        assert_eq!(values.unwrap(), Vec::<f64>::new());
    }

    #[test]
    fn test_metric_values_multiple_metrics() {
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new(vec![0, 1, 2]),
            TimeseriesActiveTime::new(vec![
                ActiveTime::Running(0),
                ActiveTime::Running(1),
                ActiveTime::Running(2),
            ]),
            vec![],
            vec![
                Timeseries::new(
                    TimeseriesMetric::Power,
                    vec![
                        Some(TimeseriesValue::Int(100)),
                        Some(TimeseriesValue::Int(200)),
                        Some(TimeseriesValue::Int(300)),
                    ],
                ),
                Timeseries::new(
                    TimeseriesMetric::HeartRate,
                    vec![
                        Some(TimeseriesValue::Int(120)),
                        Some(TimeseriesValue::Int(130)),
                        Some(TimeseriesValue::Int(140)),
                    ],
                ),
                Timeseries::new(
                    TimeseriesMetric::Cadence,
                    vec![
                        Some(TimeseriesValue::Int(80)),
                        Some(TimeseriesValue::Int(85)),
                        Some(TimeseriesValue::Int(90)),
                    ],
                ),
            ],
        )
        .unwrap();

        let power_values = timeseries.metric_values(&TimeseriesMetric::Power);
        assert_eq!(power_values.unwrap(), vec![100.0, 200.0, 300.0]);

        let hr_values = timeseries.metric_values(&TimeseriesMetric::HeartRate);
        assert_eq!(hr_values.unwrap(), vec![120.0, 130.0, 140.0]);

        let cadence_values = timeseries.metric_values(&TimeseriesMetric::Cadence);
        assert_eq!(cadence_values.unwrap(), vec![80.0, 85.0, 90.0]);
    }

    #[test]
    fn test_aggregate_average_pace_computed_from_statistics() {
        // Average pace should be computed from distance and duration statistics
        // not from averaging pace timeseries values
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 1800, 3600]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Running(0),
                    ActiveTime::Running(1800),
                    ActiveTime::Running(3600),
                ]),
                vec![],
                vec![Timeseries::new(
                    TimeseriesMetric::Pace,
                    vec![
                        Some(TimeseriesValue::Float(0.3)), // Different pace values
                        Some(TimeseriesValue::Float(0.4)),
                        Some(TimeseriesValue::Float(0.5)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::new(HashMap::from([
                (ActivityStatistic::Distance, 10000.0), // 10 km in meters
                (ActivityStatistic::Duration, 3600.0),  // 1 hour in seconds
            ])),
            ActivityDurationCurves::default(),
        );

        let result =
            TimeseriesAggregate::Average.value_from_timeseries(&TimeseriesMetric::Pace, &activity);

        assert!(result.is_some());
        // Should be duration / distance = 3600 / 10000 = 0.36 s:m
        assert_eq!(result.unwrap(), 0.36);
    }

    #[test]
    fn test_aggregate_average_pace_missing_distance() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 1800, 3600]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Running(0),
                    ActiveTime::Running(1800),
                    ActiveTime::Running(3600),
                ]),
                vec![],
                vec![Timeseries::new(
                    TimeseriesMetric::Pace,
                    vec![
                        Some(TimeseriesValue::Float(0.3)),
                        Some(TimeseriesValue::Float(0.4)),
                        Some(TimeseriesValue::Float(0.5)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::new(HashMap::from([(ActivityStatistic::Duration, 3600.0)])),
            ActivityDurationCurves::default(),
        );

        let result =
            TimeseriesAggregate::Average.value_from_timeseries(&TimeseriesMetric::Pace, &activity);

        assert!(result.is_none());
    }

    #[test]
    fn test_aggregate_average_pace_no_active_time_and_duration_is_zero() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::from(0.0),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 1800, 3600]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Paused,
                    ActiveTime::Paused,
                    ActiveTime::Paused,
                ]),
                vec![],
                vec![Timeseries::new(
                    TimeseriesMetric::Pace,
                    vec![
                        Some(TimeseriesValue::Float(0.3)),
                        Some(TimeseriesValue::Float(0.4)),
                        Some(TimeseriesValue::Float(0.5)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::new(HashMap::from([(ActivityStatistic::Distance, 10000.0)])),
            ActivityDurationCurves::default(),
        );

        let result =
            TimeseriesAggregate::Average.value_from_timeseries(&TimeseriesMetric::Pace, &activity);

        assert!(result.is_none());
    }

    #[test]
    fn test_aggregate_average_pace_missing_both_statistics() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 1800, 3600]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Running(0),
                    ActiveTime::Running(1800),
                    ActiveTime::Running(3600),
                ]),
                vec![],
                vec![Timeseries::new(
                    TimeseriesMetric::Pace,
                    vec![
                        Some(TimeseriesValue::Float(0.3)),
                        Some(TimeseriesValue::Float(0.4)),
                        Some(TimeseriesValue::Float(0.5)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        let result =
            TimeseriesAggregate::Average.value_from_timeseries(&TimeseriesMetric::Pace, &activity);

        assert!(result.is_none());
    }

    #[test]
    fn test_aggregate_min_max_pace_use_timeseries() {
        // Min and Max pace should use timeseries values, not statistics
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::default(),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 1800, 3600]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Running(0),
                    ActiveTime::Running(1800),
                    ActiveTime::Running(3600),
                ]),
                vec![],
                vec![Timeseries::new(
                    TimeseriesMetric::Pace,
                    vec![
                        Some(TimeseriesValue::Float(0.3)),
                        Some(TimeseriesValue::Float(0.4)),
                        Some(TimeseriesValue::Float(0.5)),
                    ],
                )],
            )
            .unwrap(),
            ActivityStatistics::new(HashMap::from([
                (ActivityStatistic::Distance, 10000.0),
                (ActivityStatistic::Duration, 3600.0),
            ])),
            ActivityDurationCurves::default(),
        );

        let min_result =
            TimeseriesAggregate::Min.value_from_timeseries(&TimeseriesMetric::Pace, &activity);
        assert_eq!(min_result.unwrap(), 0.3);

        let max_result =
            TimeseriesAggregate::Max.value_from_timeseries(&TimeseriesMetric::Pace, &activity);
        assert_eq!(max_result.unwrap(), 0.5);
    }

    #[test]
    fn test_active_time_duration_all_running() {
        let active_time = TimeseriesActiveTime::new(vec![
            ActiveTime::Running(0),
            ActiveTime::Running(100),
            ActiveTime::Running(250),
            ActiveTime::Running(500),
        ]);

        assert_eq!(active_time.duration(), Some(500));
    }

    #[test]
    fn test_active_time_duration_with_pauses_at_end() {
        let active_time = TimeseriesActiveTime::new(vec![
            ActiveTime::Running(0),
            ActiveTime::Running(100),
            ActiveTime::Running(250),
            ActiveTime::Paused,
            ActiveTime::Paused,
        ]);

        // Should skip the paused values and return the last running value
        assert_eq!(active_time.duration(), Some(250));
    }

    #[test]
    fn test_active_time_duration_with_mixed_pauses() {
        let active_time = TimeseriesActiveTime::new(vec![
            ActiveTime::Running(0),
            ActiveTime::Paused,
            ActiveTime::Running(50),
            ActiveTime::Running(100),
            ActiveTime::Paused,
            ActiveTime::Running(150),
        ]);

        // Should return the last running value
        assert_eq!(active_time.duration(), Some(150));
    }

    #[test]
    fn test_active_time_duration_only_paused() {
        let active_time = TimeseriesActiveTime::new(vec![ActiveTime::Paused, ActiveTime::Paused]);

        assert_eq!(active_time.duration(), None);
    }

    #[test]
    fn test_active_time_duration_empty() {
        let active_time = TimeseriesActiveTime::new(vec![]);

        assert_eq!(active_time.duration(), None);
    }

    #[test]
    fn test_active_time_duration_single_running() {
        let active_time = TimeseriesActiveTime::new(vec![ActiveTime::Running(42)]);

        assert_eq!(active_time.duration(), Some(42));
    }

    #[test]
    fn test_active_duration_from_timeseries() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::from(9999.0),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 100, 250, 500]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Running(0),
                    ActiveTime::Running(100),
                    ActiveTime::Running(250),
                    ActiveTime::Running(500),
                ]),
                vec![],
                vec![],
            )
            .unwrap(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        // Should return timeseries duration (500), not activity's duration (9999)
        assert_eq!(activity.active_duration(), ActivityDuration::from(500.0));
    }

    #[test]
    fn test_active_duration_fallback_to_activity_duration() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::from(3600.0),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![0, 100, 250]),
                TimeseriesActiveTime::new(vec![
                    ActiveTime::Paused,
                    ActiveTime::Paused,
                    ActiveTime::Paused,
                ]),
                vec![],
                vec![],
            )
            .unwrap(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        // Timeseries has no running values, should fall back to activity's duration
        assert_eq!(activity.active_duration(), ActivityDuration::from(3600.0));
    }

    #[test]
    fn test_active_duration_empty_timeseries_fallback_to_activity_duration() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::from(1800.0),
                Sport::Running,
            ),
            ActivityTimeseries::new(
                TimeseriesTime::new(vec![]),
                TimeseriesActiveTime::new(vec![]),
                vec![],
                vec![],
            )
            .unwrap(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        // Empty timeseries, should use statistics
        assert_eq!(activity.active_duration(), ActivityDuration::from(1800.0));
    }

    #[test]
    fn test_active_duration_metric_empty_timeseries_falls_back_to_activity_duration() {
        let activity = ActivityWithParsedData::new(
            Activity::new_empty(
                ActivityId::default(),
                UserId::test_default(),
                ActivityStartTime::new(
                    "2025-09-03T00:00:00Z"
                        .parse::<DateTime<FixedOffset>>()
                        .unwrap(),
                ),
                ActivityDuration::from(3600.0),
                Sport::Running,
            ),
            ActivityTimeseries::empty(),
            ActivityStatistics::default(),
            ActivityDurationCurves::default(),
        );

        let result = ActivityMetric::ActiveDuration.compute_value(&activity);

        assert_eq!(result, Some(3600.0));
    }
}

#[cfg(test)]
mod test_search_document {

    use super::*;

    fn now() -> chrono::DateTime<chrono::Utc> {
        "2025-09-03T00:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
    }

    /// Nutrition with a `None` bonk status and the given optional free-form details.
    fn nutrition(details: Option<&str>) -> Option<ActivityNutrition> {
        Some(ActivityNutrition::new(
            BonkStatus::None,
            details.map(|details| details.to_string()),
        ))
    }

    fn activity(
        id: ActivityId,
        name: Option<ActivityName>,
        feedback: Option<ActivityFeedback>,
        nutrition: Option<ActivityNutrition>,
    ) -> Activity {
        Activity::new(
            id,
            UserId::test_default(),
            name,
            ActivityStartTime::new(
                "2025-09-03T00:00:00Z"
                    .parse::<DateTime<FixedOffset>>()
                    .unwrap(),
            ),
            ActivityDuration::default(),
            Sport::Cycling,
            ActivityRpe::empty(),
            WorkoutType::empty(),
            nutrition,
            feedback,
        )
    }

    #[test]
    fn test_search_document_is_for_activity() {
        let id = ActivityId::from("activity-1");
        let doc = activity(id, None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.document_type(), &SearchDocumentType::Activity);
    }

    #[test]
    fn test_search_document_uses_activity_id() {
        let id = ActivityId::from("activity-42");
        let doc = activity(id, None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.document_id(), "activity-42");
    }

    #[test]
    fn test_search_document_preserves_event() {
        let doc_updated = activity(ActivityId::new(), None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Updated, now());
        let doc_deleted = activity(ActivityId::new(), None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Deleted, now());

        assert!(matches!(doc_updated.event(), SearchDocumentEvent::Updated));
        assert!(matches!(doc_deleted.event(), SearchDocumentEvent::Deleted));
    }

    #[test]
    fn test_search_document_preserves_occurred_at() {
        let now = now();
        let doc = activity(ActivityId::new(), None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Updated, now);

        assert_eq!(doc.occurred_at(), &now);
    }

    #[test]
    fn test_search_document_content_contains_name_feedback_and_nutrition_details() {
        let doc = activity(
            ActivityId::new(),
            Some("Morning Ride".into()),
            Some("Felt strong".into()),
            nutrition(Some("drank one bottle and ate two gels")),
        )
        .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(
            doc.content(),
            "Morning Ride Felt strong drank one bottle and ate two gels"
        );
    }

    #[test]
    fn test_search_document_content_with_only_name() {
        let doc = activity(
            ActivityId::new(),
            Some("Morning Ride".into()),
            None,
            ActivityNutrition::empty(),
        )
        .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.content(), "Morning Ride");
    }

    #[test]
    fn test_search_document_content_with_only_feedback() {
        let doc = activity(
            ActivityId::new(),
            None,
            Some("Felt strong".into()),
            ActivityNutrition::empty(),
        )
        .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.content(), "Felt strong");
    }

    #[test]
    fn test_search_document_content_with_only_nutrition_details() {
        let doc = activity(
            ActivityId::new(),
            None,
            None,
            nutrition(Some("one gel and two electrolyte tablets")),
        )
        .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.content(), "one gel and two electrolyte tablets");
    }

    #[test]
    fn test_search_document_content_with_nutrition_but_no_details() {
        // Only the free-form nutrition details end up in the search content, the
        // bonk status does not, so an activity with nutrition but no details
        // contributes nothing.
        let doc = activity(ActivityId::new(), None, None, nutrition(None))
            .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.content(), "");
    }

    #[test]
    fn test_search_document_content_empty_without_name_feedback_or_nutrition_details() {
        let doc = activity(ActivityId::new(), None, None, ActivityNutrition::empty())
            .to_search_document(SearchDocumentEvent::Updated, now());

        assert_eq!(doc.content(), "");
    }
}

#[cfg(test)]
mod test_duration_curve {

    use super::*;

    /// Threshold of the 30-minute duration bucket, used as a representative fixed threshold for
    /// the splitting tests.
    const THRESHOLD: usize = consecutive_none_threshold(30 * 60);

    fn values<const N: usize>(values: [Option<f64>; N]) -> Vec<Option<TimeseriesValue>> {
        values
            .iter()
            .map(|value| value.map(TimeseriesValue::Float))
            .collect()
    }

    fn expected_segments(segments: &[&[f64]]) -> Vec<Vec<TimeseriesValue>> {
        segments
            .iter()
            .map(|segment| {
                segment
                    .iter()
                    .map(|value| TimeseriesValue::Float(*value))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn test_split_no_none() {
        let metric = values([Some(1.), Some(2.), Some(3.), Some(4.)]);

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2., 3., 4.]]));
    }

    #[test]
    fn test_split_empty() {
        let metric: Vec<Option<TimeseriesValue>> = vec![];

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert!(segments.is_empty());
    }

    #[test]
    fn test_split_only_none() {
        let metric = values([None, None, None]);

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert!(segments.is_empty());
    }

    #[test]
    fn test_split_gap_below_threshold() {
        let metric = values([Some(1.), Some(2.), None, None, Some(3.), Some(4.)]);

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2., 3., 4.]]));
    }

    #[test]
    fn test_split_gap_equal_threshold() {
        let mut metric = values([Some(1.), Some(2.)]);
        metric.extend(vec![None; THRESHOLD]);
        metric.extend(values([Some(3.), Some(4.)]));

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2., 3., 4.]]));
    }

    #[test]
    fn test_split_gap_above_threshold() {
        let mut metric = values([Some(1.), Some(2.)]);
        metric.extend(vec![None; THRESHOLD + 1]);
        metric.extend(values([Some(3.), Some(4.)]));

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2.], &[3., 4.]]));
    }

    #[test]
    fn test_split_multiple_gaps() {
        let mut metric = values([Some(1.)]);
        metric.extend(vec![None; THRESHOLD + 1]);
        metric.extend(values([Some(2.), Some(3.)]));
        metric.extend(vec![None; THRESHOLD + 5]);
        metric.extend(values([Some(4.)]));

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1.], &[2., 3.], &[4.]]));
    }

    #[test]
    fn test_split_leading_and_trailing_none() {
        let mut metric = vec![None; THRESHOLD + 1];
        metric.extend(values([Some(1.), Some(2.)]));
        metric.extend(vec![None; THRESHOLD + 1]);

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2.]]));
    }

    #[test]
    fn test_split_mixed_none_and_values() {
        let metric = values([
            Some(1.),
            None,
            Some(2.),
            None,
            None,
            Some(3.),
            None,
            Some(4.),
        ]);

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(segments, expected_segments(&[&[1., 2., 3., 4.]]));
    }

    #[test]
    fn test_split_int_values() {
        let metric = vec![
            Some(TimeseriesValue::Int(1)),
            None,
            Some(TimeseriesValue::Int(2)),
        ];

        let segments = split_values_into_pseudo_continuous_segments(&metric, THRESHOLD);

        assert_eq!(
            segments,
            vec![vec![TimeseriesValue::Int(1), TimeseriesValue::Int(2)]]
        );
    }

    #[test]
    fn test_consecutive_none_threshold_buckets() {
        // Bucket lower bounds.
        assert_eq!(consecutive_none_threshold(0), 1);
        assert_eq!(consecutive_none_threshold(10), 1);
        assert_eq!(consecutive_none_threshold(11), 3);
        assert_eq!(consecutive_none_threshold(30), 3);
        assert_eq!(consecutive_none_threshold(31), 15);
        assert_eq!(consecutive_none_threshold(5 * 60), 15);
        assert_eq!(consecutive_none_threshold(5 * 60 + 1), 30);
        assert_eq!(consecutive_none_threshold(30 * 60), 30);
        assert_eq!(consecutive_none_threshold(30 * 60 + 1), 60);
        assert_eq!(consecutive_none_threshold(60 * 60), 60);
        assert_eq!(consecutive_none_threshold(60 * 60 + 1), 5 * 60);
        assert_eq!(consecutive_none_threshold(u64::MAX as usize), 5 * 60);
    }

    #[test]
    fn test_split_small_threshold() {
        // With the 5s bucket, the threshold is 1: a single None keeps the segment together
        // (splitting is strictly above the threshold) while two Nones split it.
        let threshold = consecutive_none_threshold(5);

        let segments = split_values_into_pseudo_continuous_segments(
            &values([Some(1.), None, Some(2.), None, None, Some(3.)]),
            threshold,
        );

        assert_eq!(segments, expected_segments(&[&[1., 2.], &[3.]]));
    }

    fn activity_timeseries(
        metric: TimeseriesMetric,
        values: Vec<Option<TimeseriesValue>>,
    ) -> ActivityTimeseries {
        let len = values.len();
        ActivityTimeseries::new(
            TimeseriesTime::new((0..len).collect()),
            TimeseriesActiveTime::new(vec![ActiveTime::Running(1); len]),
            vec![],
            vec![Timeseries::new(metric, values)],
        )
        .unwrap()
    }

    #[test]
    fn test_duration_curve_no_metric() {
        let timeseries = activity_timeseries(
            TimeseriesMetric::HeartRate,
            values([Some(150.), Some(160.)]),
        );

        assert!(ActivityDurationCurve::from(&timeseries, DurationCurveType::Power).is_none());
        assert!(ActivityDurationCurve::from(&timeseries, DurationCurveType::Pace).is_none());
    }

    #[test]
    fn test_duration_curve_constant_values() {
        // All values equal 10.0: the rolling average over any fitting window is 10.0.
        let timeseries = activity_timeseries(TimeseriesMetric::Power, values([Some(10.); 10]));

        let curve = ActivityDurationCurve::from(&timeseries, DurationCurveType::Power).unwrap();

        // Durations longer than the timeseries length have no window to average over.
        let expected: [Option<f32>; 12] = DURATION_CURVE_DURATIONS_SECOND
            .iter()
            .map(|duration| if *duration <= 10 { Some(10.) } else { None })
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();

        assert_eq!(curve.curve_type(), DurationCurveType::Power);
        assert_eq!(curve.unit(), Unit::Watt);
        assert_eq!(curve.values(), &expected);
    }

    #[test]
    fn test_duration_curve_rolling_average() {
        // A ramp from 1.0 to 20.0: the best 5-sample window is the last one (16..=20),
        // averaging 18.0; the best 10-sample window is (11..=20), averaging 15.5;
        // durations longer than the timeseries have no window and yield None.
        let timeseries = activity_timeseries(
            TimeseriesMetric::Power,
            (1..=20)
                .map(|value| Some(TimeseriesValue::Float(value as f64)))
                .collect(),
        );

        let curve = ActivityDurationCurve::from(&timeseries, DurationCurveType::Power).unwrap();

        let values = curve.values();
        assert_eq!(values[0], Some(18.)); // 5s
        assert_eq!(values[1], Some(15.5)); // 10s
        assert_eq!(values[2], None); // 30s
        assert_eq!(values[11], None); // 5h
    }

    #[test]
    fn test_duration_curve_pace_ignores_speed() {
        // The pace curve is derived from the distance metric, not from speed.
        let timeseries = activity_timeseries(TimeseriesMetric::Speed, values([Some(5.); 10]));

        assert!(ActivityDurationCurve::from(&timeseries, DurationCurveType::Pace).is_none());
    }

    #[test]
    fn test_duration_curve_pace_uses_distance() {
        // Distance increases by 5 m per second: a 5s window spans 6 samples, i.e. 25 m
        // traveled, giving an average speed of 25 / 5 = 5 m/s; the 10s window spans 11
        // samples, i.e. 50 m, giving 5 m/s too; durations longer than the timeseries have
        // no window and yield None.
        let timeseries = activity_timeseries(
            TimeseriesMetric::Distance,
            values([0., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50.].map(Some)),
        );

        let curve = ActivityDurationCurve::from(&timeseries, DurationCurveType::Pace).unwrap();

        assert_eq!(curve.curve_type(), DurationCurveType::Pace);
        assert_eq!(curve.unit(), Unit::MeterPerSecond);
        assert_eq!(curve.values()[0], Some(5.)); // 5s
        assert_eq!(curve.values()[1], Some(5.)); // 10s
        assert_eq!(curve.values()[2], None); // 30s
    }

    #[test]
    fn test_duration_curve_pace_best_window() {
        // 5 m/s for the first 5 seconds (25 m), then a slowdown to 1 m/s: the fastest 5s
        // window is the first one, at an average speed of 25 / 5 = 5 m/s; slower windows
        // yield lower speeds and the maximum wins.
        let timeseries = activity_timeseries(
            TimeseriesMetric::Distance,
            values([0., 5., 10., 15., 20., 25., 26., 27., 28., 29., 30.].map(Some)),
        );

        let curve = ActivityDurationCurve::from(&timeseries, DurationCurveType::Pace).unwrap();

        assert_eq!(curve.values()[0], Some(5.)); // 5s
    }

    #[test]
    fn test_duration_curve_pace_stationary() {
        // No distance traveled: windows cover 0 m, so no pace can be computed.
        let timeseries = activity_timeseries(TimeseriesMetric::Distance, values([Some(100.); 11]));

        let curve = ActivityDurationCurve::from(&timeseries, DurationCurveType::Pace).unwrap();

        assert!(curve.values().iter().all(|value| value.is_none()));
    }

    fn activity_with_sport(sport: Sport) -> Activity {
        Activity::new_empty(
            ActivityId::new(),
            UserId::test_default(),
            ActivityStartTime::from_timestamp(1000).unwrap(),
            ActivityDuration::default(),
            sport,
        )
    }

    #[test]
    fn test_duration_curves_from_running_uses_pace() {
        let activity = activity_with_sport(Sport::Running);
        let timeseries = activity_timeseries(
            TimeseriesMetric::Distance,
            values([0., 5., 10., 15., 20., 25., 30., 35., 40., 45., 50.].map(Some)),
        );

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert_eq!(curves.iter().count(), 1);
        let curve = curves.iter().next().unwrap();
        assert_eq!(curve.curve_type(), DurationCurveType::Pace);
        assert_eq!(curve.values()[0], Some(5.)); // 5s
    }

    #[test]
    fn test_duration_curves_from_cycling_uses_power() {
        let activity = activity_with_sport(Sport::Cycling);
        let timeseries = activity_timeseries(TimeseriesMetric::Power, values([Some(10.); 10]));

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert_eq!(curves.iter().count(), 1);
        let curve = curves.iter().next().unwrap();
        assert_eq!(curve.curve_type(), DurationCurveType::Power);
        assert_eq!(curve.values()[0], Some(10.)); // 5s
    }

    #[test]
    fn test_duration_curves_from_running_without_distance() {
        // Running activities need distance to compute a pace curve; power values alone
        // yield no curve.
        let activity = activity_with_sport(Sport::Running);
        let timeseries = activity_timeseries(TimeseriesMetric::Power, values([Some(10.); 10]));

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert!(curves.is_empty());
    }

    #[test]
    fn test_duration_curves_from_cycling_without_power() {
        // Cycling activities need power to compute a power curve; distance values alone
        // yield no curve.
        let activity = activity_with_sport(Sport::Cycling);
        let timeseries = activity_timeseries(TimeseriesMetric::Distance, values([Some(10.); 10]));

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert!(curves.is_empty());
    }

    #[test]
    fn test_duration_curves_from_unrelated_sport() {
        // Only running and cycling activities get a duration curve.
        let activity = activity_with_sport(Sport::Rowing);
        let timeseries = activity_timeseries(TimeseriesMetric::Power, values([Some(10.); 10]));

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert!(curves.is_empty());
    }

    #[test]
    fn test_duration_curves_from_running_with_both_metrics() {
        // Even when power values are also available, a running activity only gets a pace
        // curve.
        let activity = activity_with_sport(Sport::Running);
        let timeseries = ActivityTimeseries::new(
            TimeseriesTime::new((0..11).collect()),
            TimeseriesActiveTime::new(vec![ActiveTime::Running(1); 11]),
            vec![],
            vec![
                Timeseries::new(
                    TimeseriesMetric::Power,
                    vec![Some(TimeseriesValue::Float(10.)); 11],
                ),
                Timeseries::new(
                    TimeseriesMetric::Distance,
                    (0..=10)
                        .map(|value| Some(TimeseriesValue::Float(value as f64 * 5.)))
                        .collect(),
                ),
            ],
        )
        .unwrap();

        let curves = ActivityDurationCurves::from(&activity, &timeseries);

        assert_eq!(curves.iter().count(), 1);
        let curve = curves.iter().next().unwrap();
        assert_eq!(curve.curve_type(), DurationCurveType::Pace);
        assert_eq!(curve.values()[0], Some(5.)); // 5s
    }
}
