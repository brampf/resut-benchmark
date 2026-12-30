use crate::{
    Fault, Mode, Outcome, Phase, PhaseContext, PhaseData, Provider, Status,
    cpu::{Load, TrialTimer},
    measurement::{GenerationMeasurements, MemoryCounters, Sampler, TrialMemory},
    process::{DIAGNOSTIC_LIMIT, OwnedProcess, Process},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const OUTPUT_FILE: &str = "generated.txt";
const OUTPUT_BYTES: &[u8] = b"resut benchmark mock\n";

pub struct MockProvider {
    executable: PathBuf,
    scratch: PathBuf,
    scenario: Option<PathBuf>,
    mode: Mode,
    resident: Option<Process>,
    diagnostic: Vec<u8>,
    trial: Option<(PathBuf, BTreeMap<String, Value>)>,
    verified_output: Option<Vec<u8>>,
    sample_interval: Option<Duration>,
    generation: Option<GenerationMeasurements>,
    generation_memory: Option<TrialMemory>,
    generation_timer: Option<TrialTimer>,
    failed_exchange_timing: Option<(Duration, Load)>,
    reaped_cpu: Result<(), String>,
    block_high_water: Option<MemoryCounters>,
    unverified_owned: BTreeSet<OwnedProcess>,
}

impl MockProvider {
    /// The caller supplies a private, empty scratch directory and explicit paths.
    pub fn new(
        executable: PathBuf,
        scratch: PathBuf,
        scenario: Option<PathBuf>,
        mode: Mode,
    ) -> Self {
        Self {
            executable,
            scratch,
            scenario,
            mode,
            resident: None,
            diagnostic: Vec::new(),
            trial: None,
            verified_output: None,
            sample_interval: None,
            generation: None,
            generation_memory: None,
            generation_timer: None,
            failed_exchange_timing: None,
            reaped_cpu: Ok(()),
            block_high_water: None,
            unverified_owned: BTreeSet::new(),
        }
    }

    pub fn configure_trial(&mut self, scratch: PathBuf, requested: BTreeMap<String, Value>) {
        self.trial = Some((scratch, requested));
        self.verified_output = None;
    }

    pub fn enable_measurements(&mut self, sample_interval: Duration) {
        self.sample_interval = Some(sample_interval);
    }

    pub fn take_generation_measurements(&mut self) -> Option<GenerationMeasurements> {
        self.generation.take()
    }

    pub fn take_block_high_water(&mut self) -> Option<MemoryCounters> {
        self.block_high_water.take()
    }

    pub fn unverified_owned_processes(&self) -> Vec<OwnedProcess> {
        self.unverified_owned.iter().copied().collect()
    }

    pub fn take_verified_output(&mut self) -> Option<Vec<u8>> {
        self.verified_output.take()
    }

    fn generation_scratch(&self) -> &Path {
        self.trial.as_ref().map_or(&self.scratch, |(path, _)| path)
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(&self.executable);
        command
            .arg(action)
            .arg("--output")
            .arg(if action == "generate" {
                self.generation_scratch()
            } else {
                &self.scratch
            })
            .arg("--mode")
            .arg(match self.mode {
                Mode::PerInvocation => "per_invocation",
                Mode::Resident => "resident",
            });
        if let Some(scenario) = &self.scenario {
            command.arg("--scenario").arg(scenario);
        }
        if action == "generate"
            && let Some((_, requested)) = &self.trial
        {
            command
                .arg("--requested")
                .arg(serde_json::to_string(requested).expect("serializable settings"));
        }
        command
    }

    fn run_short(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Reply, Fault> {
        let measure = phase == Phase::Generate && self.sample_interval.is_some();
        let mut command = self.command(phase.name());
        if measure {
            self.generation_timer = Some(TrialTimer::start(Ok(Vec::new())));
        }
        let mut process = Process::spawn(&mut command, false, measure)?;
        let response = process.exchange(&[], true, context, None);
        if measure && response.is_err() {
            self.failed_exchange_timing = self
                .generation_timer
                .take()
                .map(|timer| timer.finish(|| process.cpu_processes()));
        }
        let teardown = self.terminate(&mut process);
        if measure {
            self.reaped_cpu = if teardown.is_ok() {
                process.reaped_cpu_complete()
            } else {
                Err("provider teardown left unverified owned processes".into())
            };
            self.generation_memory = process.take_high_water().map(TrialMemory::HighWater);
        }
        teardown?;
        parse_reply(phase, response?)
    }

    fn run_resident(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Reply, Fault> {
        if phase == Phase::Start {
            if self.resident.is_some() {
                return Err(Fault::new(
                    Status::IoFailure,
                    "resident session already started",
                ));
            }
            self.resident = Some(Process::spawn(
                &mut self.command("resident"),
                true,
                self.sample_interval.is_some(),
            )?);
        }
        let process = self
            .resident
            .as_mut()
            .ok_or_else(|| Fault::new(Status::IoFailure, "resident session has not started"))?;
        let request = match (phase, &self.trial) {
            (Phase::Generate, Some((output, requested))) => {
                let output = output.to_str().ok_or_else(|| {
                    Fault::new(
                        Status::IoFailure,
                        "resident trial scratch path must be UTF-8",
                    )
                })?;
                format!(
                    "{}\n",
                    serde_json::json!({"phase": "generate", "output": output, "requested": requested})
                )
            }
            _ => format!("{}\n", phase.name()),
        };
        let mut sampler = self
            .sample_interval
            .filter(|_| phase == Phase::Generate)
            .map(Sampler::new);
        if sampler.is_some() {
            self.generation_timer = Some(TrialTimer::start(process.cpu_processes()));
        }
        let bytes = process.exchange(
            request.as_bytes(),
            phase == Phase::Stop,
            context,
            sampler.as_mut(),
        );
        if let Some(sampler) = sampler {
            self.generation_memory = Some(TrialMemory::Sampled(sampler.finish()));
        }
        parse_reply(phase, bytes?)
    }

    fn finish_resident(&mut self) -> Result<(), Fault> {
        if let Some(mut process) = self.resident.take() {
            let result = self.terminate(&mut process);
            self.block_high_water = process.take_high_water();
            result?;
        }
        Ok(())
    }

    fn terminate(&mut self, process: &mut Process) -> Result<(), Fault> {
        let result = process.terminate();
        if result.is_err() {
            self.unverified_owned.extend(process.owned_processes());
        }
        self.retain_stderr(process.take_stderr());
        result
    }

    fn retain_stderr(&mut self, bytes: Vec<u8>) {
        let kept = bytes.len().min(DIAGNOSTIC_LIMIT - self.diagnostic.len());
        self.diagnostic.extend_from_slice(&bytes[..kept]);
    }
}

impl MockProvider {
    fn perform_phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        if self.mode == Mode::PerInvocation
            && matches!(phase, Phase::Start | Phase::Load | Phase::Unload)
        {
            return Ok(Outcome::NotApplicable(
                "included in each generate invocation".into(),
            ));
        }
        if phase == Phase::Generate {
            match fs::remove_file(self.generation_scratch().join(OUTPUT_FILE)) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        let resident_phase = self.mode == Mode::Resident
            && matches!(
                phase,
                Phase::Start
                    | Phase::Load
                    | Phase::Warmup
                    | Phase::Generate
                    | Phase::Collect
                    | Phase::Unload
                    | Phase::Stop
            );
        if !resident_phase && self.resident.is_some() {
            return Err(Fault::new(
                Status::Compromised,
                "resident session has not been verified terminated",
            ));
        }
        let response = if resident_phase {
            let response = self.run_resident(phase, context);
            if phase == Phase::Stop {
                self.finish_resident()?;
            }
            response?
        } else {
            self.run_short(phase, context)?
        };
        let data = match response {
            Reply::Discover { build_id, mode } if mode == self.mode && !build_id.is_empty() => {
                PhaseData::Discovery { build_id, mode }
            }
            Reply::Discover { .. } => {
                return Err(Fault::new(
                    Status::MalformedOutput,
                    "invalid build identity or lifecycle mode",
                ));
            }
            Reply::Capabilities { generate: false } => {
                return Err(Fault::new(
                    Status::MissingCapability,
                    "provider does not declare generate support",
                ));
            }
            Reply::Capabilities { generate } => PhaseData::Capabilities { generate },
            Reply::Generate { bytes, effective } => {
                self.verified_output = Some(verify_file(
                    &self.generation_scratch().join(OUTPUT_FILE),
                    bytes,
                )?);
                match (self.trial.is_some(), effective) {
                    (false, None) => PhaseData::Generated {
                        bytes,
                        includes_start_load_unload: self.mode == Mode::PerInvocation,
                    },
                    (true, Some(effective)) => PhaseData::TrialSettings { bytes, effective },
                    _ => {
                        return Err(Fault::new(
                            Status::MalformedOutput,
                            "unexpected effective settings in generate reply",
                        ));
                    }
                }
            }
            _ => PhaseData::Done,
        };
        Ok(Outcome::Supported(data))
    }
}

impl MockProvider {
    fn finish_generation(
        &mut self,
        outcome: Result<Outcome, Fault>,
        context: PhaseContext<'_>,
    ) -> Result<Outcome, Fault> {
        let timing = self.failed_exchange_timing.take().or_else(|| {
            self.generation_timer.take().map(|timer| {
                timer.finish(|| match &self.resident {
                    Some(process) => process.cpu_processes(),
                    None => self.reaped_cpu.clone().map(|()| Vec::new()),
                })
            })
        });
        if let Some((wall_time, other_cpu_percent)) = timing {
            self.generation = Some(GenerationMeasurements {
                wall_time,
                other_cpu_percent,
                memory: self
                    .generation_memory
                    .take()
                    .unwrap_or_else(|| match self.mode {
                        Mode::PerInvocation => TrialMemory::HighWater(MemoryCounters::unavailable(
                            "child resource usage was not obtained",
                        )),
                        Mode::Resident => TrialMemory::Sampled(crate::measurement::SampledMemory {
                            peaks: MemoryCounters::unavailable("resident request was not sampled"),
                            sample_count: 0,
                            interval: self.sample_interval.expect("measurement enabled"),
                        }),
                    }),
            });
        }
        let outcome = outcome?;
        // A verified result can still miss its deadline. Keep the actual duration.
        context.check()?;
        Ok(outcome)
    }
}

impl Provider for MockProvider {
    fn phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        context.check()?;
        let outcome = self.perform_phase(phase, context);
        if phase == Phase::Generate && self.sample_interval.is_some() {
            return self.finish_generation(outcome, context);
        }
        let outcome = outcome?;
        context.check()?;
        Ok(outcome)
    }

    fn cleanup(&mut self) -> Result<(), Fault> {
        if self.resident.is_some() {
            let context = PhaseContext {
                deadline: Instant::now() + Duration::from_millis(100),
                cancelled: &|| false,
            };
            let _ = self.run_resident(Phase::Stop, context);
        }
        self.finish_resident()
    }

    fn take_stderr(&mut self) -> Vec<u8> {
        if let Some(process) = &mut self.resident {
            let bytes = process.take_stderr();
            self.retain_stderr(bytes);
        }
        std::mem::take(&mut self.diagnostic)
    }
}

// The mock contract is local to this adapter. In particular, paths and PIDs
// are never accepted from provider stdout.
#[derive(Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
enum Reply {
    Discover {
        build_id: String,
        mode: Mode,
    },
    Capabilities {
        generate: bool,
    },
    Preflight {},
    Start {},
    Load {},
    Warmup {},
    Generate {
        bytes: usize,
        effective: Option<BTreeMap<String, Value>>,
    },
    Collect {},
    Unload {},
    Stop {},
    VerifyTermination {},
}

impl Reply {
    fn phase(&self) -> Phase {
        match self {
            Self::Discover { .. } => Phase::Discover,
            Self::Capabilities { .. } => Phase::Capabilities,
            Self::Preflight {} => Phase::Preflight,
            Self::Start {} => Phase::Start,
            Self::Load {} => Phase::Load,
            Self::Warmup {} => Phase::Warmup,
            Self::Generate { .. } => Phase::Generate,
            Self::Collect {} => Phase::Collect,
            Self::Unload {} => Phase::Unload,
            Self::Stop {} => Phase::Stop,
            Self::VerifyTermination {} => Phase::VerifyTermination,
        }
    }
}

fn parse_reply(phase: Phase, bytes: Vec<u8>) -> Result<Reply, Fault> {
    let Some(end) = bytes.iter().position(|byte| *byte == b'\n') else {
        return Err(if bytes.is_empty() {
            Fault::new(Status::MissingOutput, "expected one stdout response")
        } else {
            Fault::new(
                Status::MalformedOutput,
                "stdout response is not newline-terminated",
            )
        });
    };
    if end + 1 != bytes.len() {
        return Err(Fault::new(
            Status::ExtraOutput,
            "bytes after the declared stdout response",
        ));
    }
    let response: Reply = serde_json::from_slice(&bytes[..end])
        .map_err(|error| Fault::new(Status::MalformedOutput, error.to_string()))?;
    if response.phase() != phase {
        return Err(Fault::new(
            Status::MalformedOutput,
            "stdout response names a different phase",
        ));
    }
    Ok(response)
}

fn verify_file(path: &Path, declared_bytes: usize) -> Result<Vec<u8>, Fault> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                Fault::new(Status::MissingOutput, "declared generation file is missing")
            } else if error.raw_os_error() == Some(libc::ELOOP) {
                Fault::new(
                    Status::MalformedOutput,
                    "declared generation file is a symlink",
                )
            } else {
                error.into()
            }
        })?;
    if !file.metadata()?.is_file() || declared_bytes != OUTPUT_BYTES.len() {
        return Err(Fault::new(
            Status::MalformedOutput,
            "invalid declared generation file or byte count",
        ));
    }
    let mut bytes = Vec::new();
    file.take((OUTPUT_BYTES.len() + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes != OUTPUT_BYTES {
        return Err(Fault::new(
            Status::MalformedOutput,
            "unexpected generation file bytes",
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_success_retains_actual_wall_time_and_misses_the_deadline() {
        let start = Instant::now() - Duration::from_millis(80);
        let budget = Duration::from_millis(25);
        let mut provider =
            MockProvider::new(PathBuf::new(), PathBuf::new(), None, Mode::PerInvocation);
        provider.enable_measurements(Duration::from_millis(10));
        provider.failed_exchange_timing = Some((start.elapsed(), Ok(0.0)));
        let result = provider.finish_generation(
            Ok(Outcome::Supported(PhaseData::Generated {
                bytes: 21,
                includes_start_load_unload: true,
            })),
            PhaseContext {
                deadline: start + budget,
                cancelled: &|| false,
            },
        );
        assert_eq!(result.unwrap_err().status, Status::DeadlineExceeded);
        assert!(
            provider.take_generation_measurements().unwrap().wall_time >= Duration::from_millis(80)
        );
    }
}
