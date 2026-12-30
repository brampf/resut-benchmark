use crate::cpu::TrialTimer;
use crate::{
    Fault, GenerationMeasurements, MemoryCounters, Mode, Outcome, OwnedProcess, Phase,
    PhaseContext, PhaseData, Provider, Status, TrialMemory,
    klein_pins::{self, ENTRY_POINT, INVENTORY, MODEL, REVISION, digest, pin_fault},
    process::{DIAGNOSTIC_LIMIT, Process},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

pub use crate::klein_pins::{
    MODEL as KLEIN_MODEL, REVISION as KLEIN_REVISION, Z_IMAGE_MODEL, Z_IMAGE_REVISION,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalModel {
    Klein,
    ZImage,
}

impl ExternalModel {
    fn pin(self) -> (&'static str, &'static str) {
        match self {
            Self::Klein => (MODEL, REVISION),
            Self::ZImage => (Z_IMAGE_MODEL, Z_IMAGE_REVISION),
        }
    }

    fn base_model(self) -> &'static str {
        match self {
            Self::Klein => "flux2-klein-4b",
            Self::ZImage => "z-image-turbo",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KleinKind {
    Mflux,
    Diffusers,
}

impl KleinKind {
    pub fn package(self) -> &'static str {
        match self {
            Self::Mflux => "mflux",
            Self::Diffusers => "diffusers",
        }
    }

    pub fn version(self) -> &'static str {
        match self {
            Self::Mflux => "0.24.0",
            Self::Diffusers => "0.43.0",
        }
    }

    pub fn scheduler(self) -> &'static str {
        match self {
            Self::Mflux => "provider_default",
            Self::Diffusers => "FlowMatchEulerDiscreteScheduler",
        }
    }
}

pub struct KleinPaths {
    pub python: PathBuf,
    pub entry_point: PathBuf,
    pub mflux_cli: Option<PathBuf>,
    pub snapshot: PathBuf,
}

#[derive(Clone, Debug)]
pub struct KleinPins {
    pub python: String,
    pub entry_point: String,
    pub mflux_cli: Option<String>,
    pub freeze: String,
    pub inventory: &'static str,
}

impl KleinPins {
    pub fn published(kind: KleinKind, model: ExternalModel) -> Self {
        let (entry_point, mflux_cli, inventory) = match model {
            ExternalModel::Klein => (digest(ENTRY_POINT), klein_pins::MFLUX_SHA256, INVENTORY),
            ExternalModel::ZImage => (
                klein_pins::Z_IMAGE_ENTRY_SHA256.into(),
                klein_pins::Z_IMAGE_MFLUX_SHA256,
                klein_pins::Z_IMAGE_INVENTORY,
            ),
        };
        Self {
            python: klein_pins::PYTHON_SHA256.into(),
            entry_point,
            mflux_cli: (kind == KleinKind::Mflux).then(|| mflux_cli.into()),
            freeze: match kind {
                KleinKind::Mflux => klein_pins::MFLUX_FREEZE,
                KleinKind::Diffusers => klein_pins::DIFFUSERS_FREEZE,
            }
            .into(),
            inventory,
        }
    }

    pub fn identity(&self) -> Value {
        json!({
            "python_sha256": self.python,
            "entry_point_sha256": self.entry_point,
            "mflux_cli_sha256": self.mflux_cli,
            "freeze_sha256": self.freeze,
            "snapshot_inventory_sha256": digest(self.inventory.as_bytes()),
        })
    }

    pub fn verify_files(&self, paths: &KleinPaths, context: PhaseContext<'_>) -> Result<(), Fault> {
        let verify = |path: &Path, label, expected: &str| {
            if klein_pins::file_digest(path, label, context)? != expected {
                return Err(pin_fault(label, path, "SHA-256 differs from the pin"));
            }
            Ok(())
        };
        verify(&paths.python, "venv Python interpreter", &self.python)?;
        verify(
            &paths.entry_point,
            "benchmark Python entry point",
            &self.entry_point,
        )?;
        if let Some((path, expected)) = paths.mflux_cli.as_ref().zip(self.mflux_cli.as_deref()) {
            verify(path, "MFLUX CLI entry point", expected)?;
        }
        Ok(())
    }

    pub fn verify_snapshot(
        &self,
        path: &Path,
        model: ExternalModel,
        context: PhaseContext<'_>,
    ) -> Result<(), Fault> {
        let (repository, revision) = model.pin();
        klein_pins::snapshot(path, self.inventory, repository, revision, context)
    }
}

pub struct KleinProvider {
    kind: KleinKind,
    model: ExternalModel,
    paths: KleinPaths,
    pins: KleinPins,
    block_scratch: PathBuf,
    scratch: PathBuf,
    requested: BTreeMap<String, Value>,
    process: Option<Process>,
    stderr: Vec<u8>,
    output: Option<Vec<u8>>,
    measurement: Option<GenerationMeasurements>,
}

impl KleinProvider {
    pub fn new(
        kind: KleinKind,
        model: ExternalModel,
        paths: KleinPaths,
        pins: KleinPins,
        scratch: PathBuf,
    ) -> Self {
        Self {
            kind,
            model,
            paths,
            pins,
            block_scratch: scratch.clone(),
            scratch,
            requested: BTreeMap::new(),
            process: None,
            stderr: Vec::new(),
            output: None,
            measurement: None,
        }
    }

    pub fn configure_trial(&mut self, scratch: PathBuf, requested: BTreeMap<String, Value>) {
        self.scratch = scratch;
        self.requested = requested;
    }

    pub fn model(&self) -> ExternalModel {
        self.model
    }

    pub fn take_output(&mut self) -> Option<Vec<u8>> {
        self.output.take()
    }

    pub fn take_measurement(&mut self) -> Option<GenerationMeasurements> {
        self.measurement.take()
    }

    pub fn unverified_owned(&self) -> Vec<OwnedProcess> {
        self.process
            .iter()
            .flat_map(Process::owned_processes)
            .collect()
    }

    fn python(&self, scratch: &Path) -> Result<Command, Fault> {
        let mut command = Command::new(&self.paths.python);
        command
            .args(["-I", "-B"])
            .current_dir(scratch)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env("HF_HUB_DISABLE_TELEMETRY", "1")
            .env("HF_HUB_DISABLE_IMPLICIT_TOKEN", "1")
            .env("PYTORCH_ENABLE_MPS_FALLBACK", "0");
        for (variable, name) in [
            ("HOME", "home"),
            ("CFFIXED_USER_HOME", "home"),
            ("TMPDIR", "tmp"),
            ("HF_HOME", "hub"),
            ("XDG_CACHE_HOME", "xdg"),
            ("MFLUX_CACHE_DIR", "mflux"),
            ("MPLCONFIGDIR", "matplotlib"),
            ("TORCH_HOME", "torch"),
        ] {
            let path = scratch.join(name);
            fs::create_dir_all(&path)?;
            command.env(variable, path);
        }
        Ok(command)
    }

    fn finish_process(&mut self) -> Result<Result<(), String>, Fault> {
        let Some(process) = &mut self.process else {
            return Ok(Ok(()));
        };
        let result = process.terminate();
        let bytes = process.take_stderr();
        self.stderr
            .extend_from_slice(&bytes[..bytes.len().min(DIAGNOSTIC_LIMIT - self.stderr.len())]);
        result?;
        let reaped_cpu = process.reaped_cpu_complete();
        self.process = None;
        Ok(reaped_cpu)
    }

    fn invoke(
        &mut self,
        command: &mut Command,
        timer: &mut Option<TrialTimer>,
        context: PhaseContext<'_>,
    ) -> Result<(Vec<u8>, Result<(), String>), Fault> {
        context.check()?;
        if self.process.is_some() {
            return Err(Fault::new(
                Status::Compromised,
                "previous provider invocation has unverified termination",
            ));
        }
        let process = self
            .process
            .insert(Process::spawn(command, false, timer.is_some())?);
        let reply = process.command_output(context, None);
        let memory = process.take_high_water();
        let reply = reply.and_then(|(exit, bytes)| {
            if !exit.success() {
                return Err(Fault::new(
                    Status::ExitFailure,
                    format!("{} returned {exit}", self.kind.package()),
                ));
            }
            Ok(bytes)
        });
        if timer.is_some() {
            let (wall_time, other_cpu_percent) = if reply.is_err() {
                timer
                    .take()
                    .expect("invocation timer")
                    .finish(|| process.cpu_processes())
            } else {
                (
                    Duration::ZERO,
                    Err("invocation verification did not finish".into()),
                )
            };
            self.measurement = Some(GenerationMeasurements {
                wall_time,
                other_cpu_percent,
                memory: TrialMemory::HighWater(memory.unwrap_or_else(|| {
                    MemoryCounters::unavailable("invocation resource usage was not obtained")
                })),
            });
        }
        let cleanup = self.finish_process();
        if cleanup.is_err()
            && let Some(timer) = timer.take()
        {
            let (wall_time, other_cpu_percent) =
                timer.finish(|| Err("provider teardown left unverified owned processes".into()));
            let measurement = self.measurement.as_mut().expect("collected invocation");
            measurement.wall_time = wall_time;
            measurement.other_cpu_percent = other_cpu_percent;
        }
        let reaped_cpu = cleanup?;
        Ok((reply?, reaped_cpu))
    }

    fn attest(&mut self, context: PhaseContext<'_>) -> Result<(), Fault> {
        self.pins.verify_files(&self.paths, context)?;
        let mut command = self.python(&self.block_scratch)?;
        command.arg(&self.paths.entry_point).arg("inventory");
        let (freeze, _) = self
            .invoke(&mut command, &mut None, context)
            .map_err(|fault| {
                if fault.status == Status::ExitFailure {
                    pin_fault("venv inventory", &self.paths.python, fault.detail)
                } else {
                    fault
                }
            })?;
        let expected = format!("{}=={}", self.kind.package(), self.kind.version());
        if !std::str::from_utf8(&freeze).is_ok_and(|text| text.lines().any(|line| line == expected))
        {
            return Err(pin_fault(
                "provider version",
                &self.paths.python,
                format!("expected {expected}"),
            ));
        }
        if digest(&freeze) != self.pins.freeze {
            return Err(pin_fault(
                "venv freeze",
                &self.paths.python,
                "SHA-256 differs from the G2 freeze",
            ));
        }
        self.pins.verify_files(&self.paths, context)
    }

    fn generate(&mut self, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        let mut command = self.python(&self.scratch)?;
        let image = self.scratch.join("image.png");
        match self.kind {
            KleinKind::Mflux => {
                command
                    .arg(self.paths.mflux_cli.as_ref().expect("MFLUX CLI path"))
                    .arg("--model")
                    .arg(&self.paths.snapshot)
                    .args(["--base-model", self.model.base_model(), "--metadata"]);
            }
            KleinKind::Diffusers => {
                command
                    .arg(&self.paths.entry_point)
                    .arg("generate")
                    .arg("--snapshot")
                    .arg(&self.paths.snapshot)
                    .arg("--guidance")
                    .arg(self.requested["guidance"].to_string());
            }
        }
        command.arg("--output").arg(&image);
        for (key, option) in [
            ("prompt", "--prompt"),
            ("width", "--width"),
            ("height", "--height"),
            ("steps", "--steps"),
            ("seed", "--seed"),
        ] {
            let value = &self.requested[key];
            command.arg(option).arg(
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned),
            );
        }
        let mut timer = Some(TrialTimer::start(Ok(Vec::new())));
        let (stdout, reaped_cpu) = self.invoke(&mut command, &mut timer, context)?;
        let verified = (|| {
            let effective = match self.kind {
                KleinKind::Mflux => {
                    let metadata =
                        read_output(&self.scratch.join("image.metadata.json"), 256 * 1024)?;
                    self.mflux_settings(document(&metadata)?)?
                }
                KleinKind::Diffusers => self.diffusers_settings(document(&stdout)?)?,
            };
            let output = read_output(&image, 64 * 1024 * 1024)?;
            let dimensions = |key: &str| {
                effective[key]
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .expect("typed result dimensions")
            };
            crate::png::decode(&output, dimensions("width"), dimensions("height"))?;
            Ok::<_, Fault>((effective, output))
        })();
        let (wall_time, other_cpu_percent) = timer
            .expect("invocation timer")
            .finish(|| reaped_cpu.map(|()| Vec::new()));
        let measurement = self.measurement.as_mut().expect("collected invocation");
        measurement.wall_time = wall_time;
        measurement.other_cpu_percent = other_cpu_percent;
        let (effective, output) = verified?;
        context.check()?;
        let bytes = output.len();
        self.output = Some(output);
        Ok(Outcome::Supported(PhaseData::TrialSettings {
            bytes,
            effective,
        }))
    }

    fn mflux_settings(&self, result: MfluxResult) -> Result<BTreeMap<String, Value>, Fault> {
        if result.mflux_version != self.kind.version() || result.model_path != self.paths.snapshot {
            return Err(malformed(
                "MFLUX metadata reports a different version or snapshot",
            ));
        }
        let precision = (result.precision == "mlx.core.bfloat16" && result.quantize.is_null())
            .then_some("bf16");
        Ok(settings(json!({
            "model": result.model, "model_revision": self.model.pin().1, "profile": null,
            "prompt": result.prompt, "seed": result.seed, "width": result.width, "height": result.height,
            "steps": result.steps, "guidance": result.guidance, "precision": precision,
            "scheduler": self.kind.scheduler(),
            "reported": {
                "precision": result.precision, "quantize": result.quantize,
                "scheduler_evidence": "G2 CLI default; resolved scheduler and timesteps not exported",
                "timesteps": null, "rng": null, "rng_evidence": "CLI exports the seed only",
                "initial_noise_supplied": false, "initial_noise_interface": "unavailable on qualified CLI"
            }
        })))
    }

    fn diffusers_settings(
        &self,
        result: DiffusersResult,
    ) -> Result<BTreeMap<String, Value>, Fault> {
        let (revision, pipeline) = match self.model {
            ExternalModel::Klein => (1, "Flux2KleinPipeline"),
            ExternalModel::ZImage => (2, "ZImagePipeline"),
        };
        if result.result_revision != revision
            || result.diffusers_version != self.kind.version()
            || result.pipeline != pipeline
            || !matches!(result.device.as_str(), "mps" | "mps:0")
            || result.snapshot_revision != self.model.pin().1
            || result.rng != "torch.Generator(cpu)"
            || result.timesteps.len() != result.requested_steps as usize
            || result.sigmas.len() != result.timesteps.len() + 1
        {
            return Err(malformed(format!(
                "Diffusers result differs from the revision {revision} invocation contract"
            )));
        }
        let precision = (result.component_dtypes.len() == 3
            && ["text_encoder", "transformer", "vae"].iter().all(|key| {
                result
                    .component_dtypes
                    .get(*key)
                    .is_some_and(|dtype| dtype == "torch.bfloat16")
            }))
        .then_some("bf16");
        Ok(settings(json!({
            "model": self.model.pin().0, "model_revision": result.snapshot_revision, "profile": null,
            "prompt": result.prompt, "seed": result.seed, "width": result.width, "height": result.height,
            "steps": result.requested_steps, "guidance": result.guidance_scale, "precision": precision,
            "scheduler": result.scheduler,
            "reported": {
                "device": result.device, "pipeline": result.pipeline, "result_revision": result.result_revision,
                "component_dtypes": result.component_dtypes, "timesteps": result.timesteps, "sigmas": result.sigmas,
                "rng": result.rng, "initial_noise_supplied": false,
                "initial_noise_interface": "latents supported by pipeline API"
            }
        })))
    }
}

impl Provider for KleinProvider {
    fn phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        context.check()?;
        Ok(match phase {
            Phase::Discover => {
                self.attest(context)?;
                Outcome::Supported(PhaseData::Discovery {
                    build_id: format!("{} {}", self.kind.package(), self.kind.version()),
                    mode: Mode::PerInvocation,
                })
            }
            Phase::Capabilities => Outcome::Supported(PhaseData::Capabilities { generate: true }),
            Phase::Preflight | Phase::VerifyTermination => {
                self.attest(context)?;
                Outcome::Supported(PhaseData::Done)
            }
            Phase::Generate => return self.generate(context),
            Phase::Collect => Outcome::Supported(PhaseData::Done),
            _ => Outcome::NotApplicable(
                "fresh process, model load and exit are part of each invocation".into(),
            ),
        })
    }

    fn cleanup(&mut self) -> Result<(), Fault> {
        self.finish_process().map(|_| ())
    }

    fn take_stderr(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.stderr)
    }
}

#[derive(Deserialize)]
struct MfluxResult {
    mflux_version: String,
    model: String,
    model_path: PathBuf,
    prompt: String,
    seed: u64,
    steps: u32,
    guidance: Option<f64>,
    width: u32,
    height: u32,
    precision: String,
    quantize: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiffusersResult {
    result_revision: u32,
    diffusers_version: String,
    pipeline: String,
    snapshot_revision: String,
    device: String,
    prompt: String,
    seed: u64,
    width: u32,
    height: u32,
    requested_steps: u32,
    guidance_scale: f64,
    rng: String,
    scheduler: String,
    timesteps: Vec<f64>,
    sigmas: Vec<f64>,
    component_dtypes: BTreeMap<String, String>,
}

fn read_output(path: &Path, limit: u64) -> Result<Vec<u8>, Fault> {
    let source = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|error| {
            let status = if error.kind() == io::ErrorKind::NotFound {
                Status::MissingOutput
            } else {
                Status::MalformedOutput
            };
            Fault::new(status, format!("{}: {error}", path.display()))
        })?;
    if !source.metadata()?.is_file() {
        return Err(malformed("provider output is not a regular file"));
    }
    let mut bytes = Vec::new();
    source.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(malformed("provider output exceeds byte limit"));
    }
    Ok(bytes)
}

fn document<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Fault> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(Fault::new(
            Status::MissingOutput,
            "missing provider JSON result",
        ));
    }
    serde_json::from_slice(bytes)
        .map_err(|error| malformed(format!("provider JSON result: {error}")))
}

fn malformed(detail: impl Into<String>) -> Fault {
    Fault::new(Status::MalformedOutput, detail)
}

fn settings(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).expect("settings object")
}
