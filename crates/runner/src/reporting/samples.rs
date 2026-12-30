use super::{Run, non_null, trial_view};
use crate::{
    bench_error::{Error, Result},
    measurement::published_engine_metric,
    record::{BlockStatus, EnginePhase, ProviderIdentity, RunStatus, TrialRecord},
    suite::{AdapterKind, TrialKind},
};
use resut_bench_adapters::{Mode, Status};
use resut_bench_reporting::{Case, Distribution, Metric, Phase, Summary, Trial};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Key {
    pub case: Case,
    pub phase: Phase,
    pub metric: Metric,
}

#[derive(Default)]
pub(super) struct Samples {
    pub values: Vec<u64>,
    pub measurement: Option<Value>,
    pub mixed_definitions: bool,
    pub eligible: usize,
    pub excluded: usize,
    pub other_cpu_excluded: usize,
    pub missing: BTreeMap<String, usize>,
}

impl Samples {
    pub fn summarize(mut self, instance_id: String, key: Key) -> Summary {
        if self.mixed_definitions {
            self.missing.insert(
                "measurement definitions differ across eligible trials".into(),
                self.values.len(),
            );
            self.values.clear();
            self.measurement = None;
        }
        Summary {
            case: key.case,
            instance_id,
            phase: key.phase,
            metric: key.metric,
            measurement: self.measurement,
            eligible: self.eligible,
            excluded: self.excluded,
            other_cpu_excluded: (self.other_cpu_excluded > 0).then_some(self.other_cpu_excluded),
            missing: self.missing,
            distribution: Distribution::of(&self.values),
        }
    }

    pub(super) fn add(&mut self, metric: Option<Value>, eligible: bool) {
        if !eligible {
            self.excluded += 1;
            return;
        }
        self.eligible += 1;
        match metric {
            Some(mut metric) => {
                let fields = metric
                    .as_object_mut()
                    .expect("recorded metric is an object");
                let observation = fields.remove("observation").unwrap_or(Value::Null);
                if let Some(method) = observation.get("method") {
                    fields.insert("method".into(), method.clone());
                }
                if let Some(method) = fields.get_mut("method").and_then(Value::as_object_mut) {
                    method.remove("sample_count");
                }
                let status = observation
                    .get("status")
                    .or_else(|| observation.get("availability"))
                    .and_then(Value::as_str)
                    .unwrap_or("unavailable");
                if status == "measured"
                    && let Some(value) = measured_number(&observation["value"])
                {
                    if self
                        .measurement
                        .as_ref()
                        .is_some_and(|previous| *previous != metric)
                    {
                        self.mixed_definitions = true;
                    }
                    self.measurement.get_or_insert(metric);
                    self.values.push(value);
                } else {
                    let reason = observation["reason"]
                        .as_str()
                        .unwrap_or("no measured numeric value");
                    *self
                        .missing
                        .entry(format!("{status} · {reason}"))
                        .or_default() += 1;
                }
            }
            None => {
                *self
                    .missing
                    .entry("provider did not record this metric".into())
                    .or_default() += 1
            }
        }
    }
}

// The Engine observation schema uses JSON numbers, including integral floats for bytes.
fn measured_number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let value = value.as_f64()?;
        (value.fract() == 0.0 && (0.0..u64::MAX as f64).contains(&value)).then_some(value as u64)
    })
}

type BlockRetention = BTreeMap<(u32, u32, u32), bool>;

#[derive(Default)]
pub(super) struct Evidence {
    pub cases: BTreeMap<Case, BTreeMap<String, Vec<Trial>>>,
    pub groups: BTreeMap<(String, Key), Samples>,
    // Whether each otherwise usable block retained a non-warmup trial.
    pub cpu_blocks: BTreeMap<Option<Phase>, BlockRetention>,
    pub planned_cases: BTreeMap<(String, Phase), BTreeSet<Case>>,
}

impl Evidence {
    pub fn collect(run: &Run, include_trial_views: bool) -> Result<Self> {
        let mut evidence = Self::default();
        let workload = &run.suite.suite.workload;
        let staged = resut_bench_adapters::staged_model(&workload.model);
        let planned = run.planned_schedule();
        let case_for = |slot: &crate::suite::TrialSlot| -> Result<Case> {
            if slot.kind == TrialKind::ProcessCold {
                return Ok(Case {
                    prompt: None,
                    seed: None,
                });
            }
            let prompt = workload.prompts.get(slot.prompt_index).ok_or_else(|| {
                Error::new("integrity_failed", "scheduled prompt index is out of range")
            })?;
            Ok(Case {
                prompt: json!(prompt).as_str().map(str::to_owned),
                seed: Some(slot.seed),
            })
        };
        let providers: BTreeMap<_, _> = run
            .record
            .providers
            .iter()
            .map(|provider| (provider.instance_id.as_str(), provider))
            .collect();
        for block in &planned {
            let provider = providers
                .get(block.instance_id.as_str())
                .ok_or_else(|| Error::new("integrity_failed", "planned provider is missing"))?;
            for slot in &block.trials {
                let case = case_for(slot)?;
                evidence.cases.entry(case.clone()).or_default();
                if slot.kind != TrialKind::Warmup {
                    let phase = planned_phase(&slot.kind, provider.adapter, provider.mode);
                    evidence
                        .planned_cases
                        .entry((block.instance_id.clone(), phase))
                        .or_default()
                        .insert(case.clone());
                    let empty = expected_metrics(phase, provider.adapter, provider.mode);
                    for (metric, _) in empty {
                        evidence
                            .groups
                            .entry((
                                block.instance_id.clone(),
                                Key {
                                    case: case.clone(),
                                    phase,
                                    metric,
                                },
                            ))
                            .or_default();
                    }
                }
            }
        }
        let attempts: BTreeMap<_, _> = run
            .record
            .block_results
            .iter()
            .filter_map(|block| {
                run.record
                    .schedule
                    .get(block.block_index)
                    .map(|plan| ((plan.round, plan.position, block.attempt), block))
            })
            .collect();
        let schedule: BTreeMap<_, _> = run
            .record
            .schedule
            .iter()
            .map(|block| ((block.round, block.position), block))
            .collect();
        for trial in &run.record.trials {
            let coordinates = (trial.round, trial.position);
            let block = schedule
                .get(&coordinates)
                .filter(|block| block.instance_id == trial.instance_id)
                .ok_or_else(|| {
                    Error::new("integrity_failed", "trial has no matching scheduled block")
                })?;
            let slot = block
                .trials
                .get(trial.block_trial_index)
                .filter(|slot| slot.kind == trial.kind)
                .ok_or_else(|| {
                    Error::new("integrity_failed", "trial has no matching scheduled slot")
                })?;
            let provider = providers
                .get(trial.instance_id.as_str())
                .ok_or_else(|| Error::new("integrity_failed", "trial provider is missing"))?;
            let case = case_for(slot)?;
            let phase = trial_phase(trial, provider);
            let attempt = attempts.get(&(trial.round, trial.position, trial.block_attempt));
            let mut exclusions = Vec::new();
            if trial.warmup_excluded || trial.kind == TrialKind::Warmup {
                exclusions.push("warmup");
            }
            if trial.status != Status::Ok {
                exclusions.push("failed trial");
            }
            if !trial.setting_mismatches.is_empty() {
                exclusions.push("effective settings mismatch");
            }
            if trial.host_compromised {
                exclusions.push("compromised host state");
            }
            if let Some(attempt) = attempt {
                if attempt.status == BlockStatus::Compromised {
                    exclusions.push("compromised block");
                }
                if attempt.status != BlockStatus::Complete || attempt.excluded_from_statistics {
                    exclusions.push("excluded block attempt");
                }
            } else {
                exclusions.push("missing block attempt");
            }
            if phase == Phase::UnverifiedWarm {
                exclusions.push("Engine phase was not recorded");
            }
            if run.record.status == RunStatus::Invalidated {
                exclusions.push("invalidated run");
            }
            let cpu_exclusion = trial.other_cpu_exclusion(&run.record);
            let cpu_only = exclusions.is_empty() && cpu_exclusion.is_some();
            if exclusions.is_empty() && run.record.host_policy.maximum_other_cpu_percent.is_some() {
                for phase in [None, Some(phase)] {
                    *evidence
                        .cpu_blocks
                        .entry(phase)
                        .or_default()
                        .entry((trial.round, trial.position, trial.block_attempt))
                        .or_default() |= !cpu_only;
                }
            }
            if let Some(exclusion) = cpu_exclusion {
                exclusions.push(exclusion.reason());
            }
            let eligible = exclusions.is_empty();
            if include_trial_views {
                evidence
                    .cases
                    .entry(case.clone())
                    .or_default()
                    .entry(trial.instance_id.clone())
                    .or_default()
                    .push(trial_view(trial, phase, exclusions));
            }
            for (metric, observation) in trial_metrics(
                trial,
                phase,
                provider.adapter,
                provider.mode,
                staged.map(|model| model.steps),
            ) {
                let samples = evidence
                    .groups
                    .entry((
                        trial.instance_id.clone(),
                        Key {
                            case: case.clone(),
                            phase,
                            metric,
                        },
                    ))
                    .or_default();
                samples.other_cpu_excluded += usize::from(cpu_only);
                samples.add(observation, eligible);
            }
        }
        for samples in evidence.groups.values_mut() {
            if samples.eligible == 0 && samples.excluded == 0 {
                samples.missing.insert(
                    "no trial was recorded for this planned case and phase".into(),
                    1,
                );
            }
        }
        Ok(evidence)
    }
}

pub(super) fn trial_phase(trial: &TrialRecord, provider: &ProviderIdentity) -> Phase {
    match trial.engine_phase {
        Some(EnginePhase::ProcessCold) => Phase::ProcessCold,
        Some(EnginePhase::ModelCold | EnginePhase::ModelReload) => Phase::ModelCold,
        Some(EnginePhase::Warm) => Phase::Warm,
        Some(EnginePhase::FirstJob) => Phase::FirstJob,
        Some(EnginePhase::FollowUpJob) => Phase::FollowUpJob,
        None if provider.adapter == AdapterKind::ResutEngine => Phase::UnverifiedWarm,
        None => planned_phase(&trial.kind, provider.adapter, provider.mode),
    }
}

fn planned_phase(kind: &TrialKind, adapter: AdapterKind, mode: Mode) -> Phase {
    match kind {
        TrialKind::ProcessCold => Phase::ProcessCold,
        TrialKind::ModelCold => Phase::ModelCold,
        TrialKind::FirstJob => Phase::FirstJob,
        TrialKind::FollowUpJob => Phase::FollowUpJob,
        TrialKind::Cold => Phase::Cold,
        _ if adapter == AdapterKind::ResutEngine || mode == Mode::Resident => Phase::Warm,
        _ => Phase::PerInvocation,
    }
}

fn expected_metrics(phase: Phase, adapter: AdapterKind, mode: Mode) -> Vec<(Metric, &'static str)> {
    use Metric::*;
    let mut metrics = vec![(WallTime, "/wall_time")];
    if phase == Phase::ProcessCold {
        metrics.extend([
            (CliRss, "/memory/rss"),
            (CliPhysicalFootprint, "/memory/physical_footprint"),
        ]);
    } else if mode == Mode::Resident {
        metrics.extend([
            (DaemonRss, "/memory/rss"),
            (DaemonPhysicalFootprint, "/memory/physical_footprint"),
        ]);
        if adapter == AdapterKind::ResutEngine {
            metrics.extend([
                (CliRss, "/cli_memory/rss"),
                (CliPhysicalFootprint, "/cli_memory/physical_footprint"),
            ]);
            metrics.extend([
                (MlxPeakBytes, "mlx_peak_bytes"),
                (MlxActiveBytes, "mlx_active_bytes"),
                (MlxCachedBytes, "mlx_cached_bytes"),
            ]);
            if !phase.reads_weights_per_job() {
                metrics.push((EstimatedPeakBytes, "estimated_peak_bytes"));
            }
            if phase == Phase::ModelCold {
                metrics.push((MlxModelLoadPeakBytes, "mlx_model_load_peak_bytes"));
            }
            if phase.reads_weights_per_job() {
                metrics.extend([
                    (TextEncoding, "text_encoder"),
                    (FirstDenoisingStep, "denoising_step_01"),
                    (LaterDenoisingStepMean, ""),
                    (Decoding, "vae"),
                    (EngineRunTime, "run"),
                ]);
            }
        }
    } else {
        metrics.extend([
            (ProcessRss, "/memory/rss"),
            (ProcessPhysicalFootprint, "/memory/physical_footprint"),
        ]);
    }
    metrics
}

fn trial_metrics(
    trial: &TrialRecord,
    phase: Phase,
    adapter: AdapterKind,
    mode: Mode,
    steps: Option<u32>,
) -> Vec<(Metric, Option<Value>)> {
    let metrics = json!(trial.metrics);
    expected_metrics(phase, adapter, mode)
        .into_iter()
        .map(|(metric, pointer)| {
            if matches!(metric, Metric::LaterDenoisingStepMean) {
                return (
                    metric,
                    steps.and_then(|steps| later_denoising_mean(&metrics, steps)),
                );
            }
            let value = if pointer.starts_with('/') {
                metrics.pointer(pointer).and_then(non_null).cloned()
            } else {
                metrics["engine"].as_array().and_then(|measurements| {
                    measurements.iter().find_map(|measurement| {
                        let name = published_engine_metric(measurement["metric"].as_str()?);
                        (name == pointer
                            || (name == "stage_duration_ns" && measurement["stage"] == pointer))
                            .then(|| {
                                let mut measurement = measurement.clone();
                                measurement["metric"] = json!(name);
                                measurement
                            })
                    })
                })
            };
            (metric, value)
        })
        .collect()
}

fn later_denoising_mean(metrics: &Value, steps: u32) -> Option<Value> {
    let count = u128::from(steps - 1);
    let mut definition = None;
    let mut sum = 0u128;
    for step in 2..=steps {
        let stage = format!("denoising_step_{step:02}");
        let mut rows = metrics["engine"]
            .as_array()?
            .iter()
            .filter(|row| row["metric"] == "stage_duration_ns" && row["stage"] == stage);
        let mut row = rows.next()?.clone();
        if rows.next().is_some() || row["observation"]["availability"] != "measured" {
            return None;
        }
        sum += u128::from(measured_number(&row["observation"]["value"])?);
        row["observation"]["value"] = Value::Null;
        row["stage"] = json!(format!("denoising_step_02..{steps:02}"));
        if definition.get_or_insert_with(|| row.clone()) != &row {
            return None;
        }
    }
    let mut row = definition?;
    row["observation"]["value"] = json!(((sum + count / 2) / count) as u64);
    Some(row)
}
