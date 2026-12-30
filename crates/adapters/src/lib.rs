mod cpu;
pub use cpu::track_runner_supervisor;
mod engine;
pub use engine::parse_unique_json;
mod klein;
mod klein_pins;
mod measurement;
mod mock;
mod png;
pub use png::decode_png_rgbx;
mod process;

pub use measurement::{GenerationMeasurements, MemoryCounters, TrialMemory};
pub use mock::MockProvider;
pub use process::{
    OwnedProcess, ProcessActivity, ProcessScreen, competing_process_activity, competing_processes,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{fmt, time::Instant};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    PerInvocation,
    Resident,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[repr(usize)]
pub enum Phase {
    Discover,
    Capabilities,
    Preflight,
    Start,
    Load,
    Warmup,
    Generate,
    Collect,
    Unload,
    Stop,
    VerifyTermination,
}

impl Phase {
    pub const ALL: [Self; 11] = [
        Self::Discover,
        Self::Capabilities,
        Self::Preflight,
        Self::Start,
        Self::Load,
        Self::Warmup,
        Self::Generate,
        Self::Collect,
        Self::Unload,
        Self::Stop,
        Self::VerifyTermination,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Discover => "discover",
            Self::Capabilities => "capabilities",
            Self::Preflight => "preflight",
            Self::Start => "start",
            Self::Load => "load",
            Self::Warmup => "warmup",
            Self::Generate => "generate",
            Self::Collect => "collect",
            Self::Unload => "unload",
            Self::Stop => "stop",
            Self::VerifyTermination => "verify_termination",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "outcome", content = "value", rename_all = "snake_case")]
pub enum Outcome {
    Supported(PhaseData),
    NotApplicable(String),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhaseData {
    Done,
    Discovery {
        build_id: String,
        mode: Mode,
    },
    Capabilities {
        generate: bool,
    },
    TrialSettings {
        bytes: usize,
        effective: BTreeMap<String, serde_json::Value>,
    },
    Generated {
        bytes: usize,
        includes_start_load_unload: bool,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    DeadlineExceeded,
    Cancelled,
    Crashed,
    ExitFailure,
    MalformedOutput,
    MissingOutput,
    ExtraOutput,
    MissingCapability,
    Compromised,
    IoFailure,
    SettingsMismatch,
    Unsupported,
    IncompatibleVersion,
    ResourceRefused,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
pub struct Fault {
    pub status: Status,
    pub detail: String,
}

impl Fault {
    pub fn new(status: Status, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }
}

impl From<std::io::Error> for Fault {
    fn from(error: std::io::Error) -> Self {
        Self::new(Status::IoFailure, error.to_string())
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:?}: {}", self.status, self.detail)
    }
}

impl std::error::Error for Fault {}

#[derive(Clone, Copy)]
pub struct PhaseContext<'a> {
    pub deadline: Instant,
    pub cancelled: &'a dyn Fn() -> bool,
}

impl PhaseContext<'_> {
    pub fn check(self) -> Result<(), Fault> {
        if (self.cancelled)() {
            return Err(Fault::new(Status::Cancelled, "runner interrupted"));
        }
        if Instant::now() >= self.deadline {
            return Err(Fault::new(
                Status::DeadlineExceeded,
                "phase deadline elapsed",
            ));
        }
        Ok(())
    }
}

/// Adapters interpret documented status, stdout, files and process observations.
/// Stderr is diagnostic data. A phase must honor its context, and cleanup must
/// verify owned processes have terminated before another invocation can start.
pub trait Provider {
    fn phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault>;

    /// Attempt documented shutdown before terminating any live owned processes.
    fn cleanup(&mut self) -> Result<(), Fault>;

    fn take_stderr(&mut self) -> Vec<u8>;
}
pub use engine::{
    DaemonIdentification, EngineModelSource, EngineProvider, MAX_ENGINE_PNG_BYTES,
    MeasurementLease, STAGED_MODELS, reads_weights_per_job, staged_model,
};
pub use klein::{
    ExternalModel, KLEIN_MODEL, KLEIN_REVISION, KleinKind, KleinPaths, KleinPins, KleinProvider,
    Z_IMAGE_MODEL, Z_IMAGE_REVISION,
};
