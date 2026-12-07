use crate::{
    execute::now,
    measurement::{Method, Metric, Observation, Scope, Source, Unit},
    suite::HostPolicy,
};
use resut_bench_adapters::{OwnedProcess, competing_processes};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    ffi::CStr,
    io,
    mem::{MaybeUninit, size_of},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, JsonSchema)]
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
pub(crate) struct HostSnapshot {
    pub(crate) observed_at_unix_ms: u64,
    pub(crate) pressure: Metric<Level>,
    pub(crate) free_memory: Metric<u32>,
    pub swap_used: Metric<u64>,
    pub(crate) thermal: Metric<Level>,
    pub(crate) competitors: Metric<Vec<Competitor>>,
}

pub(crate) trait HostProbe {
    fn snapshot(&mut self, names: &[String], owned: &[OwnedProcess]) -> HostSnapshot;
}

pub(crate) struct MacHost;

impl HostProbe for MacHost {
    fn snapshot(&mut self, names: &[String], owned: &[OwnedProcess]) -> HostSnapshot {
        let observed_at_unix_ms = now().expect("run requires a valid wall clock");
        HostSnapshot {
            observed_at_unix_ms,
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
            thermal: snapshot(thermal(), Unit::Level, Source::IopmThermalWarningLevel),
            competitors: competitor_metric(names, owned),
        }
    }
}

fn competitor_metric(names: &[String], owned: &[OwnedProcess]) -> Metric<Vec<Competitor>> {
    let observation = match competing_processes(names, owned) {
        Ok(screen) => {
            let value: Vec<_> = screen
                .matches
                .into_iter()
                .map(|(pid, name)| Competitor { pid, name })
                .collect();
            match screen.incomplete_reason {
                None => Observation::Measured { value },
                Some(reason) if value.is_empty() => Observation::Unavailable { value: (), reason },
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
    let mut read = || probe.snapshot(&policy.competing_process_names, owned);
    let initial = read();
    let mut violations = Vec::new();
    update_violations(&mut violations, &initial, baseline, policy);
    let mut final_snapshot = None;
    while !violations.is_empty() && !cancelled() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining.min(Duration::from_millis(100)));
        if cancelled() {
            break;
        }
        // A final probe at the end of the window can confirm recovery.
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
            state.competitors.value().map(|matches| !matches.is_empty()),
        ),
    ] {
        match failed {
            Some(true) if !violations.contains(&kind) => violations.push(kind),
            Some(false) => violations.retain(|violation| *violation != kind),
            _ => {}
        }
    }
}
