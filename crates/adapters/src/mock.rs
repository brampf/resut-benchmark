use crate::{
    Fault, Mode, Outcome, Phase, PhaseContext, PhaseData, Provider, Status,
    process::{DIAGNOSTIC_LIMIT, Process},
};
use serde::Deserialize;
use std::{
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
        }
    }

    fn command(&self, action: &str) -> Command {
        let mut command = Command::new(&self.executable);
        command
            .arg(action)
            .arg("--output")
            .arg(&self.scratch)
            .arg("--mode")
            .arg(match self.mode {
                Mode::PerInvocation => "per_invocation",
                Mode::Resident => "resident",
            });
        if let Some(scenario) = &self.scenario {
            command.arg("--scenario").arg(scenario);
        }
        command
    }

    fn run_short(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Reply, Fault> {
        let mut process = Process::spawn(&mut self.command(phase.name()), false)?;
        let response = process.exchange(&[], true, context);
        let teardown = process.terminate();
        self.retain_stderr(process.take_stderr());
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
            self.resident = Some(Process::spawn(&mut self.command("resident"), true)?);
        }
        let process = self
            .resident
            .as_mut()
            .ok_or_else(|| Fault::new(Status::IoFailure, "resident session has not started"))?;
        let request = format!("{}\n", phase.name());
        let bytes = process.exchange(request.as_bytes(), phase == Phase::Stop, context)?;
        parse_reply(phase, bytes)
    }

    fn finish_resident(&mut self) -> Result<(), Fault> {
        if let Some(mut process) = self.resident.take() {
            let result = process.terminate();
            self.retain_stderr(process.take_stderr());
            result?;
        }
        Ok(())
    }

    fn retain_stderr(&mut self, bytes: Vec<u8>) {
        let kept = bytes.len().min(DIAGNOSTIC_LIMIT - self.diagnostic.len());
        self.diagnostic.extend_from_slice(&bytes[..kept]);
    }
}

impl Provider for MockProvider {
    fn phase(&mut self, phase: Phase, context: PhaseContext<'_>) -> Result<Outcome, Fault> {
        context.check()?;
        if self.mode == Mode::PerInvocation
            && matches!(phase, Phase::Start | Phase::Load | Phase::Unload)
        {
            return Ok(Outcome::NotApplicable(
                "included in each generate invocation".into(),
            ));
        }
        if phase == Phase::Generate {
            match fs::remove_file(self.scratch.join(OUTPUT_FILE)) {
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
            Reply::Generate { bytes } => {
                verify_file(&self.scratch.join(OUTPUT_FILE), bytes)?;
                PhaseData::Generated {
                    bytes,
                    includes_start_load_unload: self.mode == Mode::PerInvocation,
                }
            }
            _ => PhaseData::Done,
        };
        context.check()?;
        Ok(Outcome::Supported(data))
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
        std::mem::take(&mut self.diagnostic)
    }
}

// The mock contract is local to this adapter. In particular, paths and PIDs
// are never accepted from provider stdout.
#[derive(Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
enum Reply {
    Discover { build_id: String, mode: Mode },
    Capabilities { generate: bool },
    Preflight {},
    Start {},
    Load {},
    Warmup {},
    Generate { bytes: usize },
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

fn verify_file(path: &Path, declared_bytes: usize) -> Result<(), Fault> {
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
    Ok(())
}
