use crate::{
    Deadlines,
    bench_error::{Error, Result},
};
use resut_bench_adapters::{
    KLEIN_MODEL, KLEIN_REVISION, KleinKind, KleinPaths, KleinPins, Mode, Phase,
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
    pub(crate) on_recovery_failure: RecoveryFailure,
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
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecoveryFailure {
    Refuse,
    Compromised,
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

    pub(crate) fn klein_pins(&self, kind: KleinKind) -> KleinPins {
        #[cfg(test)]
        if let Some(pins) = &self.settings.test_pins {
            return pins.clone();
        }
        KleinPins::published(kind)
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
    pub daemon: Option<PathBuf>,
    pub model_store: Option<PathBuf>,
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
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrialKind {
    Cold,
    ProcessCold,
    ModelCold,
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
        let mut loaded = Self::parse(bytes, expected)?;
        loaded.resolve_paths(path)?;
        Ok(loaded)
    }

    pub fn parse(bytes: Vec<u8>, expected: Option<&str>) -> Result<Self> {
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
        suite.validate()?;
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

    pub(crate) fn validate(&self) -> Result<()> {
        let workload = &self.workload;
        if [
            &workload.model,
            &workload.model_revision,
            &workload.scheduler,
            &workload.precision,
        ]
        .iter()
        .any(|text| invalid_label(text))
            || workload.profile.as_deref().is_some_and(invalid_label)
            || workload.prompts.is_empty()
            || workload.prompts.iter().any(|prompt| prompt.0.len() > 2_048)
            || workload.seeds.is_empty()
            || [workload.width, workload.height, workload.steps].contains(&0)
            || self.repetitions == 0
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
        for provider in &self.providers {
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
                        .is_none_or(|path| path.as_os_str().is_empty())
                    || provider.settings.scenario.is_some()
                    || !matches!(provider.settings.mode, Lifecycle::PerInvocation)
                    || workload.profile.is_none()
                    || workload
                        .guidance
                        .is_none_or(|guidance| !guidance.is_finite())
                    || self.cooperating_lock.is_none()
                {
                    return Err(Error::invalid(
                        "Engine requires a resut/resutd sibling pair, model_store, profile, guidance and cooperating_lock",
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
                if workload.model != KLEIN_MODEL
                    || workload.model_revision != KLEIN_REVISION
                    || workload.precision != "bf16"
                    || workload.guidance != Some(1.0)
                    || !matches!(
                        workload.scheduler.as_str(),
                        "flux2_euler" | "provider_default"
                    )
                    || workload.seeds.iter().any(|seed| *seed > i64::MAX as u64)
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
        let cases = (workload.prompts.len() as u64).saturating_mul(workload.seeds.len() as u64);
        let trials_per_instance =
            cases.saturating_mul(u64::from(self.warmups) + u64::from(self.repetitions));
        let resident_count = self
            .providers
            .iter()
            .map(|p| match (p.adapter, p.mode()) {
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
        let n = self.providers.len() as u32;
        let mut next = 1;
        let mut blocks = Vec::new();
        for round in 0..self.rounds.unwrap_or(n) {
            for position in 0..n {
                let provider = &self.providers[((round + position) % n) as usize];
                let cases = || {
                    (0..self.workload.prompts.len()).flat_map(|prompt| {
                        self.workload.seeds.iter().map(move |seed| (prompt, *seed))
                    })
                };
                let mut trials = Vec::new();
                let mut append = |kind, (prompt_index, seed)| {
                    trials.push(TrialSlot {
                        trial_id: next,
                        prompt_index,
                        seed,
                        kind,
                    });
                    next += 1;
                };
                if provider.adapter == AdapterKind::ResutEngine {
                    append(TrialKind::ProcessCold, (0, self.workload.seeds[0]));
                    append(TrialKind::ModelCold, (0, self.workload.seeds[0]));
                } else if provider.mode() == Mode::Resident {
                    append(TrialKind::Cold, (0, self.workload.seeds[0]));
                }
                for _ in 0..self.warmups {
                    for case in cases() {
                        append(TrialKind::Warmup, case);
                    }
                }
                for _ in 0..self.repetitions {
                    for case in cases() {
                        append(TrialKind::Measured, case);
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
    pub(crate) fn engine_settings(&self) -> BTreeMap<String, serde_json::Value> {
        self.request(&TrialSlot {
            trial_id: 0,
            prompt_index: 0,
            seed: self.seeds[0],
            kind: TrialKind::ModelCold,
        })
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
