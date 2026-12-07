use crate::{
    Deadlines,
    bench_error::{Error, Result},
    environment,
    record::{
        OutputSource, ProviderIdentity, RunRecord, RunStatus, SettingMismatch, TrialFailure,
        TrialProvenance, TrialRecord,
    },
    store::{Store, artifact, data_root},
    suite::{AdapterKind, Instance, LoadedSuite, Suite, TrialKind, hash_file},
};
use resut_bench_adapters::{
    Fault, MockProvider, Mode, Outcome, Phase, PhaseData, Provider, Status,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn new_run(
    path: &Path,
    digest: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let loaded = LoadedSuite::read(path, digest)?;
    let mut store = Store::writer(&data_root()?)?;
    let environment = environment::identity()?;
    let providers = identities(&store, &loaded.suite, cancelled)?;
    let run = RunRecord {
        run_revision: 1,
        run_id: store.new_id()?,
        created_at_unix_ms: now()?,
        status: RunStatus::InProgress,
        failure: None,
        suite: artifact(&loaded.bytes),
        suite_source: std::path::absolute(path)?,
        comparison_category: loaded.suite.comparison_category,
        host_policy: loaded.suite.host_policy.clone(),
        environment,
        providers,
        schedule: loaded.suite.schedule(),
        finished_blocks: 0,
        block_results: Vec::new(),
        trials: Vec::new(),
    };
    store.create(&run, &loaded.bytes)?;
    execute(&mut store, &run, &loaded.suite, cancelled)
}

pub(crate) fn resume(
    id: &str,
    path: Option<&Path>,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let mut store = Store::writer(&data_root()?)?;
    let run = store.show(id)?;
    let loaded = LoadedSuite::parse(store.read_object(&run.suite)?, Some(&run.suite.sha256))?;
    let candidate = path.unwrap_or(&run.suite_source);
    match LoadedSuite::read(candidate, Some(&loaded.digest)) {
        Err(error) if error.status == "digest_mismatch" => return Err(incompatible(error.detail)),
        Err(error) if path.is_none() && error.status == "file_not_found" => {
            // The supplied suite may be archived or moved after the run.
            // New trials still use the verified immutable copy.
        }
        other => {
            other?;
        }
    }
    if run.environment != environment::identity()? {
        return Err(incompatible("environment identity differs"));
    }
    // Never launch the newly supplied binary just to discover that it changed.
    for (instance, expected) in loaded.suite.providers.iter().zip(&run.providers) {
        check_pins(instance, expected)?;
    }
    let providers = identities(&store, &loaded.suite, cancelled)?;
    if providers != run.providers {
        return Err(incompatible("reported provider identity differs"));
    }
    if run.schedule != loaded.suite.schedule() {
        return Err(Error::new(
            "integrity_failed",
            "stored schedule differs from immutable suite",
        ));
    }
    if run.status != RunStatus::InProgress {
        return Ok(summary(&run.run_id, run.status, run.failure.as_ref()));
    }
    execute(&mut store, &run, &loaded.suite, cancelled)
}

fn identities(
    store: &Store,
    suite: &Suite,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ProviderIdentity>> {
    let deadlines = suite.phase_deadlines();
    suite
        .providers
        .iter()
        .map(|instance| {
            if instance.adapter != AdapterKind::Mock {
                return Err(Error {
                    code: 3,
                    ..Error::new(
                        "unsupported",
                        format!("adapter for {} is unavailable", instance.id),
                    )
                });
            }
            let (executable_sha256, scenario_sha256) = pins(instance)?;
            let scratch = store.scratch()?;
            let mut provider = mock(instance, scratch.path());
            let outcome = phase(&mut provider, Phase::Discover, &deadlines, cancelled)
                .map_err(|failure| provider_error(&failure))?;
            let Outcome::Supported(PhaseData::Discovery { build_id, mode }) = outcome else {
                return Err(Error::new(
                    "provider_failure",
                    "mock discovery did not report a build identity",
                ));
            };
            let identity = ProviderIdentity {
                instance_id: instance.id.clone(),
                adapter: instance.adapter,
                build_id,
                mode,
                executable_sha256,
                scenario_sha256,
            };
            check_pins(instance, &identity)?;
            Ok(identity)
        })
        .collect()
}

fn mock(instance: &Instance, scratch: &Path) -> MockProvider {
    MockProvider::new(
        instance.executable.clone(),
        scratch.to_owned(),
        instance.settings.scenario.clone(),
        instance.settings.mode.into(),
    )
}

fn pins(instance: &Instance) -> Result<(String, Option<String>)> {
    let executable = hash_file(&instance.executable)?;
    let scenario = instance
        .settings
        .scenario
        .as_deref()
        .map(hash_file)
        .transpose()?;
    Ok((executable, scenario))
}

fn check_pins(instance: &Instance, expected: &ProviderIdentity) -> Result<()> {
    let mismatch =
        |reason: &str| incompatible(format!("provider instance {}: {reason}", instance.id));
    if instance.id != expected.instance_id || instance.adapter != expected.adapter {
        return Err(mismatch("instance identity differs"));
    }
    let (binary, scenario) = pins(instance).map_err(|error| mismatch(&error.detail))?;
    if binary != expected.executable_sha256 || scenario != expected.scenario_sha256 {
        return Err(mismatch("executable or scenario digest differs"));
    }
    Ok(())
}

fn execute(
    store: &mut Store,
    run: &RunRecord,
    suite: &Suite,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let deadlines = suite.phase_deadlines();
    let finished: BTreeMap<_, _> = run
        .trials
        .iter()
        .map(|trial| (trial.trial_id, trial))
        .collect();
    for block_index in run.finished_blocks..run.schedule.len() {
        if cancelled() {
            return Err(cancelled_error());
        }
        let block = &run.schedule[block_index];
        let (instance, identity) = suite
            .providers
            .iter()
            .zip(&run.providers)
            .find(|(instance, _)| instance.id == block.instance_id)
            .ok_or_else(|| Error::new("integrity_failed", "scheduled instance missing"))?;
        if let Err(error) = check_pins(instance, identity) {
            return invalidate(store, run, block_index, error, &[]);
        }
        let scratch = store.scratch()?;
        let mut provider = mock(instance, scratch.path());
        let result = (|| -> Result<Option<TrialFailure>> {
            if let Err(failure) = phases(
                &mut provider,
                &[
                    Phase::Capabilities,
                    Phase::Preflight,
                    Phase::Start,
                    Phase::Load,
                ],
                &deadlines,
                cancelled,
            ) {
                return Ok(Some(failure));
            }

            for (index, slot) in block.trials.iter().enumerate() {
                let previous = finished.get(&slot.trial_id);
                if previous.is_some() && identity.mode == Mode::PerInvocation {
                    continue;
                }

                let trial_scratch = store.scratch()?;
                let requested = suite.workload.request(slot);
                provider.configure_trial(trial_scratch.path().to_owned(), requested.clone());
                let started = now()?;
                let mut effective = None;
                let result = (|| -> std::result::Result<(), TrialFailure> {
                    if slot.kind == TrialKind::Warmup {
                        phase(&mut provider, Phase::Warmup, &deadlines, cancelled)?;
                    }
                    match phase(&mut provider, Phase::Generate, &deadlines, cancelled)? {
                        Outcome::Supported(PhaseData::TrialSettings {
                            effective: reported,
                            ..
                        }) => {
                            effective = Some(reported);
                        }
                        _ => {
                            return Err(trial_failure(
                                Some(Phase::Generate),
                                Status::MalformedOutput,
                                "mock did not report trial settings",
                            ));
                        }
                    }
                    phase(&mut provider, Phase::Collect, &deadlines, cancelled)?;
                    Ok(())
                })();

                let mismatches = effective
                    .as_ref()
                    .map(|effective| differences(&requested, effective))
                    .unwrap_or_default();
                let mut failure = result.err().or_else(|| {
                    (!mismatches.is_empty()).then(|| {
                        trial_failure(
                            Some(Phase::Generate),
                            Status::SettingsMismatch,
                            "effective settings differ",
                        )
                    })
                });
                if failure.is_some()
                    && let Err(fault) = provider.cleanup()
                {
                    failure = Some(trial_failure(None, fault.status, fault.detail));
                }
                let stderr = provider.take_stderr();
                let output = provider.take_verified_output();
                if let Some(previous) = previous {
                    // A resident block starts a fresh process on resume. Replay
                    // the committed prefix to restore its generation sequence.
                    if failure.is_some() {
                        return Ok(failure);
                    }
                    if previous.effective_settings != effective
                        || previous.output != output.as_deref().map(artifact)
                    {
                        return Ok(Some(trial_failure(
                            Some(Phase::Generate),
                            Status::Compromised,
                            "committed trial prefix did not reproduce during replay",
                        )));
                    }
                    continue;
                }
                if failure
                    .as_ref()
                    .is_some_and(|failure| failure.status == Status::Cancelled)
                {
                    return Ok(failure);
                }

                let mut record = TrialRecord {
                    trial_id: slot.trial_id,
                    instance_id: instance.id.clone(),
                    provider_build_id: identity.build_id.clone(),
                    provider_job_id: None,
                    round: block.round,
                    position: block.position,
                    block_trial_index: index,
                    kind: slot.kind,
                    warmup_excluded: slot.kind == TrialKind::Warmup,
                    started_at_unix_ms: started,
                    finished_at_unix_ms: now()?,
                    status: failure
                        .as_ref()
                        .map_or(Status::Ok, |failure| failure.status),
                    failure: failure.clone(),
                    requested_settings: requested,
                    effective_settings: effective,
                    setting_mismatches: mismatches,
                    output: None,
                    stderr: None,
                    provenance: TrialProvenance {
                        suite_sha256: run.suite.sha256.clone(),
                        provider: identity.clone(),
                        output_source: output
                            .as_ref()
                            .map(|_| OutputSource::MockVerifiedGeneratedFile),
                    },
                };
                store.commit_trial(run, block_index, &mut record, output.as_deref(), &stderr)?;
                if failure.is_some() {
                    return Ok(failure);
                }
            }
            Ok(phases(
                &mut provider,
                &[Phase::Unload, Phase::Stop, Phase::VerifyTermination],
                &deadlines,
                cancelled,
            )
            .err())
        })();

        let cleanup = provider.cleanup();
        let stderr = provider.take_stderr();
        if let Err(error) = check_pins(instance, identity) {
            return invalidate(store, run, block_index, error, &stderr);
        }
        let failure = match cleanup {
            Ok(()) => result?,
            Err(fault) => Some(trial_failure(None, fault.status, fault.detail)),
        };
        if failure
            .as_ref()
            .is_some_and(|failure| failure.status == Status::Cancelled)
        {
            return Err(cancelled_error());
        }
        let status = if failure.is_some() {
            RunStatus::Failed
        } else if block_index + 1 == run.schedule.len() {
            RunStatus::Complete
        } else {
            RunStatus::InProgress
        };
        store.finish_block(run, block_index, status, failure.clone(), &stderr)?;
        if status != RunStatus::InProgress {
            return Ok(summary(&run.run_id, status, failure.as_ref()));
        }
    }
    Err(Error::new(
        "integrity_failed",
        "in-progress run has no remaining block",
    ))
}

fn invalidate(
    store: &mut Store,
    run: &RunRecord,
    block: usize,
    error: Error,
    stderr: &[u8],
) -> Result<RunSummary> {
    // Record invalidation even if the quota leaves no room for diagnostics.
    let failure = trial_failure(None, Status::Compromised, &error.detail);
    match store.finish_block(
        run,
        block,
        RunStatus::Invalidated,
        Some(failure.clone()),
        stderr,
    ) {
        Err(write) if write.status == "disk_full" && !stderr.is_empty() => {
            store.finish_block(run, block, RunStatus::Invalidated, Some(failure), &[])?;
        }
        other => other?,
    }
    Err(error)
}

fn differences(
    requested: &BTreeMap<String, Value>,
    effective: &BTreeMap<String, Value>,
) -> Vec<SettingMismatch> {
    requested
        .keys()
        .chain(effective.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|key| {
            let (requested, effective) = (requested.get(key), effective.get(key));
            (requested != effective).then(|| SettingMismatch {
                key: key.clone(),
                requested: requested.cloned(),
                effective: effective.cloned(),
            })
        })
        .collect()
}

fn phase(
    provider: &mut MockProvider,
    phase: Phase,
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> std::result::Result<Outcome, TrialFailure> {
    let context = deadlines.context(phase, cancelled);
    context
        .check()
        .and_then(|()| provider.phase(phase, context))
        .map_err(|Fault { status, detail }| trial_failure(Some(phase), status, detail))
}

fn phases(
    provider: &mut MockProvider,
    work: &[Phase],
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> std::result::Result<(), TrialFailure> {
    for &step in work {
        phase(provider, step, deadlines, cancelled)?;
    }
    Ok(())
}

fn trial_failure(phase: Option<Phase>, status: Status, detail: impl Into<String>) -> TrialFailure {
    TrialFailure {
        phase,
        status,
        detail: detail.into(),
    }
}

fn provider_error(failure: &TrialFailure) -> Error {
    let status = match failure.status {
        Status::Cancelled => return cancelled_error(),
        Status::MissingCapability => "missing_capability",
        Status::Compromised => "compromised",
        Status::DeadlineExceeded => "deadline_exceeded",
        _ => "provider_failure",
    };
    Error {
        code: crate::cli::status_exit(failure.status),
        ..Error::new(status, &failure.detail)
    }
}

fn cancelled_error() -> Error {
    Error {
        code: crate::cli::status_exit(Status::Cancelled),
        ..Error::new("cancelled", "runner interrupted")
    }
}

fn incompatible(detail: impl Into<String>) -> Error {
    Error {
        code: 6,
        ..Error::new("incompatible_resume", detail)
    }
}

pub(crate) fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?
        .as_millis() as u64)
}

#[derive(Serialize)]
pub(crate) struct RunSummary {
    run_id: String,
    pub status: RunStatus,
    pub failure: Option<TrialFailure>,
}

fn summary(id: &str, status: RunStatus, failure: Option<&TrialFailure>) -> RunSummary {
    RunSummary {
        run_id: id.to_owned(),
        status,
        failure: failure.cloned(),
    }
}
