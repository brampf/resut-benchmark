use super::{Run, samples::Samples};
use crate::{
    record::{BlockResult, EnginePhase, ProviderIdentity, RunStatus, TrialRecord},
    suite::{AdapterKind, Block, TrialKind},
};
use resut_bench_adapters::Status;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const ENGINE_LIFETIME_COVERAGE: &str = "One Engine daemon lifetime maximum per block, from daemon startup to the reading immediately before stop";

pub(super) struct Footprint {
    pub samples: Samples,
    pub coverage: &'static str,
    pub sampled: bool,
}

pub(super) fn block_footprint(run: &Run, provider: &ProviderIdentity) -> Footprint {
    let engine = provider.adapter == AdapterKind::ResutEngine;
    let blocks = || {
        run.eligible_blocks().filter_map(|block| {
            let plan = run.record.schedule.get(block.block_index)?;
            (plan.instance_id == provider.instance_id
                && run.record.status != RunStatus::Invalidated)
                .then_some((block, plan))
        })
    };
    // A lifetime maximum or a maximum over the block cannot be recomputed
    // from just the clean trials without changing its coverage.
    let excluded: std::collections::BTreeSet<_> = run
        .record
        .trials
        .iter()
        .filter(|trial| {
            trial.instance_id == provider.instance_id
                && trial.other_cpu_exclusion(&run.record).is_some()
        })
        .map(|trial| (trial.round, trial.position, trial.block_attempt))
        .collect();
    let mut clean: Vec<_> = blocks().collect();
    let before = clean.len();
    clean.retain(|(block, plan)| !excluded.contains(&(plan.round, plan.position, block.attempt)));
    let excluded_count = before - clean.len();
    let mut lifetime = Samples {
        other_cpu_excluded: excluded_count,
        ..Samples::default()
    };
    if engine {
        for (block, _) in &clean {
            let observation = json!(block.lifetime_memory);
            lifetime.add(
                observation
                    .get("physical_footprint")
                    .filter(|metric| is_lifetime_footprint(metric))
                    .cloned(),
                true,
            );
        }
        if lifetime.values.len() >= 2 && !lifetime.mixed_definitions {
            return Footprint {
                samples: lifetime,
                coverage: ENGINE_LIFETIME_COVERAGE,
                sampled: false,
            };
        }
    }

    let trials: BTreeMap<_, _> = run
        .record
        .trials
        .iter()
        .map(|trial| (trial.trial_id, trial))
        .collect();
    let mut peaks = Samples {
        other_cpu_excluded: excluded_count,
        ..Samples::default()
    };
    for (block, plan) in clean {
        let interval = engine.then_some(run.suite.suite.sample_interval_ms);
        peaks.add(generation_peak(block, plan, &trials, interval), true);
    }
    if !engine {
        return Footprint {
            samples: peaks,
            coverage: "Maximum of all MFLUX process lifetime peaks in each block, including warmups, startup, model load, quantization and generation",
            sampled: false,
        };
    }
    if peaks.values.len() > lifetime.values.len() && !peaks.mixed_definitions {
        Footprint {
            samples: peaks,
            coverage: "Maximum of Engine daemon sampled peaks across model-cold, warmup and warm generations in each block",
            sampled: true,
        }
    } else {
        Footprint {
            samples: lifetime,
            coverage: ENGINE_LIFETIME_COVERAGE,
            sampled: false,
        }
    }
}

fn generation_peak(
    block: &BlockResult,
    plan: &Block,
    trials: &BTreeMap<u32, &TrialRecord>,
    sample_interval: Option<u32>,
) -> Option<Value> {
    let mut peak = None;
    for (index, slot) in plan.trials.iter().enumerate() {
        if slot.kind == TrialKind::ProcessCold {
            continue;
        }
        let trial = trials.get(&(block.first_trial_id + index as u32))?;
        if trial.block_attempt != block.attempt
            || trial.block_trial_index != index
            || trial.instance_id != plan.instance_id
            || trial.round != plan.round
            || trial.position != plan.position
            || trial.kind != slot.kind
            || trial.status != Status::Ok
            || !trial.setting_mismatches.is_empty()
            || trial.host_compromised
            || (sample_interval.is_some()
                && !matches!(
                    trial.engine_phase,
                    Some(EnginePhase::ModelCold | EnginePhase::ModelReload | EnginePhase::Warm)
                ))
        {
            return None;
        }
        let metrics = json!(trial.metrics);
        let metric = metrics.pointer("/memory/physical_footprint")?;
        let expected = match sample_interval {
            Some(interval) => {
                metric["source"] == "proc_pid_rusage_phys_footprint"
                    && metric["method"]["kind"] == "sampled_peak"
                    && metric["method"]["target_interval_ms"] == interval
                    && metric["method"]["sample_count"]
                        .as_u64()
                        .is_some_and(|count| count > 0)
            }
            None => is_lifetime_footprint(metric),
        };
        if !expected || metric["observation"]["status"] != "measured" {
            return None;
        }
        let value = metric["observation"]["value"].as_u64()?;
        if peak.as_ref().is_none_or(|(maximum, _)| value > *maximum) {
            peak = Some((value, metric.clone()));
        }
    }
    peak.map(|(_, metric)| metric)
}

fn is_lifetime_footprint(metric: &Value) -> bool {
    metric["source"] == "proc_pid_rusage_lifetime_max_phys_footprint"
        && metric["method"]["kind"] == "high_water"
}
