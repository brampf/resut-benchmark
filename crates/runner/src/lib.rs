mod environment;
mod evidence;
mod execute;
mod host;
mod measurement;
mod power;
mod run_provider;

pub mod record;
mod reporting;
mod store;
mod study;
mod thresholds;

mod bench_error;
pub mod suite;

pub mod cli;

use resut_bench_adapters::{Fault, Outcome, Phase, PhaseContext, Provider, Status};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Per-phase limits for a probe or suite. Callers may override any one phase.
#[derive(Clone, Debug)]
pub struct Deadlines([Duration; Phase::ALL.len()]);

impl Default for Deadlines {
    fn default() -> Self {
        Self([Duration::from_secs(2); Phase::ALL.len()])
    }
}

impl Deadlines {
    pub fn set(&mut self, phase: Phase, duration: Duration) {
        self.0[phase as usize] = duration;
    }

    fn allow_at_least(&mut self, phase: Phase, duration: Duration) {
        let limit = &mut self.0[phase as usize];
        *limit = (*limit).max(duration);
    }

    fn context<'a>(&self, phase: Phase, cancelled: &'a dyn Fn() -> bool) -> PhaseContext<'a> {
        PhaseContext {
            deadline: Instant::now() + self.0[phase as usize],
            cancelled,
        }
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhaseReport {
    pub phase: Phase,
    #[serde(flatten)]
    pub outcome: Outcome,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Report {
    pub status: Status,
    pub phases: Vec<PhaseReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<PhaseFailure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup_failure: Option<Fault>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhaseFailure {
    pub phase: Phase,
    #[serde(flatten)]
    pub fault: Fault,
}

pub fn probe(
    provider: &mut impl Provider,
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> Report {
    run(provider, &Phase::ALL, deadlines, cancelled)
}

fn run(
    provider: &mut impl Provider,
    phases: &[Phase],
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> Report {
    let mut report = Report {
        status: Status::Ok,
        phases: Vec::new(),
        failure: None,
        cleanup_failure: None,
    };
    for &phase in phases {
        let context = deadlines.context(phase, cancelled);
        match context
            .check()
            .and_then(|()| provider.phase(phase, context))
        {
            Ok(outcome) => report.phases.push(PhaseReport { phase, outcome }),
            Err(fault) => {
                report.status = fault.status;
                report.failure = Some(PhaseFailure { phase, fault });
                break;
            }
        }
    }
    if let Err(fault) = provider.cleanup() {
        report.status = Status::Compromised;
        report.cleanup_failure = Some(fault);
    }
    report
}

#[cfg(test)]
#[path = "../tests/engine_stand_in/mod.rs"]
mod engine_stand_in;
