use crate::{
    execute::now,
    measurement::{Method, Metric, Observation, Scope, Source, Unit},
    power::{AssertionApi, PowerSnapshot, RunPower},
    suite::HostPolicy,
};
use resut_bench_adapters::{
    OwnedProcess, ProcessScreen, competing_process_activity, competing_processes,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    ffi::CStr,
    io,
    mem::{MaybeUninit, size_of},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(
    Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    Normal,
    Warning,
    Critical,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Competitor {
    pub(crate) pid: u32,
    pub(crate) name: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActiveCompetitor {
    pub(crate) pid: u32,
    pub(crate) name: String,
    pub(crate) cpu_percent: Metric<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostSnapshot {
    pub(crate) observed_at_unix_ms: u64,
    pub(crate) pressure: Metric<Level>,
    pub(crate) free_memory: Metric<u32>,
    pub swap_used: Metric<u64>,
    pub(crate) thermal: Metric<Level>,
    pub(crate) competitors: Metric<Vec<Competitor>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) active_competitors: Option<Metric<Vec<ActiveCompetitor>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) power_assertions: Option<PowerSnapshot>,
}

pub(crate) trait HostProbe: Send {
    fn snapshot(&mut self, policy: &HostPolicy, owned: &[OwnedProcess]) -> HostSnapshot;

    fn memory_sample(&mut self, start: Instant) -> MemorySample {
        MemorySample::from_snapshot(self.snapshot(&HostPolicy::default(), &[]), start)
    }
}

pub(crate) struct PoweredHost<'a> {
    probe: &'a mut dyn HostProbe,
    power: Option<RunPower<'a>>,
}

impl<'a> PoweredHost<'a> {
    pub fn new(
        probe: &'a mut dyn HostProbe,
        api: &'a dyn AssertionApi,
        policy: &HostPolicy,
    ) -> Self {
        Self {
            probe,
            power: policy.keep_awake.then(|| RunPower::acquire(api)),
        }
    }
}

impl HostProbe for PoweredHost<'_> {
    fn memory_sample(&mut self, start: Instant) -> MemorySample {
        self.probe.memory_sample(start)
    }

    fn snapshot(&mut self, policy: &HostPolicy, owned: &[OwnedProcess]) -> HostSnapshot {
        let mut state = self.probe.snapshot(policy, owned);
        state.power_assertions = self.power.as_ref().map(RunPower::snapshot);
        state
    }
}

impl HostSnapshot {
    pub fn power_verified(&self) -> bool {
        self.power_assertions
            .as_ref()
            .is_some_and(PowerSnapshot::verified)
    }
}

pub(crate) struct MacHost;

impl HostProbe for MacHost {
    fn memory_sample(&mut self, start: Instant) -> MemorySample {
        MemorySample {
            observed_at_unix_ms: now().expect("run requires a valid wall clock"),
            elapsed_ms: elapsed_ms(start),
            pressure: snapshot(
                sysctl::<i32>(c"kern.memorystatus_vm_pressure_level")
                    .and_then(|value| level(value, [1, 2, 4])),
                Unit::Level,
                Source::MemorystatusPressureSysctl,
            ),
            free_memory: snapshot(free_memory(), Unit::Percent, Source::MemorystatusGetLevel),
            swap_used: snapshot(
                sysctl::<SwapUsage>(c"vm.swapusage").map(|usage| usage.used),
                Unit::Bytes,
                Source::SwapUsageSysctl,
            ),
        }
    }

    fn snapshot(&mut self, policy: &HostPolicy, owned: &[OwnedProcess]) -> HostSnapshot {
        let active_competitors = (!policy.active_competing_process_names.is_empty()).then(|| {
            process_list(
                competing_process_activity(
                    &policy.active_competing_process_names,
                    owned,
                    activity_window(policy),
                ),
                |process| ActiveCompetitor {
                    pid: process.pid,
                    name: process.name,
                    cpu_percent: Metric::from_result(
                        process.cpu_percent,
                        Unit::Percent,
                        Source::ProcPidRusageCpuTime,
                        Scope::Process,
                        Method::CpuTimeDelta {
                            target_window_ms: policy.active_competitor_window_ms,
                        },
                    ),
                },
            )
        });
        let memory = self.memory_sample(Instant::now());
        HostSnapshot {
            observed_at_unix_ms: memory.observed_at_unix_ms,
            pressure: memory.pressure,
            free_memory: memory.free_memory,
            swap_used: memory.swap_used,
            thermal: snapshot(thermal(), Unit::Level, Source::IopmThermalWarningLevel),
            competitors: process_list(
                competing_processes(&policy.competing_process_names, owned),
                |(pid, name)| Competitor { pid, name },
            ),
            active_competitors,
            power_assertions: None,
        }
    }
}

fn activity_window(policy: &HostPolicy) -> Duration {
    if policy.active_competing_process_names.is_empty() {
        Duration::ZERO
    } else {
        Duration::from_millis(u64::from(policy.active_competitor_window_ms))
    }
}

fn process_list<T, U>(
    screen: io::Result<ProcessScreen<T>>,
    convert: impl FnMut(T) -> U,
) -> Metric<Vec<U>> {
    let observation = match screen {
        Ok(screen) => {
            let value: Vec<_> = screen.matches.into_iter().map(convert).collect();
            match screen.incomplete_reason {
                None => Observation::Measured { value },
                Some(reason) => Observation::Estimated { value, reason },
            }
        }
        Err(error) => Observation::Unavailable {
            value: (),
            reason: error.to_string(),
        },
    };
    Metric::new(
        observation,
        Unit::ProcessList,
        Source::LibprocProcessNames,
        Scope::System,
        Method::NameMatch,
    )
}

pub(crate) fn snapshot<T>(value: io::Result<T>, unit: Unit, source: Source) -> Metric<T> {
    Metric::from_result(
        value.map_err(|error| error.to_string()),
        unit,
        source,
        Scope::System,
        Method::Snapshot,
    )
}

#[repr(C)]
struct SwapUsage {
    total: u64,
    available: u64,
    used: u64,
    page_size: u32,
    encrypted: i32,
}

fn sysctl<T>(name: &CStr) -> io::Result<T> {
    let mut buffer = MaybeUninit::<T>::uninit();
    let mut length = size_of::<T>();
    // SAFETY: the two callers specify the matching SDK integer-only layout;
    // sysctlbyname can write at most `length` bytes to the supplied buffer.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    if length != size_of::<T>() {
        return Err(io::Error::other(format!(
            "{name:?} returned {length} bytes"
        )));
    }
    // SAFETY: a successful call wrote all bytes of the integer-only value.
    Ok(unsafe { buffer.assume_init() })
}

unsafe extern "C" {
    fn memorystatus_get_level(percent: *mut u32) -> libc::c_int;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMGetThermalWarningLevel(level: *mut u32) -> i32;
}

fn free_memory() -> io::Result<u32> {
    let mut percent = u32::MAX;
    // SAFETY: this read-only query takes a writable 32-bit percentage.
    if unsafe { memorystatus_get_level(&mut percent) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if percent > 100 {
        return Err(io::Error::other(format!(
            "invalid free memory percentage {percent}"
        )));
    }
    Ok(percent)
}

fn thermal() -> io::Result<Level> {
    let mut state = u32::MAX;
    // SAFETY: IOPMGetThermalWarningLevel takes a writable uint32_t.
    let result = unsafe { IOPMGetThermalWarningLevel(&mut state) };
    if result != 0 {
        return Err(io::Error::other(format!(
            "IOPMGetThermalWarningLevel returned {result:#x}"
        )));
    }
    // IOPMLib.h and IOPM.h document these warning levels.
    level(state as i32, [0, 100, 10])
}

fn level(raw: i32, values: [i32; 3]) -> io::Result<Level> {
    values
        .into_iter()
        .zip([Level::Normal, Level::Warning, Level::Critical])
        .find_map(|(value, level)| (value == raw).then_some(level))
        .ok_or_else(|| io::Error::other(format!("unrecognized macOS level {raw}")))
}

#[derive(
    Clone, Copy, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Violation {
    MemoryPressure,
    FreeMemory,
    SwapGrowth,
    ThermalWarning,
    CompetingProcesses,
    ActiveCompetingProcesses,
    PowerAssertions,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostCheck {
    pub initial: HostSnapshot,
    pub final_snapshot: Option<HostSnapshot>,
    pub elapsed_ms: u64,
    pub violations: Vec<Violation>,
}

pub(crate) fn check(
    probe: &mut dyn HostProbe,
    policy: &HostPolicy,
    owned: &[OwnedProcess],
    baseline: &HostSnapshot,
    cancelled: &dyn Fn() -> bool,
) -> HostCheck {
    let start = Instant::now();
    let deadline = start + Duration::from_millis(u64::from(policy.recovery_timeout_ms));
    let mut read = || probe.snapshot(policy, owned);
    let initial = read();
    let mut violations = Vec::new();
    update_violations(&mut violations, &initial, baseline, policy);
    let mut final_snapshot = None;
    while violates_admission(&violations, policy) && !cancelled() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let Some(pause) = remaining.checked_sub(activity_window(policy)) else {
            break;
        };
        if pause.is_zero() {
            break;
        }
        thread::sleep(pause.min(Duration::from_millis(100)));
        if cancelled() {
            break;
        }
        // Activity retries reserve time for their sampling window.
        let current = read();
        update_violations(&mut violations, &current, baseline, policy);
        final_snapshot = Some(current);
    }
    HostCheck {
        initial,
        final_snapshot,
        elapsed_ms: start.elapsed().as_millis() as u64,
        violations,
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MemorySample {
    pub observed_at_unix_ms: u64,
    pub elapsed_ms: u64,
    pub pressure: Metric<Level>,
    pub free_memory: Metric<u32>,
    pub swap_used: Metric<u64>,
}

impl MemorySample {
    pub(crate) fn from_snapshot(state: HostSnapshot, start: Instant) -> Self {
        Self {
            observed_at_unix_ms: state.observed_at_unix_ms,
            elapsed_ms: elapsed_ms(start),
            pressure: state.pressure,
            free_memory: state.free_memory,
            swap_used: state.swap_used,
        }
    }

    pub(crate) fn recovered(
        &self,
        baseline: Option<u64>,
        swap_limit: u64,
        free_floor: u8,
    ) -> Option<bool> {
        Some(
            self.swap_used.value()?.saturating_sub(baseline?) <= swap_limit
                && *self.free_memory.value()? >= u32::from(free_floor),
        )
    }
}

fn elapsed_ms(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}

pub(crate) fn sample_block<T>(
    probe: &mut dyn HostProbe,
    interval_ms: Option<u32>,
    operation: impl FnOnce() -> T,
) -> (T, Vec<MemorySample>) {
    let Some(interval_ms) = interval_ms else {
        return (operation(), Vec::new());
    };
    let interval = Duration::from_millis(interval_ms.into());
    let start = Instant::now();
    let mut samples = vec![probe.memory_sample(start)];
    let result = thread::scope(|scope| {
        let (stop, keep_sampling) = mpsc::channel::<()>();
        let samples = &mut samples;
        let sampler = scope.spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) = keep_sampling.recv_timeout(interval) {
                samples.push(probe.memory_sample(start));
            }
            samples.push(probe.memory_sample(start));
        });
        let result = operation();
        drop(stop);
        sampler.join().expect("host sampler panicked");
        result
    });
    (result, samples)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecoveryOutcome {
    Recovered,
    WindowExpired,
    Unavailable,
    Interrupted,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recovery {
    pub samples: Vec<MemorySample>,
    pub outcome: RecoveryOutcome,
    pub time_to_recovery_ms: Option<u64>,
    pub elapsed_ms: u64,
}

pub(crate) fn study_recovery(
    probe: &mut dyn HostProbe,
    policy: &HostPolicy,
    owned: &[OwnedProcess],
    baseline: &HostSnapshot,
    cancelled: &dyn Fn() -> bool,
    start: Instant,
) -> (HostCheck, Recovery) {
    let window = u64::from(policy.recovery_timeout_ms);
    let deadline = start + Duration::from_millis(window);
    let interval = Duration::from_millis(
        policy
            .study_sample_interval_ms
            .expect("study interval")
            .into(),
    );
    let mut samples = vec![probe.memory_sample(start)];
    let initial = probe.snapshot(policy, owned);
    let mut violations = Vec::new();
    update_violations(&mut violations, &initial, baseline, policy);
    samples.push(MemorySample::from_snapshot(initial.clone(), start));
    let mut final_snapshot = None;
    let memory_recovered = |sample: &MemorySample| {
        sample.recovered(
            baseline.swap_used.value().copied(),
            policy.maximum_swap_increase_bytes,
            policy.minimum_free_memory_percent,
        )
    };
    let mut recovered_at = samples
        .iter()
        .find(|sample| sample.elapsed_ms <= window && memory_recovered(sample) == Some(true))
        .map(|sample| sample.elapsed_ms);
    let mut next = start + interval;
    while (recovered_at.is_none() || !violations.is_empty()) && !cancelled() {
        let now = Instant::now();
        let target = next.min(deadline);
        // Keep cancellation responsive during a long polling interval.
        if target > now {
            thread::sleep((target - now).min(Duration::from_millis(100)));
            continue;
        }
        next = now + interval;
        if now + activity_window(policy) < deadline {
            let current = probe.snapshot(policy, owned);
            update_violations(&mut violations, &current, baseline, policy);
            samples.push(MemorySample::from_snapshot(current.clone(), start));
            final_snapshot = Some(current);
        } else {
            samples.push(probe.memory_sample(start));
        }
        let last = samples.last().expect("polled");
        if last.elapsed_ms <= window && memory_recovered(last) == Some(true) {
            recovered_at.get_or_insert(last.elapsed_ms);
        }
        if now >= deadline {
            break;
        }
    }
    let elapsed_ms = elapsed_ms(start);
    let outcome = if recovered_at.is_some() {
        RecoveryOutcome::Recovered
    } else if cancelled() {
        RecoveryOutcome::Interrupted
    } else if samples.last().and_then(memory_recovered).is_none() {
        RecoveryOutcome::Unavailable
    } else {
        RecoveryOutcome::WindowExpired
    };
    (
        HostCheck {
            initial,
            final_snapshot,
            elapsed_ms,
            violations,
        },
        Recovery {
            samples,
            outcome,
            time_to_recovery_ms: recovered_at,
            elapsed_ms,
        },
    )
}

pub(crate) fn violates_admission(violations: &[Violation], policy: &HostPolicy) -> bool {
    if !policy.study() {
        return !violations.is_empty();
    }
    violations.iter().any(|violation| {
        matches!(
            violation,
            Violation::ThermalWarning
                | Violation::CompetingProcesses
                | Violation::ActiveCompetingProcesses
                | Violation::PowerAssertions
        )
    })
}

fn update_violations(
    violations: &mut Vec<Violation>,
    state: &HostSnapshot,
    baseline: &HostSnapshot,
    policy: &HostPolicy,
) {
    for (kind, failed) in [
        (
            Violation::MemoryPressure,
            state.pressure.value().map(|level| *level != Level::Normal),
        ),
        (
            Violation::FreeMemory,
            state
                .free_memory
                .value()
                .map(|free| *free < u32::from(policy.minimum_free_memory_percent)),
        ),
        (
            Violation::SwapGrowth,
            state
                .swap_used
                .value()
                .zip(baseline.swap_used.value())
                .map(|(used, base)| {
                    used.saturating_sub(*base) > policy.maximum_swap_increase_bytes
                }),
        ),
        (
            Violation::ThermalWarning,
            state
                .thermal
                .value()
                .map(|level| policy.require_no_thermal_warning && *level != Level::Normal),
        ),
        (
            Violation::CompetingProcesses,
            presence_violation(&state.competitors),
        ),
        (
            Violation::ActiveCompetingProcesses,
            active_violation(
                state.active_competitors.as_ref(),
                policy.active_competitor_min_cpu_percent,
            ),
        ),
        (
            Violation::PowerAssertions,
            Some(policy.keep_awake && !state.power_verified()),
        ),
    ] {
        match failed {
            Some(true) if !violations.contains(&kind) => violations.push(kind),
            Some(false) => violations.retain(|violation| *violation != kind),
            _ => {}
        }
    }
}

fn presence_violation(screen: &Metric<Vec<Competitor>>) -> Option<bool> {
    match &screen.observation {
        Observation::Measured { value } => Some(!value.is_empty()),
        Observation::Estimated { value, .. } if !value.is_empty() => Some(true),
        _ => None,
    }
}

fn active_violation(
    screen: Option<&Metric<Vec<ActiveCompetitor>>>,
    threshold: u32,
) -> Option<bool> {
    let screen = screen?;
    let matches = screen.value()?;
    if matches.iter().any(|process| {
        process
            .cpu_percent
            .value()
            .is_some_and(|percent| *percent >= f64::from(threshold))
    }) {
        return Some(true);
    }
    if matches!(screen.observation, Observation::Measured { .. })
        && matches
            .iter()
            .all(|process| process.cpu_percent.value().is_some())
    {
        return Some(false);
    }
    // A partial screen cannot establish recovery after a measured violation.
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_process_census_preserves_empty_matches_without_clearing_a_violation() {
        let reason = "some process names were unavailable: proc_name(123): Operation not permitted";
        let screen = |matches, incomplete_reason| {
            process_list(
                Ok(ProcessScreen {
                    matches,
                    incomplete_reason,
                }),
                |process| process,
            )
        };
        let empty = screen(Vec::<Competitor>::new(), Some(reason.into()));
        assert_eq!(presence_violation(&empty), None);
        assert_eq!(
            serde_json::to_value(empty).unwrap()["observation"],
            serde_json::json!({"status":"estimated","value":[],"reason":reason})
        );
        let visible = screen(
            vec![Competitor {
                pid: 456,
                name: "fixture".into(),
            }],
            Some(reason.into()),
        );
        assert_eq!(presence_violation(&visible), Some(true));
        assert_eq!(presence_violation(&screen(Vec::new(), None)), Some(false));
    }

    #[test]
    fn unavailable_cpu_is_preserved_and_cannot_clear_a_violation() {
        let process = ActiveCompetitor {
            pid: 123,
            name: "fixture".into(),
            cpu_percent: Metric::from_result(
                Err("process CPU time was unreadable".into()),
                Unit::Percent,
                Source::ProcPidRusageCpuTime,
                Scope::Process,
                Method::CpuTimeDelta {
                    target_window_ms: 250,
                },
            ),
        };
        let screen = process_list(
            Ok(ProcessScreen {
                matches: vec![process],
                incomplete_reason: None,
            }),
            |process| process,
        );
        assert_eq!(active_violation(Some(&screen), 10), None);
        let doc = serde_json::to_value(screen).unwrap();
        assert_eq!(
            doc["observation"]["value"][0]["cpu_percent"]["observation"],
            serde_json::json!({"status":"unavailable","value":null,"reason":"process CPU time was unreadable"})
        );
    }
}
