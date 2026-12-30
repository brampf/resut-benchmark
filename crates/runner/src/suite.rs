use crate::{
    Deadlines,
    bench_error::{Error, Result},
};
use resut_bench_adapters::{
    ExternalModel, KLEIN_MODEL, KLEIN_REVISION, KleinKind, KleinPaths, KleinPins, Mode, Phase,
    STAGED_MODELS, Z_IMAGE_MODEL, Z_IMAGE_REVISION, reads_weights_per_job,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{File, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf},
    time::Duration,
};

pub(crate) const MAX_SUITE_BYTES: u64 = 256 * 1024;
const MAX_TRIALS: u64 = 10_000;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    #[schemars(range(min = 1, max = 1))]
    suite_revision: u32,
    pub workload: Workload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate_workload: Option<Workload>,
    pub comparison_category: Category,
    #[serde(default)]
    pub host_policy: HostPolicy,
    #[serde(default = "sample_interval")]
    #[schemars(range(min = 1, max = 60000))]
    pub sample_interval_ms: u32,
    pub cooperating_lock: Option<PathBuf>,
    #[serde(default)]
    pub aa_control: bool,
    #[serde(default = "one")]
    #[schemars(range(max = 10000))]
    warmups: u32,
    #[serde(default = "five")]
    #[schemars(range(min = 1, max = 10000))]
    repetitions: u32,
    #[schemars(range(min = 1, max = 10000))]
    pub rounds: Option<u32>,
    #[serde(default)]
    deadlines_ms: PhaseLimits,
    #[schemars(length(min = 1, max = 10000))]
    pub providers: Vec<Instance>,
}

fn sample_interval() -> u32 {
    10
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn one() -> u32 {
    1
}
fn five() -> u32 {
    5
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Workload {
    #[schemars(length(min = 1, max = 256))]
    pub model: String,
    #[schemars(length(min = 1, max = 256))]
    pub model_revision: String,
    #[schemars(length(min = 1))]
    pub prompts: Vec<Prompt>,
    #[schemars(length(min = 1))]
    pub seeds: Vec<u64>,
    #[schemars(range(min = 1))]
    pub width: u32,
    #[schemars(range(min = 1))]
    pub height: u32,
    #[schemars(range(min = 1))]
    pub steps: u32,
    #[schemars(length(min = 1, max = 256))]
    pub scheduler: String,
    #[schemars(length(min = 1, max = 256))]
    pub precision: String,
    #[schemars(length(min = 1, max = 256))]
    pub profile: Option<String>,
    pub guidance: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct Prompt(#[schemars(length(max = 2048))] String);

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    NumericalEquivalence,
    ControlledPerformance,
    PracticalPerformance,
    Regression,
    InstrumentationOverhead,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct HostPolicy {
    #[schemars(range(max = 100))]
    pub(crate) minimum_free_memory_percent: u8,
    pub(crate) maximum_swap_increase_bytes: u64,
    pub(crate) require_no_thermal_warning: bool,
    /// Hold and verify temporary display-idle and system-idle sleep assertions.
    pub(crate) keep_awake: bool,
    #[schemars(range(max = 300000))]
    pub(crate) recovery_timeout_ms: u32,
    /// Exact names that trigger a violation on presence.
    pub(crate) competing_process_names: Vec<String>,
    /// Exact names screened by CPU activity. An empty list skips CPU sampling.
    pub(crate) active_competing_process_names: Vec<String>,
    /// Inclusive CPU threshold, in percent of one logical CPU. Default is 10.
    #[schemars(range(min = 1, max = 10000))]
    pub(crate) active_competitor_min_cpu_percent: u32,
    /// CPU sampling window in milliseconds. Default is 250.
    #[schemars(range(min = 1, max = 1000))]
    pub(crate) active_competitor_window_ms: u32,
    /// Exclude individual trials above this percent of one logical CPU.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 10000))]
    pub(crate) maximum_other_cpu_percent: Option<f64>,
    pub(crate) on_recovery_failure: RecoveryFailure,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 250, max = 60000))]
    pub(crate) study_sample_interval_ms: Option<u32>,
}

impl Default for HostPolicy {
    fn default() -> Self {
        Self {
            minimum_free_memory_percent: 15,
            maximum_swap_increase_bytes: 512 * 1024 * 1024,
            require_no_thermal_warning: true,
            keep_awake: false,
            recovery_timeout_ms: 5_000,
            competing_process_names: Vec::new(),
            active_competing_process_names: Vec::new(),
            active_competitor_min_cpu_percent: 10,
            active_competitor_window_ms: 250,
            on_recovery_failure: RecoveryFailure::Refuse,
            maximum_other_cpu_percent: None,
            study_sample_interval_ms: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecoveryFailure {
    Refuse,
    Compromised,
    Record,
}

pub(crate) const STUDY_LABEL: &str = "observation study: no timing baseline";

impl HostPolicy {
    pub(crate) fn study(&self) -> bool {
        self.on_recovery_failure == RecoveryFailure::Record
    }

    fn validate_z_image(&self, cooperating_lock: Option<&Path>) -> Result<()> {
        let checks = [
            (
                self.minimum_free_memory_percent >= 55,
                "minimum_free_memory_percent must be at least 55",
            ),
            (
                self.maximum_swap_increase_bytes <= 536_870_912,
                "maximum_swap_increase_bytes must be at most 536870912",
            ),
            (
                self.recovery_timeout_ms <= 30_000,
                "recovery_timeout_ms must be at most 30000",
            ),
            (
                self.on_recovery_failure == RecoveryFailure::Refuse,
                "on_recovery_failure must be refuse",
            ),
            (
                self.require_no_thermal_warning,
                "require_no_thermal_warning must be true",
            ),
            (self.keep_awake, "keep_awake must be true"),
            (
                cooperating_lock.is_some_and(|path| !path.as_os_str().is_empty()),
                "cooperating_lock must specify the cooperating GPU lock",
            ),
            (
                self.competing_process_names
                    .iter()
                    .any(|name| name == "resutd"),
                "competing_process_names must include resutd",
            ),
            (
                self.active_competitor_min_cpu_percent <= 10,
                "active_competitor_min_cpu_percent must be at most 10",
            ),
            // Changing the averaging window changes which bursts the screen sees.
            (
                self.active_competitor_window_ms == 250,
                "active_competitor_window_ms must be 250",
            ),
        ];
        if let Some((_, detail)) = checks.into_iter().find(|(passes, _)| !passes) {
            return Err(Error::invalid(format!(
                "Z-Image benchmark requires U3: {detail}"
            )));
        }
        for name in [
            "WallpaperAerialsExtension",
            "ScreenSaverEngine",
            "legacyScreenSaver",
            "Siliconed",
            "silicore-worker",
        ] {
            if !self
                .active_competing_process_names
                .iter()
                .any(|entry| entry == name)
            {
                return Err(Error::invalid(format!(
                    "Z-Image benchmark requires U3: active_competing_process_names must include {name}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    #[schemars(regex(pattern = "^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$"))]
    pub id: String,
    pub adapter: AdapterKind,
    pub executable: PathBuf,
    #[serde(default)]
    pub settings: InstanceSettings,
}

impl Instance {
    pub(crate) fn precision<'a>(&'a self, workload: &'a Workload) -> &'a str {
        self.settings
            .precision
            .as_deref()
            .unwrap_or(&workload.precision)
    }

    pub(crate) fn klein_paths(&self) -> KleinPaths {
        KleinPaths {
            python: self
                .settings
                .python
                .clone()
                .unwrap_or_else(|| self.executable.clone()),
            entry_point: self
                .settings
                .entry_point
                .clone()
                .expect("validated entry_point"),
            mflux_cli: (self.adapter == AdapterKind::Mflux).then(|| self.executable.clone()),
            snapshot: self.settings.snapshot.clone().expect("validated snapshot"),
        }
    }

    pub(crate) fn klein_pins(&self, kind: KleinKind, model: ExternalModel) -> KleinPins {
        #[cfg(test)]
        if let Some(pins) = &self.settings.test_pins {
            return pins.clone();
        }
        KleinPins::published(kind, model)
    }

    pub(crate) fn request(
        &self,
        workload: &Workload,
        slot: &TrialSlot,
    ) -> BTreeMap<String, serde_json::Value> {
        let mut request = workload.request(slot);
        if let Some(kind) = self.adapter.klein() {
            request.insert("scheduler".into(), serde_json::json!(kind.scheduler()));
            request.insert("profile".into(), serde_json::Value::Null);
            if workload.model == Z_IMAGE_MODEL && kind == KleinKind::Mflux {
                request.insert("steps".into(), serde_json::json!(8));
                request.insert("guidance".into(), serde_json::Value::Null);
            }
        }
        request
    }

    pub(crate) fn mode(&self) -> Mode {
        if self.adapter == AdapterKind::ResutEngine {
            Mode::Resident
        } else {
            self.settings.mode.into()
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AdapterKind {
    Mock,
    ResutEngine,
    Mflux,
    Diffusers,
}

impl AdapterKind {
    pub(crate) fn klein(self) -> Option<KleinKind> {
        match self {
            Self::Mflux => Some(KleinKind::Mflux),
            Self::Diffusers => Some(KleinKind::Diffusers),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct InstanceSettings {
    pub mode: Lifecycle,
    #[schemars(regex(pattern = "^/"))]
    pub scenario: Option<PathBuf>,
    #[serde(skip_serializing_if = "StudyWorkload::is_primary")]
    pub(crate) study_workload: StudyWorkload,
    pub daemon: Option<PathBuf>,
    pub model_store: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub python: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_point: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<PathBuf>,
    #[cfg(test)]
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) test_pins: Option<KleinPins>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StudyWorkload {
    #[default]
    Primary,
    Alternate,
    Alternating,
}

impl StudyWorkload {
    fn is_primary(&self) -> bool {
        *self == Self::Primary
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    #[default]
    PerInvocation,
    Resident,
}

impl From<Lifecycle> for Mode {
    fn from(value: Lifecycle) -> Self {
        match value {
            Lifecycle::PerInvocation => Self::PerInvocation,
            Lifecycle::Resident => Self::Resident,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct PhaseLimits {
    discover: Option<Millis>,
    capabilities: Option<Millis>,
    preflight: Option<Millis>,
    start: Option<Millis>,
    load: Option<Millis>,
    warmup: Option<Millis>,
    generate: Option<Millis>,
    collect: Option<Millis>,
    unload: Option<Millis>,
    stop: Option<Millis>,
    verify_termination: Option<Millis>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
struct Millis(#[schemars(range(min = 1, max = 3600000))] u32);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub round: u32,
    pub position: u32,
    pub instance_id: String,
    pub trials: Vec<TrialSlot>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrialSlot {
    pub trial_id: u32,
    pub prompt_index: usize,
    pub seed: u64,
    pub kind: TrialKind,
    #[serde(default, skip_serializing_if = "is_false")]
    pub(crate) alternate: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrialKind {
    Cold,
    ProcessCold,
    ModelCold,
    FirstJob,
    FollowUpJob,
    StudySwitch,
    Warmup,
    Measured,
}

pub(crate) struct LoadedSuite {
    pub suite: Suite,
    pub digest: String,
    pub bytes: Vec<u8>,
}

impl LoadedSuite {
    pub fn resolve_paths(&mut self, source: &Path) -> Result<()> {
        let source = std::path::absolute(source)?;
        let base = source
            .parent()
            .ok_or_else(|| Error::invalid("suite path has no parent"))?;
        let resolve = |path: &mut PathBuf| {
            if path.is_relative() {
                let mut absolute = PathBuf::new();
                for component in base.join(&*path).components() {
                    if component == Component::ParentDir {
                        absolute.pop();
                    } else {
                        absolute.push(component);
                    }
                }
                *path = absolute;
            }
        };
        if let Some(lock) = &mut self.suite.cooperating_lock {
            resolve(lock);
        }
        for provider in &mut self.suite.providers {
            if provider.adapter != AdapterKind::Mock {
                resolve(&mut provider.executable);
                let settings = &mut provider.settings;
                for path in [
                    &mut settings.daemon,
                    &mut settings.model_store,
                    &mut settings.python,
                    &mut settings.entry_point,
                    &mut settings.snapshot,
                ]
                .into_iter()
                .flatten()
                {
                    resolve(path);
                }
            }
        }
        Ok(())
    }

    pub fn read(path: &Path, expected: Option<&str>) -> Result<Self> {
        let bytes = read_bounded(path, MAX_SUITE_BYTES).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Error::new(
                    "file_not_found",
                    format!("suite not found: {}", path.display()),
                )
            } else {
                error.into()
            }
        })?;
        let mut loaded = Self::decode(bytes, expected)?;
        loaded.suite.require_full_models()?;
        loaded.suite.validate()?;
        loaded.resolve_paths(path)?;
        Ok(loaded)
    }

    // Stored evidence uses the original revision 1 admission rules.
    pub fn parse(bytes: Vec<u8>, expected: Option<&str>) -> Result<Self> {
        let loaded = Self::decode(bytes, expected)?;
        loaded.suite.validate()?;
        Ok(loaded)
    }

    fn decode(bytes: Vec<u8>, expected: Option<&str>) -> Result<Self> {
        let digest = hash(&bytes);
        if expected.is_some_and(|expected| expected != digest) {
            return Err(Error::new(
                "digest_mismatch",
                "suite SHA-256 differs from the expected digest",
            ));
        }
        let source =
            std::str::from_utf8(&bytes).map_err(|error| Error::invalid(error.to_string()))?;
        // Dispatch before parsing revision-specific fields.
        #[derive(Deserialize)]
        struct Revision {
            suite_revision: u32,
        }
        let revision: Revision =
            toml::from_str(source).map_err(|error| Error::invalid(error.to_string()))?;
        if revision.suite_revision != 1 {
            return Err(Error {
                code: 2,
                ..Error::new(
                    "unsupported_suite_revision",
                    revision.suite_revision.to_string(),
                )
            });
        }
        let suite: Suite =
            toml::from_str(source).map_err(|error| Error::invalid(error.to_string()))?;
        Ok(Self {
            suite,
            digest,
            bytes,
        })
    }
}

impl Suite {
    pub(crate) fn revision(&self) -> u32 {
        self.suite_revision
    }

    pub(crate) fn deadlines(&self) -> impl Iterator<Item = (Phase, u32)> + '_ {
        let limits = &self.deadlines_ms;
        Phase::ALL
            .into_iter()
            .zip([
                limits.discover,
                limits.capabilities,
                limits.preflight,
                limits.start,
                limits.load,
                limits.warmup,
                limits.generate,
                limits.collect,
                limits.unload,
                limits.stop,
                limits.verify_termination,
            ])
            .filter_map(|(phase, limit)| limit.map(|Millis(ms)| (phase, ms)))
    }

    pub(crate) fn phase_deadlines(&self) -> Deadlines {
        let mut deadlines = Deadlines::default();
        for (phase, ms) in self.deadlines() {
            deadlines.set(phase, Duration::from_millis(ms.into()));
        }
        deadlines
    }

    pub(crate) fn workload(&self, alternate: bool) -> &Workload {
        if alternate {
            self.alternate_workload
                .as_ref()
                .expect("validated alternate workload")
        } else {
            &self.workload
        }
    }

    pub(crate) fn external_model(&self, instance: &Instance) -> ExternalModel {
        self.workload(instance.settings.study_workload == StudyWorkload::Alternate)
            .external_model()
    }

    pub(crate) fn engine_settings(
        &self,
        instance: &Instance,
    ) -> Vec<BTreeMap<String, serde_json::Value>> {
        let selections: &[bool] = match instance.settings.study_workload {
            StudyWorkload::Primary => &[false],
            StudyWorkload::Alternate => &[true],
            StudyWorkload::Alternating => &[false, true],
        };
        selections
            .iter()
            .map(|&alternate| {
                let workload = self.workload(alternate);
                instance.request(
                    workload,
                    &TrialSlot {
                        trial_id: 0,
                        prompt_index: 0,
                        seed: workload.seeds[0],
                        kind: TrialKind::ModelCold,
                        alternate,
                    },
                )
            })
            .collect()
    }

    pub(crate) fn require_full_models(&self) -> Result<()> {
        let mock_only = self
            .providers
            .iter()
            .all(|provider| provider.adapter == AdapterKind::Mock);
        for workload in std::iter::once(&self.workload).chain(&self.alternate_workload) {
            let name = workload.model.to_ascii_lowercase();
            if let Some(model) = STAGED_MODELS.iter().find(|model| {
                name.contains(model.family)
                    || workload.model_revision == model.revision
                    || workload.scheduler == model.scheduler
            }) {
                if workload.model != model.name || workload.model_revision != model.revision {
                    return Err(Error::invalid(format!(
                        "staged Engine workloads require {} at revision {}",
                        model.name, model.revision
                    )));
                }
                if self.host_policy.study()
                    || self
                        .providers
                        .iter()
                        .any(|provider| provider.adapter != AdapterKind::ResutEngine)
                {
                    return Err(Error::invalid(format!(
                        "{} requires an Engine-only benchmark suite",
                        model.name
                    )));
                }
                if workload.steps != model.steps
                    || workload.guidance.is_some()
                    || workload.scheduler != model.scheduler
                    || workload.precision != "bf16"
                    || workload.profile.as_deref() != Some("reference")
                {
                    return Err(Error::invalid(format!(
                        "{} requires BF16, profile reference, scheduler {}, exactly {} steps and omitted guidance",
                        model.name, model.scheduler, model.steps
                    )));
                }
            }
            if workload.precision != "bf16" && !(mock_only && workload.precision == "mock") {
                return Err(Error::invalid(format!(
                    "new trials require precision = \"bf16\"; found {:?}",
                    workload.precision
                )));
            }
        }
        for provider in &self.providers {
            if let Some(precision) = &provider.settings.precision {
                return Err(Error::invalid(format!(
                    "new trials require precision = \"bf16\" in the workload; instance {:?} sets precision = {precision:?}",
                    provider.id
                )));
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        let study = self.host_policy.study();
        for workload in std::iter::once(&self.workload).chain(&self.alternate_workload) {
            workload.validate(study)?;
        }
        if !study && self.workload.model == Z_IMAGE_MODEL {
            self.host_policy
                .validate_z_image(self.cooperating_lock.as_deref())?;
        }
        if self.host_policy.study_sample_interval_ms.is_some() != study
            || self
                .host_policy
                .study_sample_interval_ms
                .is_some_and(|ms| !(250..=60000).contains(&ms))
            || (study && self.host_policy.recovery_timeout_ms == 0)
            || (self.alternate_workload.is_some()
                && (!study
                    || self.workload.model != Z_IMAGE_MODEL
                    || self.alternate_workload.as_ref().is_none_or(|w| {
                        w.model != KLEIN_MODEL || w.prompts.len() != 1 || w.seeds.len() != 1
                    })
                    || self.workload.prompts.len() != 1
                    || self.workload.seeds.len() != 1
                    || self.warmups != 0
                    || self.repetitions != 1))
        {
            return Err(Error::invalid(
                "invalid observation study policy or alternate workload",
            ));
        }
        if self
            .host_policy
            .maximum_other_cpu_percent
            .is_some_and(|percent| !(0.0..=10_000.0).contains(&percent))
        {
            return Err(Error::invalid(
                "maximum_other_cpu_percent must be between 0 and 10000",
            ));
        }
        if self.repetitions == 0
            || self.host_policy.minimum_free_memory_percent > 100
            || self.host_policy.recovery_timeout_ms > 300_000
            || !(1..=10_000).contains(&self.host_policy.active_competitor_min_cpu_percent)
            || !(1..=1_000).contains(&self.host_policy.active_competitor_window_ms)
            || self
                .host_policy
                .competing_process_names
                .iter()
                .chain(&self.host_policy.active_competing_process_names)
                .any(|name| invalid_label(name))
            || !(1..=60_000).contains(&self.sample_interval_ms)
            || self
                .deadlines()
                .any(|(_, ms)| !(1..=3_600_000).contains(&ms))
        {
            return Err(Error::invalid(
                "invalid workload, trial counts, host policy or deadlines",
            ));
        }
        let mut ids = BTreeSet::new();
        let mut engine_stores = BTreeMap::new();
        for provider in &self.providers {
            let selection = provider.settings.study_workload;
            if selection != StudyWorkload::Primary
                && (self.alternate_workload.is_none()
                    || (selection == StudyWorkload::Alternating
                        && provider.adapter != AdapterKind::ResutEngine))
            {
                return Err(Error::invalid(
                    "study workload selection requires an alternate workload; alternating epochs require Engine",
                ));
            }
            let workload = self.workload(selection == StudyWorkload::Alternate);
            let precision = provider.precision(workload);
            if provider.settings.precision.is_some()
                && (precision != "u8"
                    || provider.adapter != AdapterKind::ResutEngine
                    || workload.precision != "bf16"
                    || workload.profile.as_deref() != Some("reference"))
            {
                return Err(Error::invalid(
                    "instance precision must be u8 on an Engine instance of a BF16 reference suite",
                ));
            }
            if precision == "u8" {
                workload.validate_u8(study)?;
                if !matches!(
                    provider.adapter,
                    AdapterKind::ResutEngine | AdapterKind::Mflux
                ) {
                    return Err(Error::invalid("u8 requires Engine or MFLUX"));
                }
                if provider.adapter == AdapterKind::ResutEngine
                    && provider.settings.precision.is_none()
                    && workload.profile.as_deref() != Some("optimized")
                {
                    return Err(Error::invalid("Engine u8 requires profile optimized"));
                }
            }
            let id = provider.id.as_bytes();
            if id.is_empty()
                || id.len() > 64
                || !id[0].is_ascii_alphanumeric()
                || !id
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                || !ids.insert(&provider.id)
            {
                return Err(Error::invalid(format!(
                    "invalid or duplicate instance ID: {:?}",
                    provider.id
                )));
            }
            if (provider.adapter == AdapterKind::Mock && !provider.executable.is_absolute())
                || provider.executable.as_os_str().is_empty()
                || provider
                    .settings
                    .scenario
                    .as_ref()
                    .is_some_and(|path| !path.is_absolute())
            {
                return Err(Error::invalid(
                    "executable and scenario paths must be absolute",
                ));
            }
            if provider.adapter == AdapterKind::ResutEngine {
                let expected_daemon = provider.executable.with_file_name("resutd");
                if provider
                    .executable
                    .file_name()
                    .is_none_or(|name| name != "resut")
                    || provider.settings.daemon.as_ref() != Some(&expected_daemon)
                    || provider
                        .settings
                        .model_store
                        .as_ref()
                        .is_some_and(|path| path.as_os_str().is_empty())
                    || provider.settings.scenario.is_some()
                    || !matches!(provider.settings.mode, Lifecycle::PerInvocation)
                    || (selection == StudyWorkload::Alternating
                        && self.workload(true).profile.is_none())
                    || workload.profile.is_none()
                    || self.cooperating_lock.is_none()
                {
                    return Err(Error::invalid(
                        "Engine requires a resut/resutd sibling pair, profile and cooperating_lock, with a nonempty model_store if set",
                    ));
                }
                if !reads_weights_per_job(&workload.model) && workload.guidance.is_none() {
                    return Err(Error::invalid("Engine requires guidance for this workload"));
                }
                if precision == "u8" && provider.settings.model_store.is_none() {
                    return Err(Error::invalid("Engine u8 requires an explicit model_store"));
                }
                if let Some(store) = &provider.settings.model_store
                    && engine_stores.insert(store, precision).is_some_and(|other| {
                        other != precision && (other == "u8" || precision == "u8")
                    })
                {
                    return Err(Error::invalid(
                        "Engine u8 and BF16 require separate model stores",
                    ));
                }
            } else if provider.settings.daemon.is_some() || provider.settings.model_store.is_some()
            {
                return Err(Error::invalid("daemon and model_store are Engine settings"));
            }
            let settings = &provider.settings;
            if provider.adapter.klein().is_some() {
                let present = |path: &Option<PathBuf>| {
                    path.as_ref().is_some_and(|p| !p.as_os_str().is_empty())
                };
                if !present(&settings.entry_point)
                    || !present(&settings.snapshot)
                    || (if provider.adapter == AdapterKind::Mflux {
                        !present(&settings.python)
                    } else {
                        settings.python.is_some()
                    })
                    || settings.scenario.is_some()
                    || !matches!(settings.mode, Lifecycle::PerInvocation)
                    || self.cooperating_lock.is_none()
                {
                    return Err(Error::invalid(
                        "Klein adapters require entry_point, snapshot, cooperating_lock, and a Python path (MFLUX settings.python or Diffusers executable)",
                    ));
                }
                if !matches!(self.comparison_category, Category::PracticalPerformance) {
                    return Err(Error {
                        code: 3,
                        ..Error::new(
                            "unsupported",
                            "Klein adapters require practical_performance; RNG and scheduler equivalence are not established",
                        )
                    });
                }
                if workload.model != Z_IMAGE_MODEL
                    && (workload.model != KLEIN_MODEL
                        || workload.model_revision != KLEIN_REVISION
                        || !matches!(precision, "bf16" | "u8")
                        || workload.guidance != Some(1.0)
                        || !matches!(
                            workload.scheduler.as_str(),
                            "flux2_euler" | "provider_default"
                        )
                        || workload.seeds.iter().any(|seed| *seed > i64::MAX as u64))
                {
                    return Err(Error {
                        code: 3,
                        ..Error::new(
                            "unsupported",
                            "Klein adapters require the G2 model revision, BF16, guidance 1.0, provider-default schedulers and signed 64-bit seeds",
                        )
                    });
                }
            } else if settings.python.is_some()
                || settings.entry_point.is_some()
                || settings.snapshot.is_some()
            {
                return Err(Error::invalid(
                    "python, entry_point and snapshot are Klein adapter settings",
                ));
            }
        }
        let n = self.providers.len() as u32;
        let rounds = self.rounds.unwrap_or(n);
        if n == 0 || rounds == 0 || !rounds.is_multiple_of(n) {
            return Err(Error::invalid(
                "rounds must be a positive multiple of the provider instance count",
            ));
        }
        let cases =
            (self.workload.prompts.len() as u64).saturating_mul(self.workload.seeds.len() as u64);
        let trials_per_instance =
            cases.saturating_mul(u64::from(self.warmups) + u64::from(self.repetitions));
        let resident_count = self
            .providers
            .iter()
            .map(|p| match (p.adapter, p.mode()) {
                (AdapterKind::ResutEngine, _)
                    if p.settings.study_workload == StudyWorkload::Alternating =>
                {
                    4
                }
                (AdapterKind::ResutEngine, _) => 2,
                (_, Mode::Resident) => 1,
                _ => 0,
            })
            .sum::<u64>();
        let maximum = trials_per_instance
            .saturating_mul(u64::from(n))
            .saturating_add(resident_count)
            .saturating_mul(u64::from(rounds));
        if maximum > MAX_TRIALS {
            return Err(Error::invalid(
                "suite exceeds the 10,000 trial scheduling bound",
            ));
        }
        Ok(())
    }

    pub(crate) fn schedule(&self) -> Vec<Block> {
        self.schedule_with_staged_phases(true)
    }

    pub(crate) fn schedule_with_staged_phases(&self, staged_phases: bool) -> Vec<Block> {
        let n = self.providers.len() as u32;
        let mut next = 1;
        let mut blocks = Vec::new();
        for round in 0..self.rounds.unwrap_or(n) {
            for position in 0..n {
                let provider = &self.providers[((round + position) % n) as usize];
                let alternate = provider.settings.study_workload == StudyWorkload::Alternate;
                let workload = self.workload(alternate);
                let staged = staged_phases && reads_weights_per_job(&workload.model);
                let cases = || {
                    (0..workload.prompts.len())
                        .flat_map(|prompt| workload.seeds.iter().map(move |seed| (prompt, *seed)))
                };
                let mut trials = Vec::new();
                let mut append = |kind, alternate, (prompt_index, seed)| {
                    trials.push(TrialSlot {
                        trial_id: next,
                        prompt_index,
                        seed,
                        kind,
                        alternate,
                    });
                    next += 1;
                };
                if provider.settings.study_workload == StudyWorkload::Alternating {
                    let first = round % 2 == 1;
                    append(
                        TrialKind::ProcessCold,
                        first,
                        (0, self.workload(first).seeds[0]),
                    );
                    for (kind, alternate) in [
                        (TrialKind::ModelCold, first),
                        (TrialKind::ModelCold, !first),
                        (TrialKind::StudySwitch, first),
                        (TrialKind::StudySwitch, !first),
                    ] {
                        append(kind, alternate, (0, self.workload(alternate).seeds[0]));
                    }
                } else {
                    if provider.adapter == AdapterKind::ResutEngine {
                        append(TrialKind::ProcessCold, alternate, (0, workload.seeds[0]));
                        let kind = if staged {
                            TrialKind::FirstJob
                        } else {
                            TrialKind::ModelCold
                        };
                        append(kind, alternate, (0, workload.seeds[0]));
                    } else if provider.mode() == Mode::Resident {
                        append(TrialKind::Cold, alternate, (0, workload.seeds[0]));
                    }
                    for _ in 0..self.warmups {
                        for case in cases() {
                            append(TrialKind::Warmup, alternate, case);
                        }
                    }
                    let measured = if staged {
                        TrialKind::FollowUpJob
                    } else {
                        TrialKind::Measured
                    };
                    for _ in 0..self.repetitions {
                        for case in cases() {
                            append(measured, alternate, case);
                        }
                    }
                }
                blocks.push(Block {
                    round,
                    position,
                    instance_id: provider.id.clone(),
                    trials,
                });
            }
        }
        blocks
    }
}

impl Workload {
    fn external_model(&self) -> ExternalModel {
        if self.model == Z_IMAGE_MODEL {
            ExternalModel::ZImage
        } else {
            ExternalModel::Klein
        }
    }

    fn validate(&self, study: bool) -> Result<()> {
        if [
            &self.model,
            &self.model_revision,
            &self.scheduler,
            &self.precision,
        ]
        .iter()
        .any(|text| invalid_label(text))
            || self.profile.as_deref().is_some_and(invalid_label)
            || self.prompts.is_empty()
            || self.prompts.iter().any(|prompt| prompt.0.len() > 2_048)
            || self.seeds.is_empty()
            || [self.width, self.height, self.steps].contains(&0)
            || self.guidance.is_some_and(|guidance| !guidance.is_finite())
        {
            return Err(Error::invalid("invalid workload"));
        }
        let benchmark_z_image_name = !study
            && self
                .model
                .to_ascii_lowercase()
                .replace(|ch: char| !ch.is_ascii_alphanumeric(), "")
                .contains("zimage");
        let is_z_image = benchmark_z_image_name
            || matches!(self.model.as_str(), Z_IMAGE_MODEL | "z-image-turbo")
            || self.model_revision == Z_IMAGE_REVISION;
        if !is_z_image {
            return Ok(());
        }
        if self.model != Z_IMAGE_MODEL
            || self.model_revision != Z_IMAGE_REVISION
            || !(self.precision == "bf16" || !study && self.precision == "u8")
            || self.guidance != Some(0.0)
            || self.scheduler != "provider_default"
            || self.steps != 9
            || self.width != 512
            || self.height != 512
            || self.seeds != [42]
            || self.prompts.len() != 1
            || (!study
                && (self.profile.as_deref()
                    != Some(if self.precision == "u8" {
                        "optimized"
                    } else {
                        "reference"
                    })
                    || self.prompts[0].0
                        != "A blue ceramic mug on a wooden table in morning light."))
        {
            let mode = if study { "study" } else { "benchmark" };
            return Err(Error::invalid(format!(
                "Z-Image {mode} requires the pinned G2 workload"
            )));
        }
        Ok(())
    }

    fn validate_u8(&self, study: bool) -> Result<()> {
        if study
            || (self.model != Z_IMAGE_MODEL
                && (self.model != KLEIN_MODEL
                    || self.model_revision != KLEIN_REVISION
                    || self.width != 512
                    || self.height != 512
                    || self.steps != 4
                    || self.guidance != Some(1.0)
                    || !matches!(self.scheduler.as_str(), "flux2_euler" | "provider_default")
                    || self.seeds != [42]
                    || self.prompts.len() != 1
                    || self.prompts[0].0
                        != "A blue ceramic mug on a wooden table in morning light."))
        {
            return Err(Error::invalid(
                "u8 requires a pinned Klein or Z-Image benchmark workload",
            ));
        }
        Ok(())
    }

    pub(crate) fn request(&self, slot: &TrialSlot) -> BTreeMap<String, serde_json::Value> {
        use serde_json::json;
        let mut settings = BTreeMap::from([
            ("model".into(), json!(self.model)),
            ("model_revision".into(), json!(self.model_revision)),
            ("prompt".into(), json!(self.prompts[slot.prompt_index])),
            ("seed".into(), json!(slot.seed)),
            ("width".into(), json!(self.width)),
            ("height".into(), json!(self.height)),
            ("steps".into(), json!(self.steps)),
            ("scheduler".into(), json!(self.scheduler)),
            ("precision".into(), json!(self.precision)),
            ("profile".into(), json!(self.profile)),
        ]);
        if let Some(guidance) = self.guidance {
            settings.insert("guidance".into(), json!(guidance));
        }
        settings
    }
}

fn invalid_label(text: &str) -> bool {
    text.trim().is_empty() || text.len() > 256
}

pub(crate) fn read_bounded(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let source = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    read_limited(source, max)
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))
}

pub(crate) fn read_limited(source: File, max: u64) -> io::Result<Vec<u8>> {
    if !source.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut bytes = Vec::new();
    source.take(max + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(io::Error::other(format!("file exceeds {max} bytes")));
    }
    Ok(bytes)
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let bytes = file.read(&mut buffer)?;
        if bytes == 0 {
            break;
        }
        hasher.update(&buffer[..bytes]);
    }
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(digest: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(result, "{byte:02x}").expect("writing to a String");
    }
    result
}

#[cfg(test)]
mod study_tests {
    use super::*;

    const CASES: [(&str, usize); 5] = [
        (
            include_str!("../../../suites/m7/01-z-image-provider-order.toml"),
            9,
        ),
        (
            include_str!("../../../suites/m7/02-mflux-model-order.toml"),
            8,
        ),
        (
            include_str!("../../../suites/m7/03-diffusers-model-order.toml"),
            8,
        ),
        (
            include_str!("../../../suites/m7/04-engine-z-image-epochs.toml"),
            3,
        ),
        (
            include_str!("../../../suites/m7/05-engine-model-switch-epochs.toml"),
            6,
        ),
    ];

    #[test]
    fn study_suites_preserve_controls_and_schedule_the_five_conditions() {
        for (index, (bytes, blocks)) in CASES.into_iter().enumerate() {
            let suite = LoadedSuite::parse(bytes.as_bytes().to_vec(), None)
                .unwrap()
                .suite;
            let schedule = suite.schedule();
            assert_eq!(schedule.len(), blocks);
            let host = &suite.host_policy;
            assert!(host.study() && host.keep_awake && host.require_no_thermal_warning);
            assert_eq!(host.study_sample_interval_ms, Some(1000));
            assert_eq!(host.recovery_timeout_ms, 180_000);
            for name in [
                "WallpaperAerialsExtension",
                "ScreenSaverEngine",
                "legacyScreenSaver",
                "Siliconed",
                "silicore-worker",
            ] {
                assert!(
                    host.active_competing_process_names
                        .iter()
                        .any(|entry| entry == name)
                );
            }
            assert_eq!(
                suite.cooperating_lock.as_deref(),
                Some(Path::new("../../../logs/gpu.lock"))
            );
            for round in schedule.chunks(suite.providers.len()) {
                let ids: BTreeSet<_> = round.iter().map(|block| &block.instance_id).collect();
                assert_eq!(ids.len(), suite.providers.len());
            }
            for (provider_index, provider) in suite.providers.iter().enumerate() {
                let positions: Vec<_> = schedule
                    .iter()
                    .filter(|block| block.instance_id == provider.id)
                    .map(|block| block.position as usize)
                    .collect();
                assert!(positions.len() >= 3);
                for (round, position) in positions.into_iter().enumerate() {
                    let n = suite.providers.len();
                    assert_eq!(position, (provider_index + n - round % n) % n);
                }
            }
            if index == 4 {
                for (round, block) in schedule.iter().enumerate() {
                    let first = round % 2 == 1;
                    let selectors: Vec<_> =
                        block.trials.iter().map(|slot| slot.alternate).collect();
                    assert_eq!(selectors, [first, first, !first, first, !first]);
                    let kinds: Vec<_> = block.trials.iter().map(|slot| slot.kind).collect();
                    assert_eq!(
                        kinds,
                        [
                            TrialKind::ProcessCold,
                            TrialKind::ModelCold,
                            TrialKind::ModelCold,
                            TrialKind::StudySwitch,
                            TrialKind::StudySwitch,
                        ]
                    );
                }
            }
        }
    }

    #[test]
    fn study_validation_refuses_other_z_image_revisions_and_invalid_sampling() {
        let suite = CASES[0].0;
        let wrong_revision = suite.replace(Z_IMAGE_REVISION, KLEIN_REVISION);
        assert!(LoadedSuite::parse(wrong_revision.into_bytes(), None).is_err());
        let invalid = suite.replace(
            "study_sample_interval_ms = 1000",
            "study_sample_interval_ms = 0",
        );
        assert!(LoadedSuite::parse(invalid.into_bytes(), None).is_err());
    }

    const Z_IMAGE_BENCHMARK: &str = include_str!("../../../suites/engine-z-image-builds.toml");

    #[test]
    fn z_image_benchmark_accepts_adopted_and_stricter_u3_values() {
        let suite = LoadedSuite::parse(Z_IMAGE_BENCHMARK.as_bytes().to_vec(), None)
            .unwrap()
            .suite;
        assert!(!suite.host_policy.study());
        let order: Vec<_> = suite
            .schedule()
            .into_iter()
            .map(|b| b.instance_id)
            .collect();
        assert_eq!(order, ["baseline", "candidate", "candidate", "baseline"]);
        let strict = Z_IMAGE_BENCHMARK
            .replace("percent = 55", "percent = 56")
            .replace("bytes = 536870912", "bytes = 536870911")
            .replace("timeout_ms = 30000", "timeout_ms = 29999")
            .replace("cpu_percent = 10", "cpu_percent = 9")
            .replace(
                "\"silicore-worker\",",
                "\"silicore-worker\", \"another-worker\",",
            );
        LoadedSuite::parse(strict.into_bytes(), None).unwrap();
    }

    #[test]
    fn z_image_benchmark_refuses_each_weaker_control() {
        for (original, replacement, field) in [
            (
                "percent = 55",
                "percent = 54",
                "minimum_free_memory_percent",
            ),
            (
                "bytes = 536870912",
                "bytes = 536870913",
                "maximum_swap_increase_bytes",
            ),
            (
                "timeout_ms = 30000",
                "timeout_ms = 30001",
                "recovery_timeout_ms",
            ),
            ("\"refuse\"", "\"compromised\"", "on_recovery_failure"),
            (
                "require_no_thermal_warning = true",
                "require_no_thermal_warning = false",
                "require_no_thermal_warning",
            ),
            ("keep_awake = true", "keep_awake = false", "keep_awake"),
            (
                "cooperating_lock = \"../../logs/gpu.lock\"",
                "",
                "cooperating_lock",
            ),
            ("../../logs/gpu.lock", "", "cooperating_lock"),
            (
                "[\"resutd\"]",
                "[]",
                "competing_process_names must include resutd",
            ),
            (
                "cpu_percent = 10",
                "cpu_percent = 11",
                "active_competitor_min_cpu_percent",
            ),
            (
                "window_ms = 250",
                "window_ms = 251",
                "active_competitor_window_ms",
            ),
            (
                "window_ms = 250",
                "window_ms = 249",
                "active_competitor_window_ms",
            ),
            (
                "\"WallpaperAerialsExtension\",",
                "",
                "active_competing_process_names must include WallpaperAerialsExtension",
            ),
            (
                "\"ScreenSaverEngine\",",
                "",
                "active_competing_process_names must include ScreenSaverEngine",
            ),
            (
                "\"legacyScreenSaver\",",
                "",
                "active_competing_process_names must include legacyScreenSaver",
            ),
            (
                "\"Siliconed\",",
                "",
                "active_competing_process_names must include Siliconed",
            ),
            (
                "\"silicore-worker\",",
                "",
                "active_competing_process_names must include silicore-worker",
            ),
        ] {
            assert!(Z_IMAGE_BENCHMARK.contains(original), "{field}");
            let source = Z_IMAGE_BENCHMARK.replace(original, replacement);
            let error = LoadedSuite::parse(source.into_bytes(), None).err().unwrap();
            assert_eq!(error.status, "invalid_suite");
            assert!(
                error.detail.starts_with("Z-Image benchmark requires U3:"),
                "{error:?}"
            );
            assert!(error.detail.contains(field), "{error:?}");
        }
    }

    #[test]
    fn z_image_benchmark_refuses_unpinned_workloads() {
        for (pinned, other) in [
            (Z_IMAGE_MODEL, "z-image-turbo"),
            (Z_IMAGE_REVISION, KLEIN_REVISION),
            ("512", "1024"),
            ("steps = 9", "steps = 8"),
            ("[42]", "[43]"),
            ("A blue ceramic mug", "A red ceramic mug"),
            ("\"reference\"", "\"custom\""),
            ("\"bf16\"", "\"f16\""),
            ("\"provider_default\"", "\"z_image_euler\""),
            ("guidance = 0.0", "guidance = 1.0"),
        ] {
            let source = Z_IMAGE_BENCHMARK.replace(pinned, other);
            let error = LoadedSuite::parse(source.into_bytes(), None).err().unwrap();
            assert_eq!(
                error.detail,
                "Z-Image benchmark requires the pinned G2 workload"
            );
        }
        let alias = Z_IMAGE_BENCHMARK
            .replace(Z_IMAGE_MODEL, "Z_Image_Turbo")
            .replace(Z_IMAGE_REVISION, KLEIN_REVISION);
        assert!(LoadedSuite::parse(alias.into_bytes(), None).is_err());
    }
}
