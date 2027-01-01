use super::{
    INCOMPLETE_BALANCE, OTHER_CPU_UNBALANCED, PRECISION_TRADE_OFF, Run, STAGED_PROCESS_MEMORY,
    SWIFT_ARITHMETIC, SWIFT_MEMORY, engine_version,
    footprint::block_footprint,
    identity, image_comparison, mixed_weight_loading, other_cpu_summary, same,
    samples::{Evidence, Key, Samples},
    swift,
};
use crate::{
    bench_error::{Error, Result},
    record::{OTHER_CPU_RUN_REVISION, ProviderIdentity, RunRecord},
    store::Store,
    suite::{AdapterKind, Category, STUDY_LABEL},
    thresholds::{ThresholdCommitment, ThresholdFile},
};
use resut_bench_reporting::{
    Bootstrap, Case, Estimate, Identity, Metric, OtherCpuSummary, Phase, Verdict,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) enum Selection {
    Within {
        run: String,
        baseline: String,
        candidate: String,
    },
    Cross {
        baseline_run: String,
        candidate_run: String,
        baseline: Option<String>,
        candidate: Option<String>,
        allow_incompatible: bool,
    },
}

#[derive(Serialize)]
pub(crate) struct Comparison {
    comparison_revision: u8,
    kind: &'static str,
    baseline: Side,
    candidate: Side,
    comparability_override: bool,
    compatibility_issues: Vec<&'static str>,
    same_commit_instrumentation_pair: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    thresholds: Option<ThresholdFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commitment: Option<ThresholdCommitment>,
    candidate_first_measured_at_unix_ms: u64,
    bootstrap: Bootstrap,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison_label: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    metrics: Vec<MetricVerdict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_review: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    images: Option<Vec<image_comparison::ImageComparison>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    process_memory_note: Option<&'static str>,
}

#[derive(Serialize)]
struct Side {
    run_id: String,
    identity: Identity,
    suite_sha256: String,
    category: Category,
    comparability: Vec<String>,
    environment: Value,
    workload: Value,
    host_policy: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    other_cpu: Option<Vec<OtherCpuSummary>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine: Option<EngineEvidence>,
}

#[derive(Serialize)]
struct EngineEvidence {
    version: Value,
    optimizations: Option<Value>,
}

impl Side {
    fn new(run: &Run, provider: &ProviderIdentity) -> Result<Self> {
        let suite = &run.suite.suite;
        let instance = suite
            .providers
            .iter()
            .find(|instance| instance.id == provider.instance_id)
            .ok_or_else(|| {
                Error::new(
                    "integrity_failed",
                    "selected provider is missing from immutable suite",
                )
            })?;
        let mut workload = serde_json::to_value(&suite.workload)?;
        if instance.settings.precision.is_some() {
            workload["profile"] = serde_json::json!("optimized");
            workload["precision"] = serde_json::json!(instance.precision(&suite.workload));
        }
        let mut comparability = run.labels();
        let host_excluded = run
            .record
            .trials
            .iter()
            .filter(|trial| {
                trial.instance_id == provider.instance_id && trial.refused_teardown(&run.record)
            })
            .count();
        if host_excluded > 0 {
            comparability.push(format!("compromised host state · {host_excluded}"));
        }
        if workload["precision"] == "u8" {
            let scope = match provider.adapter {
                AdapterKind::ResutEngine => "Engine 8-bit · eligible denoiser weights only",
                AdapterKind::Mflux => {
                    "MFLUX 8-bit · broader component coverage than Engine's denoiser-only mode"
                }
                _ => {
                    return Err(Error::new(
                        "integrity_failed",
                        "unexpected adapter for u8 workload",
                    ));
                }
            };
            comparability.push(scope.into());
        }
        Ok(Self {
            run_id: run.record.run_id.clone(),
            identity: identity(provider),
            suite_sha256: run.record.suite.sha256.clone(),
            category: run.record.comparison_category,
            environment: serde_json::json!(run.record.environment),
            workload,
            host_policy: serde_json::json!(run.record.host_policy),
            other_cpu: other_cpu_summary(&run.record, Some(&provider.instance_id)),
            comparability,
            engine: None,
        })
    }
}

#[derive(Serialize)]
struct MetricVerdict {
    case: Case,
    phase: Phase,
    metric: Metric,
    #[serde(skip_serializing_if = "Option::is_none")]
    relative_budget: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline_phase: Option<Phase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    candidate_phase: Option<Phase>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline_coverage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    candidate_coverage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comparison_note: Option<&'static str>,
    baseline_measurement: Option<Value>,
    candidate_measurement: Option<Value>,
    #[serde(flatten)]
    estimate: Estimate,
}

pub(crate) fn compare(
    store: &Store,
    selection: Selection,
    path: Option<&Path>,
) -> Result<Comparison> {
    let (baseline_id, candidate_id, baseline, candidate, allow_incompatible) = match &selection {
        Selection::Within {
            run,
            baseline,
            candidate,
        } => (
            run,
            run,
            Some(baseline.as_str()),
            Some(candidate.as_str()),
            false,
        ),
        Selection::Cross {
            baseline_run,
            candidate_run,
            baseline,
            candidate,
            allow_incompatible,
        } => {
            if baseline_run == candidate_run {
                return Err(Error::new(
                    "invalid_comparison",
                    "use --run for two instances of one run",
                ));
            }
            (
                baseline_run,
                candidate_run,
                baseline.as_deref(),
                candidate.as_deref(),
                *allow_incompatible,
            )
        }
    };
    let baseline_run = Run::load(store, baseline_id)?;
    let other_run = (baseline_id != candidate_id)
        .then(|| Run::load(store, candidate_id))
        .transpose()?;
    let candidate_run = other_run.as_ref().unwrap_or(&baseline_run);
    if baseline_run.record.host_policy.study() || candidate_run.record.host_policy.study() {
        return Err(Error::new("invalid_comparison", STUDY_LABEL));
    }
    let baseline = select(&baseline_run.record, baseline, "baseline")?;
    let candidate = select(&candidate_run.record, candidate, "candidate")?;
    if other_run.is_none() && baseline.instance_id == candidate.instance_id {
        return Err(Error::new(
            "invalid_comparison",
            "comparison requires two different instances",
        ));
    }

    let modern = baseline_run.record.run_revision >= 6
        && candidate_run.record.run_revision >= 6
        && baseline.adapter == AdapterKind::ResutEngine
        && candidate.adapter == AdapterKind::ResutEngine;
    if path.is_none() && !modern {
        return Err(Error::new(
            "invalid_comparison",
            "--descriptive requires two Resut Engine instances with run revision 6 or later",
        ));
    }
    let threshold_input = path.map(ThresholdFile::read).transpose()?;
    let first = first_measurement(&candidate_run.record, candidate)?;
    let (file, commitment, thresholds) = if let Some((file, thresholds)) = threshold_input {
        let commitment = verify_commitment(store, candidate_run, &file.sha256, first)?;
        (Some(file), Some(commitment), Some(thresholds))
    } else {
        (None, None, None)
    };
    let mut compatibility_issues = other_run.as_ref().map_or_else(Vec::new, |other| {
        compatibility(&baseline_run, other, baseline, candidate)
    });
    let mut balance_issue = None;
    for run in std::iter::once(&baseline_run).chain(&other_run) {
        if run.record.providers.len() < 2 || run.balanced() {
            continue;
        }
        // Keep counts visible but withhold relative results after a host exclusion.
        if run
            .record
            .trials
            .iter()
            .any(|trial| trial.refused_teardown(&run.record))
        {
            balance_issue = Some(INCOMPLETE_BALANCE);
        } else if &run.record.run_id == baseline_id {
            return Err(Error::new(
                "incompatible_comparison",
                "a single-order or unbalanced multi-instance run is ineligible as a baseline",
            ));
        } else {
            compatibility_issues.push("candidate multi-instance schedule is unbalanced");
        }
    }
    let instrumentation = instrumentation_pair(baseline, candidate);
    if (matches!(
        baseline_run.record.comparison_category,
        Category::InstrumentationOverhead
    ) || matches!(
        candidate_run.record.comparison_category,
        Category::InstrumentationOverhead
    )) && !instrumentation
    {
        compatibility_issues.push("instrumentation requires the same Engine commit, lock, toolchain, resources, build settings and an instrumentation variant or feature change");
    }
    if !compatibility_issues.is_empty() && !allow_incompatible {
        return Err(Error::new(
            "incompatible_comparison",
            compatibility_issues.join(", "),
        ));
    }

    let baseline_evidence = Evidence::collect(&baseline_run, modern)?;
    let other_evidence = other_run
        .as_ref()
        .map(|run| Evidence::collect(run, modern))
        .transpose()?;
    let candidate_evidence = other_evidence.as_ref().unwrap_or(&baseline_evidence);
    let bootstrap = Bootstrap::default();
    let mut metrics = Vec::new();
    let missing = Samples::default();
    let mut baseline_side = Side::new(&baseline_run, baseline)?;
    let mut candidate_side = Side::new(candidate_run, candidate)?;
    let baseline_unbalanced = baseline_run.cpu_unbalanced(&baseline_evidence, None);
    let candidate_unbalanced = candidate_run.cpu_unbalanced(candidate_evidence, None);
    for (side, unbalanced) in [
        (&mut baseline_side, baseline_unbalanced),
        (&mut candidate_side, candidate_unbalanced),
    ] {
        if unbalanced {
            side.comparability.push(OTHER_CPU_UNBALANCED.into());
        }
    }
    let balance_issue = balance_issue
        .or((baseline_unbalanced || candidate_unbalanced).then_some(OTHER_CPU_UNBALANCED));
    let trade_off = baseline_side.workload["precision"] != candidate_side.workload["precision"];
    let baseline_workload = &baseline_run.suite.suite.workload;
    let candidate_workload = &candidate_run.suite.suite.workload;
    let mixed_process_accounting = modern
        && resut_bench_adapters::reads_weights_per_job(&baseline_workload.model)
        && resut_bench_adapters::reads_weights_per_job(&candidate_workload.model)
        && mixed_weight_loading([baseline, candidate].into_iter().filter_map(engine_version));
    let has_swift = swift(baseline) || swift(candidate);
    let process_note = if engine_version(baseline).is_some()
        && engine_version(candidate).is_some()
        && swift(baseline) != swift(candidate)
    {
        Some(SWIFT_MEMORY)
    } else {
        mixed_process_accounting.then_some(STAGED_PROCESS_MEMORY)
    };
    if has_swift {
        for side in [&mut baseline_side, &mut candidate_side] {
            side.comparability
                .extend([SWIFT_ARITHMETIC.into(), SWIFT_MEMORY.into()]);
        }
    }
    let images = if modern {
        let engine = |provider: &ProviderIdentity, evidence: &Evidence| -> Result<EngineEvidence> {
            Ok(EngineEvidence {
                version: serde_json::json!(engine_version(provider)),
                optimizations: image_comparison::optimizations(
                    &evidence.cases,
                    &provider.instance_id,
                )?,
            })
        };
        let a = engine(baseline, &baseline_evidence)?;
        let b = engine(candidate, candidate_evidence)?;
        baseline_side.engine = Some(a);
        candidate_side.engine = Some(b);
        let dimensions = (
            (baseline_workload.width, baseline_workload.height),
            (candidate_workload.width, candidate_workload.height),
        );
        let mut images = Vec::new();
        for case in image_comparison::cases(&baseline_evidence.cases, &candidate_evidence.cases) {
            let a = baseline_evidence
                .cases
                .get(&case)
                .and_then(|instances| instances.get(&baseline.instance_id));
            let b = candidate_evidence
                .cases
                .get(&case)
                .and_then(|instances| instances.get(&candidate.instance_id));
            images.push(image_comparison::compare(
                store,
                case,
                a.map_or(&[], Vec::as_slice),
                b.map_or(&[], Vec::as_slice),
                dimensions,
            )?);
        }
        Some(images)
    } else {
        None
    };
    let budgets: BTreeMap<_, BTreeMap<_, _>> = if let Some(thresholds) = thresholds {
        thresholds
            .budgets
            .into_iter()
            .map(|(phase, metrics)| {
                (
                    phase,
                    metrics
                        .into_iter()
                        .map(|(metric, budget)| (metric, Some(budget)))
                        .collect(),
                )
            })
            .collect()
    } else {
        let metrics = [
            Metric::WallTime,
            Metric::MlxPeakBytes,
            Metric::DaemonRss,
            Metric::DaemonPhysicalFootprint,
        ];
        let phases: BTreeSet<_> =
            image_comparison::generation_phases(&baseline_evidence.cases, &baseline.instance_id)
                .chain(image_comparison::generation_phases(
                    &candidate_evidence.cases,
                    &candidate.instance_id,
                ))
                .collect();
        phases
            .into_iter()
            .map(|phase| {
                (
                    phase,
                    metrics.into_iter().map(|metric| (metric, None)).collect(),
                )
            })
            .collect()
    };
    for (phase, budgets) in budgets {
        let practical = matches!(
            phase,
            Phase::PracticalGeneration | Phase::PracticalModelCold | Phase::PracticalBlock
        );
        let (baseline_phase, candidate_phase) = if practical {
            if trade_off
                || baseline_side.workload["precision"] != "u8"
                || !matches!(baseline_side.category, Category::PracticalPerformance)
                || !matches!(candidate_side.category, Category::PracticalPerformance)
                || !matches!(
                    (baseline.adapter, candidate.adapter),
                    (AdapterKind::ResutEngine, AdapterKind::Mflux)
                        | (AdapterKind::Mflux, AdapterKind::ResutEngine)
                )
            {
                return Err(invalid_practical_pair());
            }
            if phase == Phase::PracticalBlock {
                metrics.push(compare_footprint(
                    (&baseline_run, baseline),
                    (candidate_run, candidate),
                    &bootstrap,
                    balance_issue,
                    budgets[&Metric::PeakPhysicalFootprint]
                        .expect("practical block requires a budget"),
                ));
                continue;
            }
            let engine_phase = if phase == Phase::PracticalModelCold {
                Phase::ModelCold
            } else {
                Phase::Warm
            };
            if baseline.adapter == AdapterKind::ResutEngine {
                (engine_phase, Phase::PerInvocation)
            } else {
                (Phase::PerInvocation, engine_phase)
            }
        } else {
            (phase, phase)
        };
        let phase_balance_issue = balance_issue.or_else(|| {
            (baseline_run.cpu_unbalanced(&baseline_evidence, Some(baseline_phase))
                || candidate_run.cpu_unbalanced(candidate_evidence, Some(candidate_phase)))
            .then_some(OTHER_CPU_UNBALANCED)
        });
        let baseline_cases = baseline_evidence
            .planned_cases
            .get(&(baseline.instance_id.clone(), baseline_phase));
        let candidate_cases = candidate_evidence
            .planned_cases
            .get(&(candidate.instance_id.clone(), candidate_phase));
        let mut cases: BTreeSet<_> = baseline_cases
            .into_iter()
            .chain(candidate_cases)
            .flatten()
            .cloned()
            .collect();
        if cases.is_empty() {
            cases.insert(Case {
                prompt: None,
                seed: None,
            });
        }
        for case in cases {
            for (&metric, &budget) in &budgets {
                let key = Key {
                    case: case.clone(),
                    phase: baseline_phase,
                    metric,
                };
                let a = baseline_evidence
                    .groups
                    .get(&(baseline.instance_id.clone(), key.clone()))
                    .unwrap_or(&missing);
                let b = candidate_evidence
                    .groups
                    .get(&(
                        candidate.instance_id.clone(),
                        Key {
                            phase: candidate_phase,
                            ..key
                        },
                    ))
                    .unwrap_or(&missing);
                let incompatible = if has_swift
                    && matches!(
                        metric,
                        Metric::MlxPeakBytes
                            | Metric::MlxModelLoadPeakBytes
                            | Metric::MlxActiveBytes
                            | Metric::MlxCachedBytes
                    ) {
                    Some(SWIFT_MEMORY)
                } else if process_note.is_some()
                    && matches!(metric, Metric::DaemonRss | Metric::DaemonPhysicalFootprint)
                {
                    process_note
                } else if a.mixed_definitions
                    || b.mixed_definitions
                    || matches!((&a.measurement, &b.measurement), (Some(a), Some(b)) if a != b)
                {
                    Some("measurement definitions differ")
                } else {
                    None
                };
                let cpu_issue = insufficient_clean(a, b).or(phase_balance_issue);
                let relative_budget = budget.filter(|_| !trade_off);
                let mut estimate = bootstrap.estimate(
                    comparable_values(a),
                    comparable_values(b),
                    relative_budget,
                    cpu_issue.or(incompatible),
                );
                if cpu_issue.is_none()
                    && phase.reads_weights_per_job()
                    && estimate.denominator == Some(0.0)
                {
                    estimate.verdict = None;
                }
                let show_coverage =
                    practical || phase.reads_weights_per_job() && metric == Metric::WallTime;
                metrics.push(MetricVerdict {
                    case: case.clone(),
                    phase,
                    metric,
                    relative_budget,
                    baseline_phase: (phase != baseline_phase).then_some(baseline_phase),
                    candidate_phase: (phase != candidate_phase).then_some(candidate_phase),
                    baseline_coverage: show_coverage.then(|| wall_time_coverage(baseline_phase)),
                    candidate_coverage: show_coverage.then(|| wall_time_coverage(candidate_phase)),
                    comparison_note: None,
                    baseline_measurement: a.measurement.clone(),
                    candidate_measurement: b.measurement.clone(),
                    estimate,
                });
            }
        }
    }
    let verdict = (path.is_some() && !trade_off).then(|| {
        metrics
            .iter()
            .map(|row| row.estimate.verdict.unwrap_or(Verdict::Inconclusive))
            .fold(Verdict::WithinBudget, Verdict::combine)
    });
    Ok(Comparison {
        comparison_revision: if baseline_run.record.run_revision >= OTHER_CPU_RUN_REVISION
            || candidate_run.record.run_revision >= OTHER_CPU_RUN_REVISION
        {
            3
        } else if modern {
            2
        } else {
            1
        },
        kind: if other_run.is_some() {
            "cross_run"
        } else {
            "within_run"
        },
        baseline: baseline_side,
        candidate: candidate_side,
        comparability_override: !compatibility_issues.is_empty(),
        compatibility_issues,
        same_commit_instrumentation_pair: instrumentation,
        thresholds: file,
        commitment,
        candidate_first_measured_at_unix_ms: first,
        bootstrap,
        comparison_label: trade_off.then_some(PRECISION_TRADE_OFF),
        verdict,
        metrics,
        image_review: modern.then_some(image_comparison::IMAGE_REVIEW),
        images,
        process_memory_note: process_note,
    })
}

fn invalid_practical_pair() -> Error {
    Error::new(
        "invalid_thresholds",
        "practical pairings require an Engine and MFLUX practical-performance pair at u8",
    )
}

fn wall_time_coverage(phase: Phase) -> &'static str {
    match phase {
        Phase::Warm => {
            "Engine generate CLI startup, generation with resident weights, artifact inspection and PNG verification. Daemon startup, model load and quantization are outside the interval."
        }
        Phase::ModelCold => {
            "Engine generate CLI startup, first load of preconverted 8-bit weights, generation, artifact inspection and PNG verification. Daemon startup and weight conversion are outside the interval."
        }
        Phase::PerInvocation => {
            "MFLUX process startup, model load, on-load quantization from the pinned snapshot, generation, process exit and PNG verification."
        }
        Phase::FirstJob => {
            "First job after daemon start. Includes generate CLI startup, model handle setup, per-stage weight reads, generation and output verification."
        }
        Phase::FollowUpJob => {
            "Follow-up job. Includes generate CLI startup, per-stage weight reads, generation and output verification. Only model handle setup is saved."
        }
        _ => unreachable!("explicit wall-time coverage phases"),
    }
}

fn compare_footprint(
    baseline: (&Run, &ProviderIdentity),
    candidate: (&Run, &ProviderIdentity),
    bootstrap: &Bootstrap,
    balance_issue: Option<&'static str>,
    budget: f64,
) -> MetricVerdict {
    let a = block_footprint(baseline.0, baseline.1);
    let b = block_footprint(candidate.0, candidate.1);
    let sampled = a.sampled || b.sampled;
    let mixed = a.samples.mixed_definitions || b.samples.mixed_definitions;
    let mut estimate = bootstrap.estimate(
        comparable_values(&a.samples),
        comparable_values(&b.samples),
        (!sampled).then_some(budget),
        insufficient_clean(&a.samples, &b.samples)
            .or(balance_issue)
            .or(mixed.then_some("measurement definitions differ within a side")),
    );
    if sampled {
        estimate.verdict = Some(Verdict::Inconclusive);
        estimate
            .reason
            .get_or_insert("Engine sampled peak and MFLUX lifetime maximum use different methods");
    }
    MetricVerdict {
        case: Case {
            prompt: None,
            seed: None,
        },
        phase: Phase::PracticalBlock,
        metric: Metric::PeakPhysicalFootprint,
        relative_budget: Some(budget),
        baseline_phase: None,
        candidate_phase: None,
        baseline_coverage: Some(a.coverage),
        candidate_coverage: Some(b.coverage),
        comparison_note: Some(if sampled {
            "Engine lifetime maxima were insufficient. The comparison uses Engine daemon sampled peaks and MFLUX process lifetime maxima. The estimates are descriptive and the budget verdict is inconclusive."
        } else {
            "The budget uses process lifetime maxima. Each sample represents one provider block. MFLUX uses the largest single-process peak in the block."
        }),
        baseline_measurement: a.samples.measurement,
        candidate_measurement: b.samples.measurement,
        estimate,
    }
}

fn insufficient_clean(a: &Samples, b: &Samples) -> Option<&'static str> {
    [a, b]
        .into_iter()
        .any(|side| side.other_cpu_excluded > 0 && comparable_values(side).len() < 2)
        .then_some(
            "other CPU load exclusions left fewer than two eligible measured samples on a side",
        )
}

fn comparable_values(samples: &Samples) -> &[u64] {
    if samples.mixed_definitions {
        &[]
    } else {
        &samples.values
    }
}

fn select<'a>(run: &'a RunRecord, id: Option<&str>, side: &str) -> Result<&'a ProviderIdentity> {
    if id.is_none()
        && let [provider] = run.providers.as_slice()
    {
        return Ok(provider);
    }
    let name = id.unwrap_or(side);
    run.providers
        .iter()
        .find(|provider| provider.instance_id == name)
        .ok_or_else(|| {
            Error::new(
                "instance_not_found",
                format!(
                    "{side} instance {name} was not found in run {}. Supply --{side}-instance.",
                    run.run_id
                ),
            )
        })
}

fn first_measurement(run: &RunRecord, candidate: &ProviderIdentity) -> Result<u64> {
    run.trials
        .iter()
        .filter(|trial| {
            trial.instance_id == candidate.instance_id
                && !trial.warmup_excluded
                && trial.kind != crate::suite::TrialKind::Warmup
        })
        .map(|trial| trial.started_at_unix_ms)
        .min()
        .ok_or_else(|| {
            Error::new(
                "candidate_not_measured",
                "candidate has no recorded measured trials",
            )
        })
}

fn verify_commitment(
    store: &Store,
    candidate: &Run,
    supplied_sha256: &str,
    first: u64,
) -> Result<ThresholdCommitment> {
    let commitment = store
        .threshold_commitment(&candidate.record.run_id)?
        .ok_or_else(|| {
            Error::new(
                "thresholds_not_recorded",
                "candidate run has no pre-measurement threshold commitment",
            )
        })?;
    if commitment.recorded_at_unix_ms > candidate.record.created_at_unix_ms
        || commitment.recorded_at_unix_ms > first
        || commitment.file.is_late(commitment.recorded_at_unix_ms)
    {
        return Err(Error::new(
            "late_thresholds",
            "recorded threshold commitment does not predate candidate measurement",
        ));
    }
    if supplied_sha256 != commitment.file.sha256 {
        return Err(Error::new(
            "thresholds_digest_mismatch",
            "supplied thresholds SHA-256 differs from the pre-run commitment",
        ));
    }
    Ok(commitment)
}

fn compatibility(
    a: &Run,
    b: &Run,
    baseline: &ProviderIdentity,
    candidate: &ProviderIdentity,
) -> Vec<&'static str> {
    let a_env = &a.record.environment;
    let b_env = &b.record.environment;
    [
        (a.record.suite != b.record.suite, "suite digest differs"),
        (
            !same(&a.suite.suite.workload, &b.suite.suite.workload),
            "workload differs",
        ),
        (
            !same(&a.record.comparison_category, &b.record.comparison_category),
            "comparison category differs",
        ),
        (
            !same(&a.record.host_policy, &b.record.host_policy),
            "host policy differs",
        ),
        (
            a_env.os != b_env.os || a_env.os_build != b_env.os_build,
            "OS version differs",
        ),
        (
            a_env.architecture != b_env.architecture
                || a_env.hardware_model != b_env.hardware_model
                || a_env.cpu != b_env.cpu
                || a_env.memory_bytes != b_env.memory_bytes
                || a_env.machine_sha256 != b_env.machine_sha256,
            "hardware identity differs",
        ),
        (
            baseline.adapter != candidate.adapter || baseline.mode != candidate.mode,
            "provider adapter or lifecycle differs",
        ),
    ]
    .into_iter()
    .filter_map(|(differs, reason)| differs.then_some(reason))
    .collect()
}

fn instrumentation_pair(baseline: &ProviderIdentity, candidate: &ProviderIdentity) -> bool {
    if baseline.engine_resources() != candidate.engine_resources() {
        return false;
    }
    let (Some(a), Some(b)) = (&baseline.engine_build, &candidate.engine_build) else {
        return false;
    };
    [
        "git_commit",
        "cargo_lock_sha256",
        "toolchain",
        "target",
        "profile",
        "engine_version",
        "compiler_flags",
    ]
    .iter()
    .all(|key| !a[key].is_null() && a[key] == b[key])
        && (a["variant"] != b["variant"] || build_features(a) != build_features(b))
}

fn build_features(build: &Value) -> BTreeSet<&str> {
    build["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}
