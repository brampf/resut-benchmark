mod compare;
mod footprint;
mod g2;
mod image_comparison;
mod samples;

pub(crate) use compare::{Selection, compare};

use self::samples::Evidence;
use crate::{
    bench_error::Result,
    record::{
        Artifact, BlockResult, BlockStatus, OTHER_CPU_RUN_REVISION, OtherCpuExclusion,
        OutputSource, ProviderIdentity, RunRecord, RunStatus,
    },
    store::Store,
    suite::{Block, LoadedSuite},
};
use resut_bench_adapters::{EngineModelSource, Status};
use resut_bench_reporting::{
    CaseReport, Distribution, Identity, OtherCpuSummary, Report, Trial, write_html,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

const PRECISION_TRADE_OFF: &str = "Cross-precision trade-off · descriptive results only";
const INCOMPLETE_BALANCE: &str =
    "Single-order or incomplete block balance · ineligible as a comparison baseline";

struct Run {
    record: RunRecord,
    suite: LoadedSuite,
}

const SWIFT_ARITHMETIC: &str = "Engine 0.7.x uses Apple Metal and MPSGraph. Arithmetic may differ from MLX builds. The same image review and performance limits apply.";
const SWIFT_MEMORY: &str = "Engine 0.7.x maps weights per job. Daemon RSS and physical footprint are not comparable with older builds. MLX counters do not measure MPSGraph allocations.";

fn swift(provider: &ProviderIdentity) -> bool {
    engine_version(provider).is_some_and(|version| version.starts_with("0.7."))
}

const STAGED_PROCESS_MEMORY: &str = "For models that read weights per job, Engine 0.4.x maps file pages and Engine 0.5.x and 0.6.x read into buffers. This changes process RSS and physical footprint accounting. Use the MLX allocator peak to compare memory across the two loading methods.";

fn engine_version(provider: &ProviderIdentity) -> Option<&str> {
    provider.engine_build.as_ref()?["engine_version"].as_str()
}

fn mixed_weight_loading<'a>(versions: impl Iterator<Item = &'a str>) -> bool {
    let (mut mapped, mut buffered) = (false, false);
    for version in versions {
        mapped |= version.starts_with("0.4.");
        buffered |= version.starts_with("0.5.") || version.starts_with("0.6.");
    }
    mapped && buffered
}

impl Run {
    fn load(store: &Store, id: &str) -> Result<Self> {
        let record = store.show(id)?;
        let suite = LoadedSuite::parse(
            store.read_object(&record.suite)?,
            Some(&record.suite.sha256),
        )?;
        Ok(Self { record, suite })
    }

    fn planned_schedule(&self) -> Vec<Block> {
        self.suite
            .suite
            .schedule_with_staged_phases(self.record.run_revision >= 6)
    }

    fn balanced(&self) -> bool {
        self.balanced_using(|_| true)
    }

    fn balanced_using(&self, include: impl Fn(&BlockResult) -> bool) -> bool {
        let width = self.record.providers.len();
        if width < 2 {
            return false;
        }
        let usable_blocks: std::collections::BTreeSet<_> = self
            .eligible_blocks()
            .filter(|block| include(block))
            .map(|block| block.block_index)
            .collect();
        let blocks_per_cycle = width * width;
        if usable_blocks.is_empty() || !usable_blocks.len().is_multiple_of(blocks_per_cycle) {
            return false;
        }
        let mut positions = std::collections::BTreeMap::new();
        for index in &usable_blocks {
            let Some(block) = self.record.schedule.get(*index) else {
                return false;
            };
            let counts = positions
                .entry(&block.instance_id)
                .or_insert_with(|| vec![0; width]);
            let Some(count) = counts.get_mut(block.position as usize) else {
                return false;
            };
            *count += 1;
        }
        positions.len() == width
            && positions
                .values()
                .flatten()
                .all(|count| *count == usable_blocks.len() / blocks_per_cycle)
    }

    fn cpu_unbalanced(
        &self,
        evidence: &Evidence,
        phase: Option<resut_bench_reporting::Phase>,
    ) -> bool {
        let Some(blocks) = evidence.cpu_blocks.get(&phase) else {
            return false;
        };
        blocks.values().any(|retained| !retained)
            && self.balanced()
            && !self.balanced_using(|attempt| {
                let plan = &self.record.schedule[attempt.block_index];
                blocks.get(&(plan.round, plan.position, attempt.attempt)) != Some(&false)
            })
    }

    fn eligible_blocks(&self) -> impl Iterator<Item = &BlockResult> {
        self.record.block_results.iter().filter(|block| {
            block.status == BlockStatus::Complete
                && !block.excluded_from_statistics
                && !block.host_compromised(&self.record.host_policy)
        })
    }

    fn labels(&self) -> Vec<String> {
        let category =
            serde_json::to_value(self.record.comparison_category).expect("category string");
        let suite_category =
            serde_json::to_value(self.suite.suite.comparison_category).expect("category string");
        let mut labels = vec![format!(
            "Comparison category · {}",
            category.as_str().unwrap()
        )];
        if category != suite_category {
            labels.push(format!(
                "Mixed categories · immutable suite declares {}",
                suite_category.as_str().unwrap()
            ));
        }
        let suite = &self.suite.suite;
        if suite
            .providers
            .iter()
            .any(|instance| instance.precision(&suite.workload) == "u8")
        {
            if suite
                .providers
                .iter()
                .any(|instance| instance.precision(&suite.workload) != "u8")
            {
                labels.push(PRECISION_TRADE_OFF.into());
            }
            labels.extend(suite.providers.iter().map(|instance| {
                format!(
                    "Requested precision · {}: {}",
                    instance.id,
                    instance.precision(&suite.workload)
                )
            }));
        }
        if self
            .record
            .providers
            .iter()
            .any(|provider| provider.adapter.klein().is_some())
        {
            labels.push(
                "Practical performance · RNG and scheduler equivalence not established".into(),
            );
        }
        if self.record.run_revision >= 6
            && let Some(model) = resut_bench_adapters::staged_model(&suite.workload.model)
        {
            labels.extend([
                "First job after daemon start and follow-up jobs are reported separately. Each total includes weight reads. A follow-up job saves only model handle setup.".into(),
                format!("Text encoding, the first denoising step and decoding each begin by reading that stage's weights. Engine stage timings include those reads and cannot isolate them. The later-step value is the mean of steps 2 through {} per job.", model.steps),
            ]);
        }
        if self.suite.suite.aa_control {
            labels.push("A/A control declared by suite".into());
        }
        labels.push(if self.record.providers.len() == 1 {
            "Single instance".into()
        } else if self.balanced() {
            "Position-balanced schedule · carryover balance unverified".into()
        } else {
            INCOMPLETE_BALANCE.into()
        });
        if self.record.status != RunStatus::Complete {
            labels.push("Run did not complete successfully".into());
        }
        if self
            .record
            .trials
            .iter()
            .any(|trial| trial.host_compromised)
            || self
                .record
                .block_results
                .iter()
                .any(|block| block.status == BlockStatus::Compromised)
        {
            labels.push("Compromised host state or block · affected trials excluded".into());
        }
        labels.push("Numerical equivalence and image quality were not assessed".into());
        labels
    }
}

fn identity(provider: &ProviderIdentity) -> Identity {
    let mut labels = if provider
        .engine_build
        .as_ref()
        .is_some_and(|build| build["dirty"] == true)
    {
        vec!["dirty · build not reproducible"]
    } else {
        Vec::new()
    };
    match provider.engine_model_source {
        Some(EngineModelSource::EngineStore) => labels.push("Model source · explicit Engine store"),
        Some(EngineModelSource::HuggingFaceCache) => {
            labels.push("Model source · Hugging Face cache")
        }
        None => {}
    }
    Identity {
        instance_id: provider.instance_id.clone(),
        labels,
        recorded: json!(provider),
    }
}

pub(crate) fn report(store: &Store, id: &str, html: bool, mut out: impl Write) -> Result<()> {
    let run = Run::load(store, id)?;
    if run.record.host_policy.study() {
        if html {
            return Err(crate::bench_error::Error::invalid(format!(
                "{}. Use study or report --format json.",
                crate::suite::STUDY_LABEL
            )));
        }
        serde_json::to_writer_pretty(&mut out, &crate::study::analyze(store, &[id.into()], None)?)?;
        writeln!(out)?;
        return Ok(());
    }
    let evidence = Evidence::collect(&run, true)?;
    let cpu_unbalanced = evidence
        .cpu_blocks
        .keys()
        .any(|phase| run.cpu_unbalanced(&evidence, *phase));
    let schedule = run.planned_schedule();
    let mut cases = evidence.cases;
    for instances in cases.values_mut() {
        for provider in &run.record.providers {
            instances.entry(provider.instance_id.clone()).or_default();
        }
    }
    let workload = serde_json::to_value(&run.suite.suite.workload)?;
    let summaries: Vec<_> = evidence
        .groups
        .into_iter()
        .map(|((instance, key), samples)| samples.summarize(instance, key))
        .collect();
    let g2_comparison = g2::comparisons(&run.record, &workload, &summaries);
    let mut comparability = run.labels();
    if run.record.providers.iter().any(swift) {
        comparability.extend([SWIFT_ARITHMETIC.into(), SWIFT_MEMORY.into()]);
    } else if run.record.run_revision >= 6
        && resut_bench_adapters::reads_weights_per_job(&run.suite.suite.workload.model)
        && mixed_weight_loading(run.record.providers.iter().filter_map(engine_version))
    {
        comparability.push(STAGED_PROCESS_MEMORY.into());
    }
    if cpu_unbalanced {
        comparability.push(OTHER_CPU_UNBALANCED.into());
    }
    let document = Report {
        report_revision: if run.record.run_revision >= OTHER_CPU_RUN_REVISION { 2 } else { 1 },
        other_cpu: other_cpu_summary(&run.record, None),
        p95_min_samples: Distribution::P95_MIN_SAMPLES,
        threshold_commitment: serde_json::to_value(store.threshold_commitment(id)?)?,
        comparability,
        workload,
        identities: run.record.providers.iter().map(identity).collect(),
        counts: [
            ("recorded_trials", run.record.trials.len()),
            (
                "failed_trials",
                run.record
                    .trials
                    .iter()
                    .filter(|trial| trial.status != Status::Ok)
                    .count(),
            ),
            (
                "excluded_trials",
                cases
                    .values()
                    .flat_map(|instances| instances.values())
                    .flatten()
                    .filter(|trial| !trial.exclusions.is_empty())
                    .count(),
            ),
            ("planned_blocks", schedule.len()),
            ("admitted_blocks", run.record.schedule.len()),
            (
                "planned_trials",
                schedule.iter().map(|block| block.trials.len()).sum(),
            ),
            (
                "admitted_trials",
                run.record
                    .schedule
                    .iter()
                    .map(|block| block.trials.len())
                    .sum(),
            ),
            ("block_attempts", run.record.block_results.len()),
            (
                "excluded_block_attempts",
                run.record
                    .block_results
                    .iter()
                    .filter(|block| {
                        block.excluded_from_statistics
                            || block.host_compromised(&run.record.host_policy)
                    })
                    .count(),
            ),
        ]
        .into(),
        summaries,
        g2_comparison_context: (!g2_comparison.is_empty()).then_some(
            "G2 ran MFLUX first and Diffusers second with five measured trials per provider. This suite rotates block order. G2 timed through provider exit and PNG creation. The Benchmark also decodes the PNG inside the wall-time measurement. Host conditions and filesystem-cache state can contribute to differences. The deltas are descriptive.",
        ),
        g2_comparison,
        cases: cases
            .into_iter()
            .map(|(case, instances)| CaseReport { case, instances })
            .collect(),
        run: serde_json::to_value(&run.record)?,
    };
    if html {
        write_html(out, &document, |image| {
            store
                .read_object(&Artifact {
                    sha256: image.sha256.clone(),
                    bytes: image.bytes,
                })
                .map_err(|error| io::Error::other(error.to_string()))
        })?;
    } else {
        serde_json::to_writer(&mut out, &document)?;
        writeln!(out)?;
    }
    Ok(())
}

const OTHER_CPU_UNBALANCED: &str =
    "Other CPU load exclusions left the usable blocks out of position balance";

pub(crate) fn other_cpu_summary(
    run: &RunRecord,
    instance: Option<&str>,
) -> Option<Vec<OtherCpuSummary>> {
    if run.run_revision < OTHER_CPU_RUN_REVISION {
        return None;
    }
    let providers: BTreeMap<_, _> = run
        .providers
        .iter()
        .map(|provider| (provider.instance_id.as_str(), provider))
        .collect();
    let mut groups = BTreeMap::new();
    for trial in &run.trials {
        if instance.is_some_and(|id| id != trial.instance_id) {
            continue;
        }
        let Some(provider) = providers.get(trial.instance_id.as_str()) else {
            continue;
        };
        let phase = samples::trial_phase(trial, provider);
        let row = groups
            .entry((trial.instance_id.as_str(), phase))
            .or_insert_with(|| OtherCpuSummary {
                instance_id: trial.instance_id.clone(),
                phase,
                above_limit: 0,
                unavailable: 0,
                highest_measured_percent: None,
            });
        match trial.other_cpu_exclusion(run) {
            Some(OtherCpuExclusion::AboveLimit) => row.above_limit += 1,
            Some(OtherCpuExclusion::Unavailable) => row.unavailable += 1,
            None => {}
        }
        if let Some(percent) = trial.measured_other_cpu() {
            row.highest_measured_percent = Some(
                row.highest_measured_percent
                    .map_or(percent, |max| max.max(percent)),
            );
        }
    }
    Some(groups.into_values().collect())
}

fn unavailable_trial_reason(trial: &crate::record::TrialRecord) -> &'static str {
    if trial.kind == crate::suite::TrialKind::ProcessCold {
        "Process startup has no generation output or settings."
    } else if trial.status != Status::Ok {
        "Trial failed. See its raw failure evidence."
    } else {
        "The provider did not record this value."
    }
}

fn trial_view(
    trial: &crate::record::TrialRecord,
    phase: resut_bench_reporting::Phase,
    exclusions: Vec<&'static str>,
) -> Trial {
    let image = trial
        .output
        .as_ref()
        .filter(|_| {
            matches!(
                trial.provenance.output_source,
                Some(
                    OutputSource::EngineVerifiedArtifact
                        | OutputSource::KleinDecodedPng
                        | OutputSource::ZImageDecodedPng
                )
            )
        })
        .map(|output| resut_bench_reporting::Image {
            sha256: output.sha256.clone(),
            bytes: output.bytes,
        });
    let image_missing_reason = if image.is_some() {
        None
    } else if trial.output.is_some() {
        Some("The mock generated a text artifact.")
    } else {
        Some(unavailable_trial_reason(trial))
    };
    Trial {
        trial_id: trial.trial_id,
        phase,
        status: json!(trial.status),
        exclusions,
        settings_missing_reason: trial
            .effective_settings
            .is_none()
            .then(|| unavailable_trial_reason(trial)),
        effective_settings: json!(trial.effective_settings),
        image,
        image_missing_reason,
    }
}

fn same(a: &impl serde::Serialize, b: &impl serde::Serialize) -> bool {
    json!(a) == json!(b)
}

fn non_null(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}
