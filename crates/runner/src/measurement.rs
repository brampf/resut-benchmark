use crate::bench_error::{Error, Result as BenchResult};
use resut_bench_adapters::{GenerationMeasurements, MemoryCounters, Mode, TrialMemory};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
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
    Count,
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
    ProcPidRusageCpuTime,
    HostCpuLoadInfoAndProcPidRusage,
    EngineResult,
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
    BusyCpuTimeMinusOwned,
    CpuTimeDelta {
        target_window_ms: u32,
    },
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(required, !default, !skip_serializing_if)]
    pub(crate) other_cpu_percent: Option<Metric<f64>>,
    memory: ProcessMemory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cli_memory: Option<ProcessMemory>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    engine: Vec<EngineMeasurement>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct EngineMeasurement {
    metric: String,
    unit: Unit,
    source: Source,
    engine_source: String,
    scope: EngineScope,
    stage: Option<String>,
    observation: serde_json::Value,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum EngineScope {
    Job,
    ModelLoad,
    EndOfJob,
    Admission,
}

pub(crate) fn published_engine_metric(metric: &str) -> &str {
    match metric {
        "mlx_cache_bytes" => "mlx_cached_bytes",
        _ => metric,
    }
}

impl TrialMetrics {
    pub(crate) fn evidence(&self, resident_engine: bool) -> BenchResult<Vec<Value>> {
        let mut measurements = vec![self.wall_time.evidence("wall_time")?];
        let (rss, footprint) = if resident_engine {
            ("daemon_rss", "daemon_physical_footprint")
        } else {
            ("process_rss", "process_physical_footprint")
        };
        measurements.push(self.memory.rss.evidence(rss)?);
        measurements.push(self.memory.physical_footprint.evidence(footprint)?);
        if let Some(cli) = &self.cli_memory {
            measurements.push(cli.rss.evidence("cli_rss")?);
            measurements.push(cli.physical_footprint.evidence("cli_physical_footprint")?);
        }
        measurements.extend(self.engine.iter().map(|engine| {
            json!({
                "metric": published_engine_metric(&engine.metric),
                "unit": engine.unit,
                "source": engine.engine_source,
                "stage": engine.stage,
                "observation": engine.observation,
            })
        }));
        Ok(measurements)
    }

    pub fn new(measurements: Option<GenerationMeasurements>, mode: Mode, interval_ms: u32) -> Self {
        let method = |sample_count, target_interval_ms| Method::SampledPeak {
            sample_count,
            target_interval_ms,
        };
        let (elapsed, memory, other_cpu) = match measurements {
            Some(measurements) => {
                let memory = match measurements.memory {
                    TrialMemory::HighWater(counters) => ProcessMemory::high_water(counters),
                    TrialMemory::Sampled(samples) => ProcessMemory::new(
                        samples.peaks,
                        method(samples.sample_count, samples.interval.as_millis() as u32),
                    ),
                };
                (
                    Ok(nanos(measurements.wall_time)),
                    memory,
                    measurements.other_cpu_percent,
                )
            }
            None => {
                let reason = "generation did not start";
                let counters = MemoryCounters::unavailable(reason);
                let method = match mode {
                    Mode::PerInvocation => Method::HighWater,
                    Mode::Resident => method(0, interval_ms),
                };
                (
                    Err(reason.into()),
                    ProcessMemory::new(counters, method),
                    Err(reason.into()),
                )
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
            other_cpu_percent: Some(Metric::other_cpu(other_cpu)),
            memory,
            cli_memory: None,
            engine: Vec::new(),
        }
    }

    pub fn engine(
        mut self,
        cli_memory: Option<MemoryCounters>,
        measurements: Vec<serde_json::Value>,
    ) -> Self {
        self.cli_memory = cli_memory.map(ProcessMemory::high_water);
        self.engine = measurements
            .into_iter()
            .map(|value| {
                let metric = value["metric"]
                    .as_str()
                    .expect("validated Engine metric name");
                EngineMeasurement {
                    metric: metric.into(),
                    unit: match metric {
                        "stage_duration_ns" => Unit::Nanoseconds,
                        "model_cache_hit" => Unit::Count,
                        _ => Unit::Bytes,
                    },
                    source: Source::EngineResult,
                    engine_source: value["source"]
                        .as_str()
                        .expect("validated Engine source")
                        .into(),
                    scope: match metric {
                        "estimated_peak_bytes" => EngineScope::Admission,
                        "mlx_model_load_peak_bytes" => EngineScope::ModelLoad,
                        "mlx_active_bytes" | "mlx_cache_bytes" => EngineScope::EndOfJob,
                        _ => EngineScope::Job,
                    },
                    stage: value["stage"].as_str().map(str::to_owned),
                    observation: value["observation"].clone(),
                }
            })
            .collect();
        self
    }
}

impl Metric<f64> {
    pub(crate) fn other_cpu(result: Result<f64, String>) -> Self {
        Self::from_result(
            result,
            Unit::Percent,
            Source::HostCpuLoadInfoAndProcPidRusage,
            Scope::System,
            Method::BusyCpuTimeMinusOwned,
        )
    }
}

impl Metric<u64> {
    fn evidence(&self, name: &str) -> BenchResult<Value> {
        let method = || match (self.scope, self.method) {
            (Scope::Generation, Method::Elapsed) => {
                Ok(json!({"aggregation":"duration", "clock":"host_monotonic"}))
            }
            (Scope::Process, Method::HighWater) => {
                Ok(json!({"aggregation":"high_water", "clock":"none"}))
            }
            (
                Scope::Process,
                Method::SampledPeak {
                    sample_count,
                    target_interval_ms,
                },
            ) => Ok(json!({
                "aggregation":"sampled_peak", "clock":"host_monotonic",
                "sample_count":sample_count,
                "target_interval_ns":u64::from(target_interval_ms) * 1_000_000,
            })),
            _ => Err(Error::new(
                "invalid_bundle",
                "unsupported trial measurement method or scope",
            )),
        };
        let observation = match &self.observation {
            Observation::Measured { value } => {
                json!({"availability":"measured", "value":value, "method":method()?})
            }
            Observation::Estimated { value, reason } => {
                json!({"availability":"estimated", "value":value, "method":method()?, "reason":reason})
            }
            Observation::Unavailable { reason, .. } => {
                json!({"availability":"unavailable", "value":null, "reason":reason})
            }
        };
        Ok(
            json!({"metric":name, "unit":self.unit, "source":self.source, "observation":observation}),
        )
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}
