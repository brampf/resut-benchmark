use crate::cpu::{Load, Processes, TrialTimer};
mod contract;
mod lease;
mod receipts;
pub use contract::parse_unique_json;
pub use lease::MeasurementLease;

use crate::{
    Fault, Mode, Outcome, Phase, PhaseContext, PhaseData, Provider, Status,
    measurement::{GenerationMeasurements, MemoryCounters, Sampler, TrialMemory},
    process::{DIAGNOSTIC_LIMIT, OwnedProcess, Process, executable_processes},
};
use contract::{
    BUILD, CAPABILITIES, DAEMON, ERROR, IPC, REQUEST, RESULT, document, malformed, validate,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    ffi::{CStr, CString, OsString},
    fs::{self, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    time::{Duration, Instant},
};

const COMPONENTS: [&str; 5] = ["text_encoder", "denoiser", "scheduler", "vae", "pixels"];
const MIN_ENGINE_MINOR: u64 = 1;
const MAX_ENGINE_MINOR: u64 = 7;

pub struct StagedModel {
    pub name: &'static str,
    pub family: &'static str,
    pub revision: &'static str,
    pub steps: u32,
    pub scheduler: &'static str,
    minimum_minor: u64,
    weights: [Option<&'static str>; 5],
}

pub const STAGED_MODELS: &[StagedModel] = &[
    StagedModel {
        name: "Qwen/Qwen-Image-2.1-Turbo",
        family: "qwen",
        revision: "fc13ba1986fcb905854dc8de2f52eee395f49b5b",
        steps: 8,
        scheduler: "qwen_image_euler",
        minimum_minor: 5,
        // Turbo historically permits one optional pixels entry without a weight check.
        weights: [Some("bf16"), Some("bf16"), Some("bf16"), Some("bf16"), None],
    },
    StagedModel {
        name: "black-forest-labs/flux-3-image-klein",
        family: "flux-3",
        revision: "3b767ff9b5261d71645e2ec49d87d298d955238d",
        steps: 16,
        scheduler: "flux3_flow_map",
        minimum_minor: 4,
        weights: [
            Some("bf16"),
            Some("bf16"),
            Some("f32"),
            Some("f32"),
            Some("f32"),
        ],
    },
];

pub fn staged_model(model: &str) -> Option<&'static StagedModel> {
    STAGED_MODELS.iter().find(|entry| entry.name == model)
}

pub fn reads_weights_per_job(model: &str) -> bool {
    staged_model(model).is_some()
}

pub const MAX_ENGINE_PNG_BYTES: u64 = 20 * 1024 * 1024;
type Settings = BTreeMap<String, Value>;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DaemonIdentification {
    Tree,
    Census,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EngineModelSource {
    EngineStore,
    HuggingFaceCache,
}

pub struct EngineProvider {
    executable: PathBuf,
    daemon_path: PathBuf,
    model_store: PathBuf,
    hub_cache: PathBuf,
    model_source: EngineModelSource,
    scratch: PathBuf,
    sample_interval: Duration,
    daemon_sha256: String,
    start_attempted: bool,
    lease_in_start_status: bool,
    holder: Option<lease::Holder>,
    measurement_lease: Option<MeasurementLease>,
    starting: Option<Process>,
    daemon_observation: Result<(OwnedProcess, DaemonIdentification), String>,
    existing_daemons: Vec<OwnedProcess>,
    build: Option<Value>,
    workloads: Vec<Settings>,
    trial: Option<(PathBuf, Settings, Option<bool>)>,
    model_reloaded: bool,
    output: Option<Vec<u8>>,
    job_id: Option<String>,
    measurements: Vec<Value>,
    generation: Option<GenerationMeasurements>,
    cli_memory: Option<MemoryCounters>,
    failed_exchange_timing: Option<(Duration, Load)>,
    reaped_cli_cpu: Result<(), String>,
    lifetime: Option<MemoryCounters>,
    stderr: Vec<u8>,
}

impl EngineProvider {
    pub fn new(
        executable: PathBuf,
        daemon_path: PathBuf,
        daemon_sha256: String,
        model_store: Option<PathBuf>,
        scratch: PathBuf,
        sample_interval: Duration,
    ) -> Result<Self, Fault> {
        for root in ["data", "run"] {
            fs::DirBuilder::new()
                .mode(0o700)
                .create(scratch.join(root))?;
        }
        let (model_store, hub_cache, model_source) = match model_store {
            Some(store) => {
                // Prevent a missing conversion from falling back to shared BF16.
                let hub = scratch.join("empty-hub");
                fs::DirBuilder::new().mode(0o700).create(&hub)?;
                (store, hub, EngineModelSource::EngineStore)
            }
            None => {
                let store = scratch.join("model-store");
                fs::DirBuilder::new().mode(0o700).create(&store)?;
                (
                    store,
                    hub_cache(|name| env::var_os(name))?,
                    EngineModelSource::HuggingFaceCache,
                )
            }
        };
        Ok(Self {
            executable,
            daemon_path: daemon_path.canonicalize()?,
            model_store,
            hub_cache,
            model_source,
            scratch,
            sample_interval,
            daemon_sha256,
            start_attempted: false,
            lease_in_start_status: false,
            holder: None,
            measurement_lease: None,
            starting: None,
            daemon_observation: Err("Engine daemon was not identified".into()),
            existing_daemons: Vec::new(),
            build: None,
            workloads: Vec::new(),
            trial: None,
            model_reloaded: false,
            output: None,
            job_id: None,
            measurements: Vec::new(),
            generation: None,
            cli_memory: None,
            failed_exchange_timing: None,
            reaped_cli_cpu: Ok(()),
            lifetime: None,
            stderr: Vec::new(),
        })
    }

    pub fn set_workloads(&mut self, settings: Vec<Settings>) {
        self.workloads = settings;
    }

    pub fn z_image_scheduler(&self) -> Option<&str> {
        self.workloads
            .iter()
            .find(|workload| {
                workload["model"] == crate::Z_IMAGE_MODEL
                    && workload["model_revision"] == crate::Z_IMAGE_REVISION
            })
            .and_then(|workload| workload["scheduler"].as_str())
            .filter(|scheduler| *scheduler != "provider_default")
    }

    /// A study switch can revisit a model that the daemon has evicted.
    pub fn configure_trial(
        &mut self,
        scratch: PathBuf,
        settings: Settings,
        model_cold: Option<bool>,
    ) {
        self.trial = Some((scratch, settings, model_cold));
    }

    pub fn build(&self) -> Option<&Value> {
        self.build.as_ref()
    }

    pub fn model_source(&self) -> EngineModelSource {
        self.model_source
    }

    fn supports_cache(&self) -> bool {
        self.build
            .as_ref()
            .is_some_and(|build| engine_series(build) >= (0, 3))
    }

    pub fn expect_build(&mut self, build: Value) {
        self.build = Some(build);
    }

    pub fn take_model_reloaded(&mut self) -> bool {
        std::mem::take(&mut self.model_reloaded)
    }

    pub fn take_output(&mut self) -> Option<Vec<u8>> {
        self.output.take()
    }

    pub fn take_job_id(&mut self) -> Option<String> {
        self.job_id.take()
    }

    pub fn take_measurements(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.measurements)
    }

    pub fn take_generation(&mut self) -> Option<GenerationMeasurements> {
        self.generation.take()
    }

    pub fn take_cli_memory(&mut self) -> Option<MemoryCounters> {
        self.cli_memory.take()
    }

    pub fn take_lifetime(&mut self) -> Option<MemoryCounters> {
        self.lifetime.take()
    }

    pub fn daemon_identification(&self) -> Option<DaemonIdentification> {
        self.daemon_observation
            .as_ref()
            .ok()
            .map(|(_, method)| *method)
    }

    pub fn unverified_owned(&self) -> Vec<OwnedProcess> {
        self.starting
            .iter()
            .chain(self.holder.iter().map(|holder| &holder.process))
            .flat_map(Process::owned_processes)
            .collect()
    }

    fn spawn(&self, arguments: &[&str], measure: bool) -> Result<Process, Fault> {
        let mut command = Command::new(&self.executable);
        command
            .args(arguments)
            .arg("--json")
            .env("RESUT_DATA_ROOT", self.scratch.join("data"))
            .env("RESUT_RUNTIME_ROOT", self.scratch.join("run"))
            .env("RESUT_MODEL_STORE_ROOT", &self.model_store)
            .env("HF_HUB_CACHE", &self.hub_cache)
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env_remove("RESUT_MEMORY_BUDGET_BYTES")
            .env_remove("RESUT_WAITING_JOBS")
            .env_remove("RESUT_CONNECTIONS");
        Process::spawn(&mut command, false, measure)
    }

    fn retain_stderr(&mut self, process: &mut Process) {
        let bytes = process.take_stderr();
        self.stderr
            .extend_from_slice(&bytes[..bytes.len().min(DIAGNOSTIC_LIMIT - self.stderr.len())]);
    }

    fn exchange(
        &mut self,
        args: &[&str],
        context: PhaseContext<'_>,
        generation: Option<(&mut Sampler, &mut Option<TrialTimer>)>,
    ) -> Result<(ExitStatus, Value), Fault> {
        context.check()?;
        let measure = generation.is_some();
        let mut process = self.spawn(args, measure)?;
        let daemon = self
            .daemon_observation
            .as_ref()
            .ok()
            .map(|(process, _)| *process);
        let (sampler, timer) = match generation {
            Some((sampler, timer)) => (Some(sampler), Some(timer)),
            None => (None, None),
        };
        let reply = process.command_output(context, daemon.zip(sampler));
        if let Some(timer) = timer
            && reply.is_err()
            && let Some(timer) = timer.take()
        {
            self.failed_exchange_timing = Some(timer.finish(|| {
                let mut owned = self.cpu_processes()?;
                owned.extend(process.cpu_processes()?);
                Ok(owned)
            }));
        }
        let cleanup = process.terminate();
        self.retain_stderr(&mut process);
        if measure {
            self.reaped_cli_cpu = if cleanup.is_ok() {
                process.reaped_cpu_complete()
            } else {
                Err("generation CLI teardown left unverified owned processes".into())
            };
            self.cli_memory = process.take_high_water();
        }
        cleanup?;
        let (exit, bytes) = reply?;
        Ok((exit, document(&bytes)?))
    }

    fn response(
        &mut self,
        args: &[&str],
        schema: &jsonschema::Validator,
        context: PhaseContext<'_>,
    ) -> Result<Value, Fault> {
        let (exit, value) = self.exchange(args, context, None)?;
        successful(exit, value, schema)
    }

    fn check_version(&self, build: &Value) -> Result<(), Fault> {
        let series = engine_series(build);
        for model in self
            .workloads
            .iter()
            .filter_map(|workload| staged_model(workload["model"].as_str()?))
        {
            if series < (0, model.minimum_minor) {
                return Err(incompatible(&format!(
                    "{} requires Engine 0.{}.x through 0.{MAX_ENGINE_MINOR}.x",
                    model.name.rsplit('/').next().unwrap_or(model.name),
                    model.minimum_minor,
                )));
            }
        }
        if !((0, MIN_ENGINE_MINOR)..=(0, MAX_ENGINE_MINOR)).contains(&series) {
            return Err(incompatible(&format!(
                "Engine SemVer must be in the 0.{MIN_ENGINE_MINOR}.x through 0.{MAX_ENGINE_MINOR}.x series",
            )));
        }
        Ok(())
    }

    fn capabilities(&mut self, context: PhaseContext<'_>) -> Result<Value, Fault> {
        let (exit, value) = self.exchange(&["capabilities"], context, None)?;
        if exit.success()
            && value["discovery_revision"]
                .as_u64()
                .is_some_and(|rev| rev != 1)
        {
            return Err(incompatible("unsupported Engine discovery revision"));
        }
        let value = successful(exit, value, &CAPABILITIES)?;
        self.check_version(&value["engine"])?;
        if !includes(&value["interfaces"]["cli"], &json!(1)) {
            return Err(incompatible(
                "Engine CLI revision range 1..=1 has no overlap",
            ));
        }
        self.check_epoch(&value["engine"])?;
        Ok(value)
    }

    fn start(&mut self, context: PhaseContext<'_>) -> Result<(), Fault> {
        self.existing_daemons = executable_processes(&self.daemon_path)?;
        self.start_attempted = true;
        let timer = TrialTimer::start(Ok(Vec::new()));
        self.starting = Some(self.spawn(&["start"], true)?);
        let process = self.starting.as_mut().expect("start command");
        let reply = process.command_output(context, None);
        let memory = process.take_high_water();
        let reply = reply.and_then(|(exit, bytes)| {
            let value = successful(exit, document(&bytes)?, &DAEMON)?;
            self.check_epoch(&value["engine"])?;
            if value["state"] != "ready" {
                return Err(malformed("Engine start did not report ready"));
            }
            self.lease_in_start_status = value.get("measurement_lease").is_some();
            Ok(())
        });
        let mut identification = Ok(());
        let (wall_time, other_cpu_percent) = timer.finish(|| {
            if reply.is_ok() {
                identification = self.identify_daemon();
            }
            if identification.is_err() {
                return Err("owned Engine daemon identification failed".into());
            }
            self.cpu_processes()
        });
        self.generation = Some(GenerationMeasurements {
            wall_time,
            other_cpu_percent,
            memory: TrialMemory::HighWater(memory.unwrap_or_else(|| {
                MemoryCounters::unavailable("start CLI resource usage was not obtained")
            })),
        });
        reply?;
        identification
    }

    fn cpu_processes(&self) -> Processes {
        let (daemon, _) = self
            .daemon_observation
            .as_ref()
            .map_err(|_| "owned Engine daemon identity unavailable")?;
        let mut owned = vec![*daemon];
        for process in self
            .starting
            .iter()
            .chain(self.holder.iter().map(|holder| &holder.process))
        {
            owned.extend(process.cpu_processes()?);
        }
        Ok(owned)
    }

    fn identify_daemon(&mut self) -> Result<(), Fault> {
        let tree_daemon = self
            .starting
            .as_mut()
            .expect("start command")
            .observe_owned()?
            .into_iter()
            .find(|process| process.executable_is(&self.daemon_path));
        self.daemon_observation = if let Some(process) = tree_daemon {
            Ok((process, DaemonIdentification::Tree))
        } else {
            // A census match is for observation only. The start CLI's tree
            // remains the only source of identities eligible for signals.
            match self.new_daemon_processes() {
                Ok(processes) => match processes.as_slice() {
                    [process] => Ok((*process, DaemonIdentification::Census)),
                    _ => Err(format!(
                        "Engine daemon census found {} new identities for the pinned executable; expected exactly one",
                        processes.len()
                    )),
                },
                Err(error) => Err(format!("Engine daemon census failed: {error}")),
            }
        };
        Ok(())
    }

    fn new_daemon_processes(&self) -> io::Result<Vec<OwnedProcess>> {
        let mut processes = executable_processes(&self.daemon_path)?;
        processes.retain(|process| !self.existing_daemons.contains(process));
        Ok(processes)
    }

    fn check_epoch(&self, identity: &Value) -> Result<(), Fault> {
        for key in [
            "git_commit",
            "dirty",
            "variant",
            "engine_version",
            "profile",
            "features",
        ] {
            if self
                .build
                .as_ref()
                .is_some_and(|build| build[key] != identity[key])
            {
                return Err(incompatible(
                    "running daemon reports a different build identity",
                ));
            }
        }
        if identity["binary_sha256"] != self.daemon_sha256 {
            return Err(incompatible(
                "running daemon digest differs from the pinned resutd",
            ));
        }
        Ok(())
    }

    fn model_inventory(&mut self, context: PhaseContext<'_>) -> Result<Value, Fault> {
        let value = self.response(&["model", "list"], &IPC, context)?;
        if value["reply"]["kind"] != "models" {
            return Err(malformed("model list returned a different reply kind"));
        }
        Ok(value)
    }

    fn confirm_model(
        &self,
        inventory: &Value,
        requested: &Settings,
        cold: Option<bool>,
    ) -> Result<bool, Fault> {
        let model = array(&inventory["reply"]["models"])
            .iter()
            .find(|model| {
                model["model"] == requested["model"]
                    && model["revision"] == requested["model_revision"]
            })
            .ok_or_else(|| {
                Fault::new(
                    Status::Unsupported,
                    "requested model revision absent from model list",
                )
            })?;
        let mut state = &model["state"];
        if self.supports_cache() {
            let precision = array(&model["installed_precisions"])
                .iter()
                .find(|row| {
                    row["precision"] == requested["precision"]
                        && row["profile"] == requested["profile"]
                })
                .ok_or_else(|| {
                    let remedy = match self.model_source {
                        EngineModelSource::EngineStore => {
                            "; provide the pinned BF16 conversion in the store selected by settings.model_store"
                        }
                        EngineModelSource::HuggingFaceCache => "",
                    };
                    Fault::new(
                        Status::Unsupported,
                        format!(
                            "Engine precision unavailable in model list (model state {}){remedy}",
                            model["state"]
                        ),
                    )
                })?;
            state = &precision["state"];
            let expected_source = match self.model_source {
                EngineModelSource::EngineStore => "engine_store",
                EngineModelSource::HuggingFaceCache => "hugging_face_cache",
            };
            if precision["source"] != expected_source
                && !(precision["source"].is_null()
                    && self.model_source == EngineModelSource::EngineStore)
            {
                return Err(Fault::new(
                    Status::Unsupported,
                    format!(
                        "Engine model list did not confirm {expected_source} for the requested precision"
                    ),
                ));
            }
        }
        let expected = match cold {
            Some(true) => &["available"][..],
            Some(false) => &["resident"][..],
            None => &["available", "resident"][..],
        };
        if !state
            .as_str()
            .is_some_and(|state| expected.contains(&state))
        {
            let subject = if requested["model"]
                .as_str()
                .is_some_and(reads_weights_per_job)
            {
                "model handle"
            } else {
                "model"
            };
            return Err(Fault::new(
                Status::Unsupported,
                format!("expected Engine {subject} state {expected:?}, got {state}"),
            ));
        }
        Ok(cold.is_none() && state == "available")
    }

    fn generate(&mut self, context: PhaseContext<'_>) -> Result<PhaseData, Fault> {
        self.check_measurement_lease()?;
        let (scratch, requested, model_cold) = self
            .trial
            .take()
            .ok_or_else(|| malformed("missing trial configuration"))?;
        let inventory = self.model_inventory(context)?;
        self.model_reloaded = self.confirm_model(&inventory, &requested, model_cold)?;
        let staged = requested["model"].as_str().and_then(staged_model);
        let expected_handle_hit = model_cold.filter(|_| staged.is_some()).map(|first| !first);
        let request = generation_request(&requested)?;
        let file = scratch.join("request.json");
        fs::write(
            &file,
            serde_json::to_vec(&request).expect("serializable request"),
        )?;
        let mut sampler = Sampler::new(self.sample_interval);
        self.reaped_cli_cpu = Ok(());
        let mut timer = Some(TrialTimer::start(self.cpu_processes()));
        let result = self.exchange(
            &[
                "generate",
                "--request",
                file.to_str()
                    .ok_or_else(|| malformed("request path must be UTF-8"))?,
            ],
            context,
            Some((&mut sampler, &mut timer)),
        );
        let result = match result {
            Ok((exit, value)) => {
                self.collect_result(exit, value, context, staged, expected_handle_hit)
            }
            Err(error) => Err(error),
        };
        let (wall_time, other_cpu_percent) =
            self.failed_exchange_timing.take().unwrap_or_else(|| {
                timer.expect("generation timer").finish(|| {
                    self.reaped_cli_cpu.clone()?;
                    self.cpu_processes()
                })
            });
        let mut samples = sampler.finish();
        if let Err(reason) = &self.daemon_observation {
            samples.peaks = MemoryCounters::unavailable(reason);
        }
        self.generation = Some(GenerationMeasurements {
            wall_time,
            other_cpu_percent,
            memory: TrialMemory::Sampled(samples),
        });
        result
    }

    fn collect_result(
        &mut self,
        exit: ExitStatus,
        value: Value,
        context: PhaseContext<'_>,
        staged: Option<&StagedModel>,
        expected_handle_hit: Option<bool>,
    ) -> Result<PhaseData, Fault> {
        if !exit.success() && value.get("result_revision").is_none() {
            return Err(command_error(exit, &value));
        }
        if value["result_revision"]
            .as_u64()
            .is_some_and(|rev| rev != 1)
        {
            return Err(incompatible(
                "unsupported Engine generation result revision",
            ));
        }
        validate(&RESULT, &value)?;
        self.check_epoch(&value["engine"])?;
        self.job_id = value["job_id"].as_str().map(str::to_owned);
        let outcome = &value["outcome"];
        if outcome["state"] != "succeeded" {
            if exit.success() {
                return Err(malformed(
                    "Engine reported failed generation with successful exit",
                ));
            }
            return Err(command_error(exit, &outcome["error"]));
        }
        if !exit.success() {
            return Err(malformed(
                "Engine returned a successful result with nonzero exit",
            ));
        }

        let [artifact] = array(&outcome["outputs"]) else {
            return Err(malformed("Engine must return one PNG artifact"));
        };
        let id = artifact["id"].as_str().expect("validated artifact ID");
        let inspection = self.response(&["artifact", "inspect", id], &IPC, context)?;
        if inspection["reply"]["kind"] != "artifact" || inspection["reply"]["artifact"] != *artifact
        {
            return Err(malformed(
                "artifact inspect differs from the terminal result",
            ));
        }
        let reported = &outcome["effective_settings"];
        if ["width", "height"]
            .into_iter()
            .any(|axis| artifact["image"][axis].as_f64() != reported[axis].as_f64())
        {
            return Err(malformed(
                "artifact dimensions differ from effective settings",
            ));
        }
        let bytes = verify_png(&self.scratch, artifact)?;
        let count = bytes.len();
        // A staged job may reuse the verified handle, but it reads weights every time.
        // Keep the observations even if a reported hit contradicts the scheduled phase.
        let reads_per_job = staged.is_some();
        let measurements = array(&outcome["measurements"]);
        self.measurements = measurements
            .iter()
            .filter(
                |value| match (value["metric"].as_str(), value["unit"].as_str()) {
                    (Some("stage_duration_ns"), Some("nanoseconds"))
                    | (Some("model_cache_hit"), Some("count")) => reads_per_job,
                    (Some("mlx_model_load_peak_bytes" | "estimated_peak_bytes"), Some("bytes")) => {
                        !reads_per_job
                    }
                    (
                        Some("mlx_peak_bytes" | "mlx_active_bytes" | "mlx_cache_bytes"),
                        Some("bytes"),
                    ) => true,
                    _ => false,
                },
            )
            .cloned()
            .collect();
        if let Some(expected) = expected_handle_hit.map(u8::from)
            && measurements
                .iter()
                .filter(|value| value["metric"] == "model_cache_hit")
                .any(|value| {
                    value["unit"] != "count"
                        || value["observation"]["availability"] != "measured"
                        || value["observation"]["value"].as_f64() != Some(f64::from(expected))
                })
        {
            return Err(malformed(format!(
                "Engine model_cache_hit contradicts the scheduled job phase (expected {expected})"
            )));
        }

        self.output = Some(bytes);
        let effective = effective_settings(reported, staged);
        Ok(PhaseData::TrialSettings {
            bytes: count,
            effective,
        })
    }

    fn shutdown(&mut self, context: PhaseContext<'_>) -> Result<(), Fault> {
        // A held measurement lease defers even the owning harness's stop request.
        let release = self.release_measurement_lease();
        self.stop_daemon(context).and(release)
    }

    fn stop_daemon(&mut self, context: PhaseContext<'_>) -> Result<(), Fault> {
        if !self.start_attempted {
            return Ok(());
        }
        self.lifetime = Some(match &self.daemon_observation {
            Ok((process, _)) => process
                .lifetime_memory()
                .unwrap_or_else(|error| MemoryCounters::unavailable(&error.to_string())),
            Err(reason) => MemoryCounters::unavailable(reason),
        });
        let reply = self.response(&["stop"], &DAEMON, context);
        let stopped = reply.and_then(|value| {
            if value["state"] == "stopped" {
                Ok(())
            } else {
                Err(malformed("Engine stop did not report stopped"))
            }
        });
        let mut process = self.starting.take();
        let terminated = process.as_mut().map_or(Ok(()), |process| {
            let result = process.terminate();
            self.retain_stderr(process);
            result
        });
        let remaining = self.new_daemon_processes();
        if terminated.is_err()
            || !matches!(&remaining, Ok(pids) if pids.is_empty())
            || stopped.is_err()
        {
            self.starting = process;
            return Err(Fault::new(
                Status::Compromised,
                format!(
                    "Engine termination unverified: stop={stopped:?}, owned tree={terminated:?}, new executable identities={remaining:?}"
                ),
            ));
        }
        self.start_attempted = false;
        Ok(())
    }
}

impl Provider for EngineProvider {
    fn phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        context.check()?;
        let data = match phase {
            Phase::Discover => {
                let build = self.response(&["--version"], &BUILD, context)?;
                self.check_version(&build)?;
                self.build = Some(build.clone());
                if self.model_source == EngineModelSource::HuggingFaceCache
                    && !self.supports_cache()
                {
                    return Err(incompatible(
                        "Engine versions older than 0.3 require settings.model_store; Hugging Face cache generation requires Engine 0.3 or later",
                    ));
                }
                PhaseData::Discovery {
                    build_id: build["git_commit"]
                        .as_str()
                        .expect("validated commit")
                        .into(),
                    mode: Mode::Resident,
                }
            }
            Phase::Capabilities => {
                let value = self.capabilities(context)?;
                for requested in &mut self.workloads {
                    check_workload(&value, requested, self.model_source)?;
                }
                PhaseData::Capabilities { generate: true }
            }
            Phase::Start => {
                self.start(context)?;
                PhaseData::Done
            }
            Phase::Generate => {
                let generated = self.generate(context);
                let lease = self.check_measurement_lease();
                lease.and(generated)?
            }
            Phase::Stop => {
                self.shutdown(context)?;
                PhaseData::Done
            }
            Phase::VerifyTermination => {
                if self.start_attempted {
                    return Err(Fault::new(
                        Status::Compromised,
                        "Engine daemon termination has not been verified",
                    ));
                }
                PhaseData::Done
            }
            Phase::Preflight => {
                let inventory = self
                    .supports_cache()
                    .then(|| self.model_inventory(context))
                    .transpose()?;
                for workload in &self.workloads {
                    generation_request(workload)?;
                    if let Some(inventory) = &inventory {
                        self.confirm_model(inventory, workload, None)?;
                    }
                }
                PhaseData::Done
            }
            Phase::Collect => PhaseData::Done,
            Phase::Load | Phase::Warmup | Phase::Unload => {
                return Ok(Outcome::NotApplicable(
                    "generation drives Engine residency".into(),
                ));
            }
        };
        context.check()?;
        Ok(Outcome::Supported(data))
    }

    fn cleanup(&mut self) -> Result<(), Fault> {
        self.shutdown(PhaseContext {
            deadline: Instant::now() + Duration::from_secs(2),
            cancelled: &|| false,
        })
    }

    fn take_stderr(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.stderr)
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn includes(values: &Value, value: &Value) -> bool {
    array(values).contains(value)
}

fn incompatible(detail: &str) -> Fault {
    Fault::new(Status::IncompatibleVersion, detail)
}

fn hub_cache(get: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, Fault> {
    let path = |name| {
        get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    path("HF_HUB_CACHE")
        .or_else(|| path("HF_HOME").map(|home| home.join("hub")))
        .or_else(|| path("HOME").map(|home| home.join(".cache/huggingface/hub")))
        .ok_or_else(|| {
            Fault::new(
                Status::IoFailure,
                "set HF_HUB_CACHE or HF_HOME to locate the Hugging Face cache",
            )
        })
}

#[cfg(test)]
#[test]
fn hub_cache_uses_the_engine_environment_order() {
    let resolve = |hub, hf_home| {
        hub_cache(|name| {
            match name {
                "HF_HUB_CACHE" => hub,
                "HF_HOME" => hf_home,
                "HOME" => Some("user-root"),
                _ => None,
            }
            .map(OsString::from)
        })
        .unwrap()
    };
    assert_eq!(
        resolve(Some("shared-hub"), Some("hf-root")),
        Path::new("shared-hub")
    );
    assert_eq!(resolve(Some(""), Some("hf-root")), Path::new("hf-root/hub"));
    assert_eq!(
        resolve(None, None),
        Path::new("user-root/.cache/huggingface/hub")
    );
}

fn engine_series(build: &Value) -> (u64, u64) {
    let version = build["engine_version"]
        .as_str()
        .expect("validated Engine version");
    let parse_series = || {
        let (major, version) = version.split_once('.')?;
        let (minor, _) = version.split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    };
    parse_series().unwrap_or_default()
}

fn successful(
    exit: ExitStatus,
    value: Value,
    schema: &jsonschema::Validator,
) -> Result<Value, Fault> {
    if !exit.success() {
        return Err(command_error(exit, &value));
    }
    validate(schema, &value)?;
    Ok(value)
}

fn command_error(exit: ExitStatus, error: &Value) -> Fault {
    if let Err(fault) = validate(&ERROR, error) {
        return fault;
    }
    let code = error["code"].as_str().expect("validated error code");
    let (expected, status) = match code {
        "unsupported_field" | "unsupported_capability" => (3, Status::Unsupported),
        "incompatible_version" => (3, Status::IncompatibleVersion),
        "resource_refused" => (7, Status::ResourceRefused),
        "invalid_input" | "unsafe_path" => (2, Status::ExitFailure),
        "unavailable" | "not_found" | "permission_denied" => (4, Status::ExitFailure),
        "deadline_exceeded" => (5, Status::DeadlineExceeded),
        "execution_failed" | "integrity_failed" => (5, Status::ExitFailure),
        "cancelled" | "interrupted" => (6, Status::ExitFailure),
        "queue_full" | "size_limit_exceeded" => (7, Status::ExitFailure),
        _ => return malformed("unknown Engine error code"),
    };
    if exit.code() != Some(expected) {
        return malformed(format!(
            "Engine exit status disagrees with error code {code}"
        ));
    }
    Fault::new(
        status,
        format!("{code}: {}", error["message"].as_str().unwrap_or_default()),
    )
}

fn check_workload(
    capabilities: &Value,
    requested: &mut Settings,
    model_source: EngineModelSource,
) -> Result<(), Fault> {
    let unsupported = |field| {
        Fault::new(
            Status::Unsupported,
            format!("Engine capabilities do not accept {field}"),
        )
    };
    let model = array(&capabilities["models"])
        .iter()
        .find(|model| {
            model["model"] == requested["model"] && model["revision"] == requested["model_revision"]
        })
        .ok_or_else(|| unsupported("model revision"))?;
    if model_source == EngineModelSource::HuggingFaceCache {
        let detail = match model["state"].as_str() {
            Some("absent") => Some("no pinned snapshot found in the Hugging Face cache"),
            Some("error") => {
                Some("the pinned Hugging Face snapshot is incomplete or could not be verified")
            }
            _ => None,
        };
        if let Some(detail) = detail {
            return Err(Fault::new(Status::Unsupported, detail));
        }
    }
    if requested["model"] == crate::Z_IMAGE_MODEL && requested["scheduler"] == "provider_default" {
        let [scheduler] = array(&model["schedulers"]) else {
            return Err(unsupported("an unambiguous Z-Image scheduler"));
        };
        requested.insert("scheduler".into(), scheduler.clone());
    }
    if model["max_image_area"].as_f64().is_some_and(|limit| {
        let dimension = |name| requested[name].as_f64().expect("validated dimension");
        dimension("width") * dimension("height") > limit
    }) {
        return Err(unsupported("image area"));
    }
    // Modern inventories report readiness and profile for each precision.
    // Legacy capabilities advertise them as separate arrays.
    if model["installed_precisions"].is_null() {
        for (field, advertised) in [("profile", "profiles"), ("precision", "precision")] {
            if !includes(&model[advertised], &requested[field]) {
                return Err(unsupported(field));
            }
        }
    }
    for (field, advertised, value) in [
        ("task", "tasks", json!("text_to_image")),
        ("scheduler", "schedulers", requested["scheduler"].clone()),
    ] {
        if !includes(&model[advertised], &value) {
            return Err(unsupported(field));
        }
    }
    for field in ["width", "height", "steps", "guidance"] {
        let Some(setting) = requested.get(field) else {
            continue;
        };
        let limit = &model[field];
        let value = setting.as_f64().expect("validated workload setting");
        if !limit["min"]
            .as_f64()
            .zip(limit["max"].as_f64())
            .is_some_and(|(min, max)| (min..=max).contains(&value))
            || limit["multiple_of"].as_u64().is_some_and(|multiple| {
                !requested[field]
                    .as_u64()
                    .expect("validated dimension")
                    .is_multiple_of(multiple)
            })
        {
            return Err(unsupported(field));
        }
    }
    Ok(())
}

fn generation_request(settings: &Settings) -> Result<Value, Fault> {
    let mut value = json!({
        "request_revision": 1, "task": "text_to_image",
        "model": settings["model"], "revision": settings["model_revision"],
        "width": settings["width"], "height": settings["height"],
        "seed": format!("{:016x}", settings["seed"].as_u64().expect("unsigned seed")),
        "prompt": settings["prompt"], "profile": settings["profile"],
        "parameters": {
            "steps": settings["steps"],
            "scheduler": settings["scheduler"], "precision": settings["precision"],
        }
    });
    if let Some(guidance) = settings.get("guidance") {
        value["parameters"]["guidance"] = guidance.clone();
    }
    validate(&REQUEST, &value)?;
    Ok(value)
}

fn effective_settings(report: &Value, staged: Option<&StagedModel>) -> Settings {
    let mut effective = Settings::new();
    for field in ["model", "profile", "scheduler"] {
        effective.insert(field.into(), report[field].clone());
    }
    // The schema bounds these mathematical integers to the exact f64 range,
    // including equivalent JSON representations such as 512.0.
    for field in ["width", "height", "steps"] {
        let value = report[field].as_f64().expect("validated positive integer") as u64;
        effective.insert(field.into(), json!(value));
    }
    effective.insert("model_revision".into(), report["revision"].clone());
    let seed = report["seed"]
        .as_str()
        .and_then(|value| u64::from_str_radix(value, 16).ok());
    effective.insert("seed".into(), json!(seed));
    let guidance = report["guidance"].as_f64();
    if staged.is_none() || guidance != Some(0.0) {
        effective.insert("guidance".into(), json!(guidance));
    }
    let precision = &report["precision"];
    let weights = if let Some(model) = staged {
        let mut unseen = COMPONENTS.map(Some);
        let mut expected = model.weights;
        let known_components = array(precision).iter().all(|entry| {
            let Some(index) = unseen
                .iter()
                .position(|component| component.is_some_and(|name| entry["component"] == name))
            else {
                return false;
            };
            unseen[index] = None;
            expected[index]
                .take()
                .is_none_or(|weight| entry["weights"] == weight)
        });
        if known_components && expected.iter().all(Option::is_none) {
            json!("bf16")
        } else {
            precision.clone()
        }
    } else {
        uniform_weights(precision).clone()
    };
    effective.insert("precision".into(), weights);
    effective.insert("reported".into(), report.clone());
    effective
}

fn uniform_weights(precision: &Value) -> &Value {
    match array(precision) {
        [first, rest @ ..]
            if rest
                .iter()
                .all(|entry| entry["weights"] == first["weights"]) =>
        {
            &first["weights"]
        }
        _ => precision,
    }
}

fn verify_png(directory: &Path, artifact: &Value) -> Result<Vec<u8>, Fault> {
    let size = artifact["size_bytes"]
        .as_u64()
        .ok_or_else(|| malformed("invalid PNG byte count"))?;
    if artifact["media_type"] != "image/png" || size > MAX_ENGINE_PNG_BYTES {
        return Err(malformed("Engine artifact is not a supported PNG"));
    }
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(directory)?;
    let directory_flags = libc::O_RDONLY | libc::O_DIRECTORY;
    let data = open_child(&dir, c"data", directory_flags)?;
    let objects = open_child(&data, c"objects", directory_flags)?;
    let name = CString::new(format!(
        "{}.png",
        artifact["id"].as_str().expect("validated ID")
    ))
    .expect("artifact schema excludes NUL");
    let file = open_child(&objects, &name, libc::O_RDONLY | libc::O_NONBLOCK)?;
    if !file.metadata()?.is_file() {
        return Err(malformed("Engine PNG is not a regular file"));
    }
    let mut bytes = Vec::new();
    file.take(size + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size
        || hex_digest(&bytes) != artifact["sha256"].as_str().unwrap_or_default()
    {
        return Err(malformed(
            "Engine PNG length or SHA-256 differs from its descriptor",
        ));
    }
    let dimension = |field: &str| {
        artifact["image"][field]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| malformed("invalid PNG dimension"))
    };
    crate::png::decode(&bytes, dimension("width")?, dimension("height")?)?;
    Ok(bytes)
}

fn open_child(dir: &fs::File, name: &CStr, flags: i32) -> std::io::Result<fs::File> {
    // SAFETY: callers supply a single basename and a live directory handle.
    // No create flag is passed. A successful descriptor is owned by File.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { fs::File::from_raw_fd(fd) })
}

#[test]
fn swift_flux3_split_products_preserve_reported_arithmetic_and_weight_precision() {
    let model = staged_model("black-forest-labs/flux-3-image-klein").unwrap();
    let precision: Vec<_> = COMPONENTS.into_iter().zip(["bf16", "bf16", "f32", "f32", "f32"])
        .map(|(component, weights)| json!({
            "component": component, "weights": weights, "arithmetic": "f32", "accumulator": "f32"
        })).collect();
    let reported = json!({
        "model": model.name, "revision": model.revision, "profile": "reference",
        "width": 1536, "height": 1536, "steps": 16, "seed": "000000000000002a",
        "scheduler": "flux3_flow_map", "guidance": 0.0, "precision": precision,
        "hardware_path": "apple_metal_mpsgraph", "optimizations": {"split_bf16_products": true}
    });
    let settings = effective_settings(&reported, Some(model));
    assert_eq!(settings["precision"], "bf16");
    assert_eq!(settings["reported"], reported);
}
