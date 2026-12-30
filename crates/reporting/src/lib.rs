//! Static reports and deterministic comparison statistics for recorded runs.
mod html;
mod statistics;

pub use html::write_html;
pub use statistics::{Bootstrap, Distribution, Estimate, Verdict};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    ProcessCold,
    ModelCold,
    Warm,
    Cold,
    PerInvocation,
    UnverifiedWarm,
    PracticalGeneration,
    PracticalModelCold,
    PracticalBlock,
    FirstJob,
    FollowUpJob,
}

impl Phase {
    pub fn reads_weights_per_job(self) -> bool {
        matches!(self, Self::FirstJob | Self::FollowUpJob)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    WallTime,
    CliRss,
    CliPhysicalFootprint,
    DaemonRss,
    DaemonPhysicalFootprint,
    ProcessRss,
    ProcessPhysicalFootprint,
    PeakPhysicalFootprint,
    MlxPeakBytes,
    MlxModelLoadPeakBytes,
    MlxActiveBytes,
    MlxCachedBytes,
    EstimatedPeakBytes,
    TextEncoding,
    FirstDenoisingStep,
    LaterDenoisingStepMean,
    Decoding,
    EngineRunTime,
}

pub type Budgets = BTreeMap<Phase, BTreeMap<Metric, f64>>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Case {
    pub prompt: Option<String>,
    pub seed: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub report_revision: u8,
    pub p95_min_samples: usize,
    pub threshold_commitment: Value,
    pub comparability: Vec<String>,
    pub workload: Value,
    pub identities: Vec<Identity>,
    pub counts: BTreeMap<&'static str, usize>,
    pub summaries: Vec<Summary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_cpu: Option<Vec<OtherCpuSummary>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub g2_comparison: Vec<G2Comparison>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub g2_comparison_context: Option<&'static str>,
    pub cases: Vec<CaseReport>,
    pub run: Value,
}

#[derive(Debug, Serialize)]
pub struct OtherCpuSummary {
    pub instance_id: String,
    pub phase: Phase,
    pub above_limit: usize,
    pub unavailable: usize,
    pub highest_measured_percent: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct G2Comparison {
    pub instance_id: String,
    pub metric: Metric,
    pub unit: &'static str,
    pub g2: Range,
    pub measured_samples: usize,
    pub observed: Option<Range>,
    pub median_delta_percent: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Range {
    pub median: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Serialize)]
pub struct Identity {
    pub instance_id: String,
    pub labels: Vec<&'static str>,
    pub recorded: Value,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub case: Case,
    pub instance_id: String,
    pub phase: Phase,
    pub metric: Metric,
    pub measurement: Option<Value>,
    pub eligible: usize,
    pub excluded: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_cpu_excluded: Option<usize>,
    pub missing: BTreeMap<String, usize>,
    pub distribution: Distribution,
}

#[derive(Debug, Serialize)]
pub struct CaseReport {
    pub case: Case,
    pub instances: BTreeMap<String, Vec<Trial>>,
}

#[derive(Debug, Serialize)]
pub struct Trial {
    pub trial_id: u32,
    pub phase: Phase,
    pub status: Value,
    pub exclusions: Vec<&'static str>,
    pub settings_missing_reason: Option<&'static str>,
    pub effective_settings: Value,
    pub image: Option<Image>,
    pub image_missing_reason: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Image {
    pub sha256: String,
    pub bytes: u64,
}
