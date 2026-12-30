use crate::{
    bench_error::{Error, Result},
    host::{Level, MemorySample, Recovery, RecoveryOutcome, Violation, violates_admission},
    record::{BlockStatus, RunRecord},
    store::Store,
    suite::{AdapterKind, LoadedSuite, STUDY_LABEL, TrialKind, hash, read_bounded},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecoveryPolicy {
    maximum_swap_increase_bytes: u64,
    minimum_free_memory_percent: u8,
    recovery_timeout_ms: u32,
}

impl RecoveryPolicy {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let bytes = read_bounded(path, 4096)?;
        let text =
            std::str::from_utf8(&bytes).map_err(|error| Error::invalid(error.to_string()))?;
        let policy: Self =
            toml::from_str(text).map_err(|error| Error::invalid(error.to_string()))?;
        if policy.minimum_free_memory_percent > 100
            || !(1..=300_000).contains(&policy.recovery_timeout_ms)
        {
            return Err(Error::invalid("invalid study replay policy"));
        }
        Ok(policy)
    }
}

#[derive(Serialize)]
struct RecoveryResult {
    recovered: Option<bool>,
    time_to_recovery_ms: Option<u64>,
}

fn replay(recovery: &Recovery, baseline: Option<u64>, policy: RecoveryPolicy) -> RecoveryResult {
    let window = u64::from(policy.recovery_timeout_ms);
    let observed = |sample: &MemorySample| {
        sample.recovered(
            baseline,
            policy.maximum_swap_increase_bytes,
            policy.minimum_free_memory_percent,
        )
    };
    let time_to_recovery_ms = recovery
        .samples
        .iter()
        .find(|sample| sample.elapsed_ms <= window && observed(sample) == Some(true))
        .map(|sample| sample.elapsed_ms);
    let recovered = if time_to_recovery_ms.is_some() {
        Some(true)
    } else if recovery.outcome != RecoveryOutcome::Interrupted
        && recovery.elapsed_ms >= window
        && recovery
            .samples
            .iter()
            .find(|sample| sample.elapsed_ms >= window)
            .and_then(observed)
            .is_some()
    {
        Some(false)
    } else {
        None
    };
    RecoveryResult {
        recovered,
        time_to_recovery_ms,
    }
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Serialize)]
struct Condition {
    suite_sha256: String,
    environment_sha256: String,
    instance: String,
    provider: String,
    build_id: String,
    models_in_epoch: Vec<String>,
}

#[derive(Serialize)]
struct BlockRow {
    run_id: String,
    block_index: usize,
    attempt: u32,
    round: u32,
    position: u32,
    preceding_instance: Option<String>,
    preceding_models_in_epoch: Option<Vec<String>>,
    status: BlockStatus,
    baseline_swap_bytes: Option<u64>,
    starting_swap_bytes: Option<u64>,
    peak_swap_growth_bytes: Option<u64>,
    post_teardown_swap_delta_from_baseline_bytes: Option<i128>,
    post_teardown_swap_delta_from_block_start_bytes: Option<i128>,
    minimum_free_memory_percent: Option<u32>,
    maximum_pressure: Option<Level>,
    in_block_samples: usize,
    recovery_samples: usize,
    recovery_elapsed_ms: Option<u64>,
    recovery_outcome: Option<RecoveryOutcome>,
    recovered: Option<bool>,
    time_to_recovery_ms: Option<u64>,
    replay: Option<RecoveryResult>,
    boundary_control_violation: bool,
    host_violations_before: Vec<Vec<Violation>>,
    host_violations_after: Vec<Vec<Violation>>,
}

fn repeatability(rows: &[BlockRow], outcome: impl Fn(&BlockRow) -> Option<bool>) -> Value {
    let mut yes = 0;
    let mut no = 0;
    let mut unknown = 0;
    let mut excluded = 0;
    for row in rows {
        if row.status != BlockStatus::Complete || row.boundary_control_violation {
            excluded += 1;
            continue;
        }
        match outcome(row) {
            Some(true) => yes += 1,
            Some(false) => no += 1,
            None => unknown += 1,
        }
    }
    let pattern = match (yes, no, unknown) {
        (1.., 1.., _) => "mixed",
        (3.., 0, 0) => "repeated_recovery",
        (0, 3.., 0) => "repeated_failure",
        _ => "insufficient_evidence",
    };
    json!({"recovered": yes, "not_recovered": no, "unknown": unknown, "excluded": excluded,
           "pattern": pattern})
}

pub(crate) fn analyze(
    store: &Store,
    ids: &[String],
    policy: Option<RecoveryPolicy>,
) -> Result<Value> {
    let mut groups = BTreeMap::<Condition, Vec<BlockRow>>::new();
    let mut runs = Vec::new();
    let mut seen = BTreeSet::new();
    let mut revision = 1;
    for id in ids {
        if !seen.insert(id) {
            return Err(Error::invalid("duplicate observation study run"));
        }
        let record = store.show(id)?;
        if !record.host_policy.study() {
            return Err(Error::invalid(format!("{id} is not an observation study")));
        }
        let loaded = LoadedSuite::parse(
            store.read_object(&record.suite)?,
            Some(&record.suite.sha256),
        )?;
        collect(&record, &loaded, policy, &mut groups)?;
        let mut row = json!({
            "run_id": id, "status": record.status, "failure": record.failure,
            "suite_sha256": record.suite.sha256, "suite_source": record.suite_source,
            "environment": record.environment, "host_policy": record.host_policy,
            "host_baseline": record.host_baseline,
            "providers": record.providers, "scheduled_blocks": record.schedule.len(),
            "planned_blocks": loaded.suite.schedule().len(),
        });
        if let Some(other_cpu) = crate::reporting::other_cpu_summary(&record, None) {
            revision = 2;
            row["other_cpu"] = json!(other_cpu);
        }
        runs.push(row);
    }
    let tables: Vec<_> = groups.into_iter().map(|(condition, blocks)| {
        json!({
            "condition": condition,
            "repeatability": repeatability(&blocks, |row| row.recovered),
            "replay_repeatability": policy.map(|_| {
                repeatability(&blocks, |row| row.replay.as_ref().and_then(|result| result.recovered))
            }),
            "blocks": blocks,
        })
    }).collect();
    Ok(json!({
        "study_revision": revision, "label": STUDY_LABEL,
        "replay_policy": policy, "runs": runs, "tables": tables,
    }))
}

fn collect(
    run: &RunRecord,
    loaded: &LoadedSuite,
    policy: Option<RecoveryPolicy>,
    groups: &mut BTreeMap<Condition, Vec<BlockRow>>,
) -> Result<()> {
    let suite = &loaded.suite;
    let baseline = run.host_baseline.swap_used.value().copied();
    let environment_sha256 = hash(&serde_json::to_vec(&run.environment)?);
    let models = |index: usize| {
        run.schedule[index]
            .trials
            .iter()
            .filter(|slot| slot.kind != TrialKind::ProcessCold)
            .map(|slot| suite.workload(slot.alternate).model.clone())
            .collect::<Vec<_>>()
    };
    for block in &run.block_results {
        let plan = run
            .schedule
            .get(block.block_index)
            .ok_or_else(|| Error::new("integrity_failed", "study block missing from schedule"))?;
        let provider = run
            .providers
            .iter()
            .find(|provider| provider.instance_id == plan.instance_id)
            .ok_or_else(|| {
                Error::new("integrity_failed", "study block has no provider identity")
            })?;
        let provider_name = match provider.adapter {
            AdapterKind::ResutEngine => "resut-engine",
            AdapterKind::Mflux => "mflux",
            AdapterKind::Diffusers => "diffusers",
            AdapterKind::Mock => "mock",
        };
        let condition = Condition {
            suite_sha256: loaded.digest.clone(),
            environment_sha256: environment_sha256.clone(),
            instance: plan.instance_id.clone(),
            provider: provider_name.into(),
            build_id: provider.build_id.clone(),
            models_in_epoch: models(block.block_index),
        };
        let preceding = block.block_index.checked_sub(1);
        let starting = block
            .host_samples
            .first()
            .and_then(|sample| sample.swap_used.value())
            .copied();
        let peak = block
            .host_samples
            .iter()
            .filter_map(|sample| sample.swap_used.value())
            .max()
            .copied();
        let recovery = block.recovery.as_ref();
        let post = recovery.and_then(|r| r.samples.first()?.swap_used.value().copied());
        let delta = |origin: Option<u64>| {
            post.zip(origin)
                .map(|(after, before)| i128::from(after) - i128::from(before))
        };
        let boundary_control_violation = block
            .host_before
            .iter()
            .chain(&block.host_after)
            .any(|check| violates_admission(&check.violations, &run.host_policy));
        groups.entry(condition).or_default().push(BlockRow {
            run_id: run.run_id.clone(),
            block_index: block.block_index,
            attempt: block.attempt,
            round: plan.round,
            position: plan.position,
            preceding_instance: preceding.map(|index| run.schedule[index].instance_id.clone()),
            preceding_models_in_epoch: preceding.map(models),
            status: block.status,
            baseline_swap_bytes: baseline,
            starting_swap_bytes: starting,
            peak_swap_growth_bytes: peak
                .zip(starting)
                .map(|(peak, before)| peak.saturating_sub(before)),
            post_teardown_swap_delta_from_baseline_bytes: delta(baseline),
            post_teardown_swap_delta_from_block_start_bytes: delta(starting),
            minimum_free_memory_percent: block
                .host_samples
                .iter()
                .filter_map(|sample| sample.free_memory.value())
                .min()
                .copied(),
            maximum_pressure: block
                .host_samples
                .iter()
                .filter_map(|sample| sample.pressure.value())
                .max()
                .copied(),
            in_block_samples: block.host_samples.len(),
            recovery_samples: recovery.map_or(0, |r| r.samples.len()),
            recovery_elapsed_ms: recovery.map(|r| r.elapsed_ms),
            recovery_outcome: recovery.map(|r| r.outcome),
            recovered: recovery.and_then(|r| match r.outcome {
                RecoveryOutcome::Recovered => Some(true),
                RecoveryOutcome::WindowExpired => Some(false),
                RecoveryOutcome::Unavailable | RecoveryOutcome::Interrupted => None,
            }),
            time_to_recovery_ms: recovery.and_then(|r| r.time_to_recovery_ms),
            replay: recovery
                .zip(policy)
                .map(|(r, policy)| replay(r, baseline, policy)),
            boundary_control_violation,
            host_violations_before: block
                .host_before
                .iter()
                .map(|check| check.violations.clone())
                .collect(),
            host_violations_after: block
                .host_after
                .iter()
                .map(|check| check.violations.clone())
                .collect(),
        });
    }
    Ok(())
}
