use resut_bench_adapters::{GenerationMeasurements, MemoryCounters, Mode, TrialMemory};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Observation<T> {
    Measured { value: T },
    Estimated { value: T, reason: String },
    Unavailable { value: (), reason: String },
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Metric<T> {
    pub observation: Observation<T>,
    unit: Unit,
    source: Source,
    scope: Scope,
    method: Method,
}

impl<T> Metric<T> {
    pub fn from_result(
        result: Result<T, String>,
        unit: Unit,
        source: Source,
        scope: Scope,
        method: Method,
    ) -> Self {
        let observation = match result {
            Ok(value) => Observation::Measured { value },
            Err(reason) => Observation::Unavailable { value: (), reason },
        };
        Self::new(observation, unit, source, scope, method)
    }

    pub fn new(
        observation: Observation<T>,
        unit: Unit,
        source: Source,
        scope: Scope,
        method: Method,
    ) -> Self {
        Self {
            observation,
            unit,
            source,
            scope,
            method,
        }
    }

    pub fn value(&self) -> Option<&T> {
        match &self.observation {
            Observation::Measured { value } | Observation::Estimated { value, .. } => Some(value),
            Observation::Unavailable { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unit {
    Bytes,
    Nanoseconds,
    Percent,
    Level,
    ProcessList,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Source {
    HostMonotonicClock,
    Wait4RuMaxrss,
    ProcPidRusageResidentSize,
    ProcPidRusagePhysFootprint,
    ProcPidRusageLifetimeMaxPhysFootprint,
    MemorystatusPressureSysctl,
    MemorystatusGetLevel,
    SwapUsageSysctl,
    IopmThermalWarningLevel,
    LibprocProcessNames,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Scope {
    Generation,
    Process,
    System,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Method {
    Elapsed,
    HighWater,
    SampledPeak {
        sample_count: u64,
        target_interval_ms: u32,
    },
    Snapshot,
    NameMatch,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProcessMemory {
    rss: Metric<u64>,
    physical_footprint: Metric<u64>,
}

impl ProcessMemory {
    pub fn high_water(counters: MemoryCounters) -> Self {
        Self::new(counters, Method::HighWater)
    }

    fn new(counters: MemoryCounters, method: Method) -> Self {
        let (rss_source, footprint_source) = if matches!(method, Method::SampledPeak { .. }) {
            (
                Source::ProcPidRusageResidentSize,
                Source::ProcPidRusagePhysFootprint,
            )
        } else {
            (
                Source::Wait4RuMaxrss,
                Source::ProcPidRusageLifetimeMaxPhysFootprint,
            )
        };
        Self {
            rss: Metric::from_result(
                counters.rss_bytes,
                Unit::Bytes,
                rss_source,
                Scope::Process,
                method,
            ),
            physical_footprint: Metric::from_result(
                counters.footprint_bytes,
                Unit::Bytes,
                footprint_source,
                Scope::Process,
                method,
            ),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrialMetrics {
    wall_time: Metric<u64>,
    memory: ProcessMemory,
}

impl TrialMetrics {
    pub fn new(measurements: Option<GenerationMeasurements>, mode: Mode, interval_ms: u32) -> Self {
        let method = |sample_count, target_interval_ms| Method::SampledPeak {
            sample_count,
            target_interval_ms,
        };
        let (elapsed, memory) = match measurements {
            Some(measurements) => {
                let memory = match measurements.memory {
                    TrialMemory::HighWater(counters) => ProcessMemory::high_water(counters),
                    TrialMemory::Sampled(samples) => ProcessMemory::new(
                        samples.peaks,
                        method(samples.sample_count, samples.interval.as_millis() as u32),
                    ),
                };
                (Ok(nanos(measurements.wall_time)), memory)
            }
            None => {
                let reason = "generation did not start";
                let counters = MemoryCounters::unavailable(reason);
                let method = match mode {
                    Mode::PerInvocation => Method::HighWater,
                    Mode::Resident => method(0, interval_ms),
                };
                (Err(reason.into()), ProcessMemory::new(counters, method))
            }
        };
        Self {
            wall_time: Metric::from_result(
                elapsed,
                Unit::Nanoseconds,
                Source::HostMonotonicClock,
                Scope::Generation,
                Method::Elapsed,
            ),
            memory,
        }
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}
