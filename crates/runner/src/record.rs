use crate::{
    host::{HostCheck, HostSnapshot},
    measurement::{ProcessMemory, TrialMetrics},
    suite::{AdapterKind, Block, Category, HostPolicy, RecoveryFailure, TrialKind},
};

pub(crate) const RUN_REVISION: u32 = 7;
pub(crate) const OTHER_CPU_RUN_REVISION: u32 = 7;
use resut_bench_adapters::{
    DaemonIdentification, EngineModelSource, MeasurementLease, Mode, Phase, Status,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) sha256: String,
    pub(crate) bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub(crate) architecture: String,
    pub(crate) os: String,
    pub(crate) os_build: String,
    pub(crate) hardware_model: String,
    pub(crate) cpu: String,
    pub(crate) memory_bytes: u64,
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) machine_sha256: String,
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) runner_sha256: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderIdentity {
    pub(crate) instance_id: String,
    pub(crate) adapter: AdapterKind,
    pub(crate) build_id: String,
    pub(crate) mode: Mode,
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) executable_sha256: String,
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) scenario_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) engine_build: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) engine_model_source: Option<EngineModelSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) z_image_scheduler: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) klein_pins: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) daemon_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) admission_failure: Option<TrialFailure>,
}

impl ProviderIdentity {
    // Keep the resource pin in the existing build ID so older run records remain readable.
    pub(crate) fn engine_resources(&self) -> Option<&str> {
        self.engine_build.as_ref()?;
        self.build_id
            .rsplit_once(" resources=")
            .map(|(_, digest)| digest)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunStatus {
    InProgress,
    Complete,
    Failed,
    Invalidated,
    HostRefused,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    #[schemars(range(min = 7, max = 7))]
    pub(crate) run_revision: u32,
    #[schemars(regex(pattern = "^[a-f0-9]{32}$"))]
    pub(crate) run_id: String,
    pub(crate) created_at_unix_ms: u64,
    pub(crate) status: RunStatus,
    pub(crate) failure: Option<TrialFailure>,
    pub(crate) suite: Artifact,
    #[schemars(regex(pattern = "^/"))]
    pub(crate) suite_source: PathBuf,
    pub(crate) comparison_category: Category,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) study_label: Option<String>,
    pub(crate) host_policy: HostPolicy,
    pub(crate) host_baseline: HostSnapshot,
    pub(crate) environment: Environment,
    pub(crate) providers: Vec<ProviderIdentity>,
    pub(crate) schedule: Vec<Block>,
    pub(crate) finished_blocks: usize,
    pub(crate) block_results: Vec<BlockResult>,
    pub(crate) trials: Vec<TrialRecord>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrialRecord {
    pub(crate) trial_id: u32,
    pub(crate) instance_id: String,
    pub(crate) provider_build_id: String,
    pub(crate) provider_job_id: Option<String>,
    pub(crate) round: u32,
    pub(crate) position: u32,
    pub(crate) block_attempt: u32,
    pub(crate) block_trial_index: usize,
    pub(crate) kind: TrialKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) engine_phase: Option<EnginePhase>,
    pub(crate) warmup_excluded: bool,
    pub(crate) started_at_unix_ms: u64,
    pub(crate) metrics: TrialMetrics,
    pub(crate) host_compromised: bool,
    pub(crate) finished_at_unix_ms: u64,
    pub(crate) status: Status,
    pub(crate) failure: Option<TrialFailure>,
    pub(crate) requested_settings: BTreeMap<String, Value>,
    pub(crate) effective_settings: Option<BTreeMap<String, Value>>,
    pub(crate) setting_mismatches: Vec<SettingMismatch>,
    pub(crate) output: Option<Artifact>,
    pub(crate) stderr: Option<Artifact>,
    pub(crate) provenance: TrialProvenance,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrialFailure {
    pub(crate) phase: Option<Phase>,
    pub(crate) status: Status,
    pub(crate) detail: String,
}

#[derive(Clone, Copy)]
pub(crate) enum OtherCpuExclusion {
    AboveLimit,
    Unavailable,
}

impl OtherCpuExclusion {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::AboveLimit => "other CPU load exceeded the trial limit",
            Self::Unavailable => "other CPU load measurement unavailable",
        }
    }
}

impl TrialRecord {
    pub(crate) fn refused_teardown(&self, run: &RunRecord) -> bool {
        self.host_compromised && run.host_policy.on_recovery_failure == RecoveryFailure::Refuse
    }

    pub(crate) fn measured_other_cpu(&self) -> Option<f64> {
        match self.metrics.other_cpu_percent.as_ref()?.observation {
            crate::measurement::Observation::Measured { value } if value.is_finite() => Some(value),
            _ => None,
        }
    }

    pub(crate) fn other_cpu_exclusion(&self, run: &RunRecord) -> Option<OtherCpuExclusion> {
        if run.run_revision < OTHER_CPU_RUN_REVISION || run.host_policy.study() {
            return None;
        }
        let limit = run.host_policy.maximum_other_cpu_percent?;
        match self.measured_other_cpu() {
            Some(percent) if percent > limit => Some(OtherCpuExclusion::AboveLimit),
            Some(_) => None,
            None => Some(OtherCpuExclusion::Unavailable),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingMismatch {
    pub(crate) key: String,
    pub(crate) requested: Option<Value>,
    pub(crate) effective: Option<Value>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrialProvenance {
    #[schemars(regex(pattern = "^[a-f0-9]{64}$"))]
    pub(crate) suite_sha256: String,
    pub(crate) provider: ProviderIdentity,
    pub(crate) output_source: Option<OutputSource>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OutputSource {
    MockVerifiedGeneratedFile,
    EngineVerifiedArtifact,
    KleinDecodedPng,
    ZImageDecodedPng,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EnginePhase {
    ProcessCold,
    ModelCold,
    ModelReload,
    Warm,
    FirstJob,
    FollowUpJob,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BlockStatus {
    InProgress,
    Interrupted,
    Complete,
    Failed,
    Invalidated,
    Compromised,
    HostRefused,
    Unsupported,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlockResult {
    pub(crate) block_index: usize,
    pub(crate) attempt: u32,
    pub(crate) status: BlockStatus,
    pub(crate) excluded_from_statistics: bool,
    pub(crate) first_trial_id: u32,
    pub(crate) trial_count: usize,
    pub(crate) started_trials: usize,
    pub(crate) host_before: Vec<HostCheck>,
    pub(crate) host_after: Vec<HostCheck>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) host_samples: Vec<crate::host::MemorySample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) recovery: Option<crate::host::Recovery>,
    pub(crate) lifetime_memory: Option<ProcessMemory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) daemon_identification: Option<DaemonIdentification>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) measurement_lease: Option<MeasurementLease>,
    pub(crate) failure: Option<TrialFailure>,
    pub(crate) stderr: Option<Artifact>,
}

impl BlockResult {
    pub(crate) fn host_compromised(&self, policy: &HostPolicy) -> bool {
        let unresolved = |check: &HostCheck| !check.violations.is_empty();
        match policy.on_recovery_failure {
            // Refusal affects eligibility only after the block has finished.
            RecoveryFailure::Refuse => {
                self.status == BlockStatus::Complete && self.host_after.iter().any(unresolved)
            }
            RecoveryFailure::Compromised => self
                .host_before
                .iter()
                .chain(&self.host_after)
                .any(unresolved),
            RecoveryFailure::Record => false,
        }
    }

    pub(crate) fn set_status(&mut self, status: BlockStatus) {
        self.status = status;
        self.excluded_from_statistics = status != BlockStatus::Complete;
    }
}
