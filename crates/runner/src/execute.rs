use crate::{
    Deadlines,
    bench_error::{Error, Result},
    environment,
    host::{self, HostProbe, MacHost, PoweredHost},
    measurement::ProcessMemory,
    power::{AssertionApi, MacAssertions},
    record::{
        BlockResult, BlockStatus, OTHER_CPU_RUN_REVISION, ProviderIdentity, RUN_REVISION,
        RunRecord, RunStatus, SettingMismatch, TrialFailure, TrialProvenance, TrialRecord,
    },
    run_provider::RunProvider,
    store::{PendingProvider, Store, artifact, data_root, exclusive_lock},
    suite::{
        AdapterKind, Block, Instance, LoadedSuite, RecoveryFailure, STUDY_LABEL, Suite, TrialKind,
        hash_file,
    },
    thresholds::{ThresholdCommitment, ThresholdFile},
};
use resut_bench_adapters::{
    EngineModelSource, ExternalModel, Fault, MemoryCounters, Mode, Outcome, Phase, PhaseData,
    Provider, Status,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

pub(crate) fn new_run(
    path: &Path,
    digest: Option<&str>,
    thresholds: Option<&Path>,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let loaded = LoadedSuite::read(path, digest)?;
    if loaded.suite.host_policy.study() && thresholds.is_some() {
        return Err(Error::invalid(STUDY_LABEL));
    }
    let thresholds = thresholds
        .map(|path| ThresholdFile::read(path).and_then(|(file, _)| file.commit()))
        .transpose()?;
    let mut store = Store::writer(&data_root()?)?;
    check_pending(&mut store)?;
    start_run(
        &mut store,
        loaded,
        path,
        thresholds.as_ref(),
        &mut MacHost,
        &MacAssertions,
        cancelled,
    )
}

fn start_run(
    store: &mut Store,
    loaded: LoadedSuite,
    path: &Path,
    thresholds: Option<&ThresholdCommitment>,
    probe: &mut dyn HostProbe,
    assertions: &dyn AssertionApi,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let _cooperating = loaded
        .suite
        .cooperating_lock
        .as_deref()
        .map(exclusive_lock)
        .transpose()?;
    require_real_opt_in(&loaded.suite)?;
    let policy = &loaded.suite.host_policy;
    let mut probe = PoweredHost::new(probe, assertions, policy);
    let environment = environment::identity()?;
    // Check power before provider discovery, which can start an Engine probe.
    let baseline = policy.keep_awake.then(|| probe.snapshot(policy, &[]));
    let power_failure = baseline
        .as_ref()
        .filter(|state| !state.power_verified())
        .map(|_| {
            trial_failure(
                None,
                Status::Compromised,
                "host policy refused work at baseline: power assertions could not be verified",
            )
        });
    let (providers, receipt_seed) = if power_failure.is_none() {
        identities(store, &loaded.suite, cancelled)?
    } else {
        (Vec::new(), None)
    };
    let schedule = if power_failure.is_none() {
        admitted_schedule(&loaded.suite, &providers)
    } else {
        Vec::new()
    };
    let (status, failure) = if let Some(failure) = power_failure {
        (RunStatus::HostRefused, Some(failure))
    } else if schedule.is_empty()
        && let Some(failure) = providers
            .iter()
            .find_map(|provider| provider.admission_failure.clone())
    {
        (RunStatus::Failed, Some(failure))
    } else {
        (RunStatus::InProgress, None)
    };
    let run = RunRecord {
        run_revision: RUN_REVISION,
        run_id: store.new_id()?,
        created_at_unix_ms: now()?,
        status,
        failure,
        suite: artifact(&loaded.bytes),
        suite_source: std::path::absolute(path)?,
        comparison_category: loaded.suite.comparison_category,
        study_label: policy.study().then(|| STUDY_LABEL.into()),
        host_policy: loaded.suite.host_policy.clone(),
        host_baseline: baseline.unwrap_or_else(|| probe.snapshot(policy, &[])),
        environment,
        providers,
        schedule,
        finished_blocks: 0,
        block_results: Vec::new(),
        trials: Vec::new(),
    };
    store.create(&run, &loaded.bytes, thresholds)?;
    if run.status != RunStatus::InProgress {
        return Ok(summary(&run, run.status, run.failure.as_ref()));
    }
    execute(
        store,
        &run,
        &loaded.suite,
        receipt_seed.as_ref(),
        &mut probe,
        cancelled,
    )
}

pub(crate) fn resume(
    id: &str,
    path: Option<&Path>,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let mut store = Store::writer(&data_root()?)?;
    check_pending(&mut store)?;
    let run = store.show(id)?;
    if run.host_policy.study() {
        return Err(Error::invalid(
            "start a fresh observation study to preserve block history",
        ));
    }
    let mut loaded = LoadedSuite::parse(store.read_object(&run.suite)?, Some(&run.suite.sha256))?;
    loaded.suite.require_full_models()?;
    loaded.resolve_paths(&run.suite_source)?;
    let _cooperating = loaded
        .suite
        .cooperating_lock
        .as_deref()
        .map(exclusive_lock)
        .transpose()?;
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
        check_pins(instance, loaded.suite.external_model(instance), expected)?;
    }
    if run.status == RunStatus::HostRefused && run.providers.is_empty() {
        return Ok(summary(&run, run.status, run.failure.as_ref()));
    }
    require_real_opt_in(&loaded.suite)?;
    let mut host = MacHost;
    let mut probe = PoweredHost::new(&mut host, &MacAssertions, &run.host_policy);
    if run.host_policy.keep_awake && !probe.snapshot(&run.host_policy, &[]).power_verified() {
        return Err(Error {
            code: 7,
            ..Error::new(
                "host_refused",
                "host policy refused resume: power assertions could not be verified",
            )
        });
    }
    let (mut providers, receipt_seed) = identities(&store, &loaded.suite, cancelled)?;
    for (current, recorded) in providers.iter_mut().zip(&run.providers) {
        // Keep the original identity (and trial provenance) for legacy runs.
        if recorded.engine_model_source.is_none()
            && current.engine_model_source == Some(EngineModelSource::EngineStore)
        {
            current.engine_model_source = None;
        }
    }
    if providers != run.providers {
        return Err(incompatible("reported provider identity differs"));
    }
    if run.schedule != admitted_schedule(&loaded.suite, &providers) {
        return Err(Error::new(
            "integrity_failed",
            "stored schedule differs from immutable suite",
        ));
    }
    if run.status != RunStatus::InProgress {
        return Ok(summary(&run, run.status, run.failure.as_ref()));
    }
    execute(
        &mut store,
        &run,
        &loaded.suite,
        receipt_seed.as_ref(),
        &mut probe,
        cancelled,
    )
}

fn check_pending(store: &mut Store) -> Result<()> {
    let Some(pending) = store.pending_provider()? else {
        return Ok(());
    };
    let detail = match &pending {
        PendingProvider::Block {
            run_id,
            block_index,
            attempt,
            scratch,
        } => format!(
            "provider termination unverified for run {run_id}, block {block_index}, attempt {attempt}; preserved scratch {}",
            scratch.display()
        ),
        PendingProvider::Probe {
            instance_id,
            scratch,
        } => format!(
            "preflight probe termination unverified for {instance_id}; preserved scratch {}",
            scratch.display()
        ),
    };
    let failure = trial_failure(None, Status::Compromised, detail);
    store.record_unverified_provider(&pending, &failure)?;
    Err(provider_error(&failure))
}

fn admitted_schedule(suite: &Suite, providers: &[ProviderIdentity]) -> Vec<Block> {
    let rejected: BTreeSet<_> = providers
        .iter()
        .filter(|provider| provider.admission_failure.is_some())
        .map(|provider| provider.instance_id.as_str())
        .collect();
    let mut schedule = suite.schedule();
    schedule.retain(|block| !rejected.contains(block.instance_id.as_str()));
    schedule
}

fn require_real_opt_in(suite: &Suite) -> Result<()> {
    for instance in &suite.providers {
        #[cfg(test)]
        if instance.settings.test_pins.is_some() {
            continue;
        }
        if instance.adapter != AdapterKind::Mock
            && std::env::var("RESUT_BENCH_REAL").as_deref() != Ok("1")
        {
            return Err(Error {
                code: 3,
                ..Error::new(
                    "unsupported",
                    "real provider runs require RESUT_BENCH_REAL=1",
                )
            });
        }
    }
    Ok(())
}

fn identities(
    store: &Store,
    suite: &Suite,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<ProviderIdentity>, Option<TempDir>)> {
    let deadlines = suite.phase_deadlines();
    let mut cache_probe_deadlines = deadlines.clone();
    for phase in [Phase::Capabilities, Phase::Preflight] {
        cache_probe_deadlines.allow_at_least(phase, Duration::from_secs(120));
    }
    let mut receipt_seed: Option<TempDir> = None;
    let mut verified_snapshots = BTreeSet::new();
    let mut klein_identities = BTreeMap::new();
    for instance in &suite.providers {
        if let Some(kind) = instance.adapter.klein() {
            let paths = instance.klein_paths();
            let model = suite.external_model(instance);
            let pins = instance.klein_pins(kind, model);
            let context = deadlines.context(Phase::Preflight, cancelled);
            pins.verify_files(&paths, context).map_err(provider_fault)?;
            if verified_snapshots.insert((paths.snapshot.clone(), pins.inventory)) {
                pins.verify_snapshot(&paths.snapshot, model, context)
                    .map_err(provider_fault)?;
            }
            klein_identities.insert(
                &instance.id,
                discover_klein(store, instance, model, &deadlines, cancelled)?,
            );
        }
    }
    let configured_pins = suite
        .providers
        .iter()
        .map(|instance| {
            if klein_identities.contains_key(&instance.id) {
                Ok(None)
            } else {
                pins(instance).map(Some)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    if !suite.aa_control {
        let mut daemons = BTreeSet::new();
        for digest in configured_pins
            .iter()
            .flatten()
            .filter_map(|pins| Some((pins.daemon.as_ref()?, &pins.resources)))
        {
            if !daemons.insert(digest) {
                return Err(Error::invalid(
                    "identical Engine daemon and resource digests require aa_control = true",
                ));
            }
        }
    }
    let providers = suite
        .providers
        .iter()
        .zip(configured_pins)
        .map(|(instance, pins)| {
            let Some(Pins {
                resources,
                executable,
                scenario,
                daemon,
            }) = pins
            else {
                return Ok(klein_identities
                    .remove(&instance.id)
                    .expect("Klein preflight identity"));
            };
            let mut scratch = RunProvider::engine_scratch(store, instance)?;
            let mut provider = RunProvider::new(
                instance,
                scratch.path(),
                daemon.as_deref(),
                suite.sample_interval_ms,
                suite.external_model(instance),
            )?;
            if let RunProvider::Engine(engine) = &mut provider {
                engine.set_workloads(suite.engine_settings(instance));
            }
            let outcome = phase(&mut provider, Phase::Discover, &deadlines, cancelled)
                .map_err(|failure| provider_error(&failure))?;
            let Outcome::Supported(PhaseData::Discovery { mut build_id, mode }) = outcome else {
                return Err(Error::new(
                    "provider_failure",
                    "discovery did not report a build identity",
                ));
            };
            let mut engine_build = None;
            let mut engine_model_source = None;
            let mut z_image_scheduler = None;
            let mut admission_failure = None;
            if let RunProvider::Engine(engine) = &mut provider {
                let info = engine.build().expect("discovered Engine identity").clone();
                if info["binary_sha256"] != executable {
                    return Err(incompatible(
                        "reported CLI digest differs from the configured executable",
                    ));
                }
                build_id = format!(
                    "{} {} {} {} features={} resut={} resutd={}{}",
                    info["engine_version"].as_str().unwrap_or_default(),
                    build_id,
                    info["variant"].as_str().unwrap_or_default(),
                    info["profile"].as_str().unwrap_or_default(),
                    info["features"],
                    executable,
                    daemon.as_deref().expect("daemon digest"),
                    if info["dirty"] == true {
                        " (dirty, not reproducible)"
                    } else {
                        ""
                    },
                );
                if info["engine_version"]
                    .as_str()
                    .is_some_and(|v| v.starts_with("0.7."))
                    && resources.is_none()
                {
                    return Err(incompatible(
                        "Engine 0.7 requires all four Swift resource bundles beside resutd",
                    ));
                }
                if let Some(digest) = resources {
                    build_id.push_str(&format!(" resources={digest}"));
                }
                engine_build = Some(info);
                let cache = engine.model_source() == EngineModelSource::HuggingFaceCache;
                let probe_deadlines = if cache {
                    if let Some(seed) = &receipt_seed {
                        engine
                            .seed_verification_receipts(seed.path())
                            .map_err(provider_fault)?;
                    }
                    &cache_probe_deadlines
                } else {
                    &deadlines
                };
                admission_failure = probe_engine(
                    engine.as_mut(),
                    store,
                    instance,
                    &mut scratch,
                    probe_deadlines,
                    cancelled,
                )?;
                if admission_failure.is_none() {
                    engine_model_source = Some(engine.model_source());
                }
                z_image_scheduler = engine.z_image_scheduler().map(str::to_owned);
                if cache {
                    // The probe has stopped. Keep its receipts, including any
                    // added by a build that recognizes more model pins.
                    receipt_seed = Some(scratch);
                }
            }
            let identity = ProviderIdentity {
                instance_id: instance.id.clone(),
                adapter: instance.adapter,
                build_id,
                mode,
                executable_sha256: executable,
                scenario_sha256: scenario,
                daemon_sha256: daemon,
                engine_build,
                engine_model_source,
                z_image_scheduler,
                klein_pins: None,
                admission_failure,
            };
            check_pins(instance, suite.external_model(instance), &identity)?;
            Ok(identity)
        })
        .collect::<Result<_>>()?;
    Ok((providers, receipt_seed))
}

fn discover_klein(
    store: &Store,
    instance: &Instance,
    model: ExternalModel,
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> Result<ProviderIdentity> {
    let kind = instance.adapter.klein().expect("Klein adapter kind");
    let pins = instance.klein_pins(kind, model);
    let mut scratch = store.scratch()?;
    let mut provider = RunProvider::new(instance, scratch.path(), None, 10, model)?;
    store.mark_provider(&PendingProvider::Probe {
        instance_id: instance.id.clone(),
        scratch: scratch.path().to_owned(),
    })?;
    let discovery = phase(&mut provider, Phase::Discover, deadlines, cancelled);
    if let Err(fault) = provider.cleanup() {
        scratch.disable_cleanup(true);
        return Err(provider_fault(fault));
    }
    store.clear_provider()?;
    let Outcome::Supported(PhaseData::Discovery { build_id, mode }) =
        discovery.map_err(|failure| provider_error(&failure))?
    else {
        return Err(Error::new(
            "provider_failure",
            "Klein discovery did not report an identity",
        ));
    };
    Ok(ProviderIdentity {
        instance_id: instance.id.clone(),
        adapter: instance.adapter,
        build_id,
        mode,
        executable_sha256: pins
            .mflux_cli
            .clone()
            .unwrap_or_else(|| pins.python.clone()),
        scenario_sha256: None,
        daemon_sha256: None,
        engine_build: None,
        engine_model_source: None,
        z_image_scheduler: None,
        klein_pins: Some(pins.identity()),
        admission_failure: None,
    })
}

fn probe_engine(
    provider: &mut dyn Provider,
    store: &Store,
    instance: &Instance,
    scratch: &mut tempfile::TempDir,
    deadlines: &Deadlines,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<TrialFailure>> {
    store.mark_provider(&PendingProvider::Probe {
        instance_id: instance.id.clone(),
        scratch: scratch.path().to_owned(),
    })?;
    let admission = phases(
        provider,
        &[Phase::Start, Phase::Capabilities, Phase::Preflight],
        deadlines,
        cancelled,
    );
    let teardown = phases(
        provider,
        &[Phase::Stop, Phase::VerifyTermination],
        deadlines,
        &|| false,
    );
    if let Err(failure) = teardown {
        scratch.disable_cleanup(true);
        return Err(provider_error(&trial_failure(
            failure.phase,
            Status::Compromised,
            format!(
                "Engine preflight probe for {}: {}; preserved scratch {}",
                instance.id,
                failure.detail,
                scratch.path().display(),
            ),
        )));
    }
    store.clear_provider()?;
    match admission {
        Ok(()) => Ok(None),
        Err(failure)
            if matches!(failure.phase, Some(Phase::Capabilities | Phase::Preflight))
                && failure.status == Status::Unsupported =>
        {
            Ok(Some(failure))
        }
        Err(failure) => Err(provider_error(&failure)),
    }
}

const BUNDLES: [&str; 4] = [
    "Resut_ResutMetal.bundle",
    "Resut_ResutModels.bundle",
    "Resut_ResutEngine.bundle",
    "Resut_ResutContracts.bundle",
];

fn resource_digest(binary: &Path) -> Result<Option<String>> {
    use std::fs;
    fn collect(
        root: &Path,
        relative: &Path,
        files: &mut BTreeMap<std::path::PathBuf, String>,
    ) -> Result<()> {
        let path = root.join(relative);
        let kind = fs::symlink_metadata(&path)?.file_type();
        if kind.is_dir() {
            for entry in fs::read_dir(path)? {
                collect(root, &relative.join(entry?.file_name()), files)?;
            }
        } else if kind.is_file() {
            files.insert(relative.to_owned(), hash_file(&path)?);
        } else {
            return Err(incompatible(
                "Engine resources must be regular files or directories",
            ));
        }
        Ok(())
    }

    let root = binary.parent().expect("configured binary path");
    if !root.join(BUNDLES[0]).try_exists()? {
        return Ok(None);
    }
    let mut files = BTreeMap::new();
    for bundle in BUNDLES {
        let before = files.len();
        if !root.join(bundle).is_dir() {
            return Err(incompatible(format!("missing Engine bundle {bundle}")));
        }
        collect(root, Path::new(bundle), &mut files)?;
        if files.len() == before {
            return Err(incompatible(format!("empty Engine bundle {bundle}")));
        }
    }
    // A NUL terminates each relative Unix path, followed by a fixed-width digest.
    let mut inventory = Vec::new();
    for (path, digest) in files {
        inventory.extend_from_slice(path.as_os_str().as_encoded_bytes());
        inventory.push(0);
        inventory.extend_from_slice(digest.as_bytes());
    }
    Ok(Some(crate::suite::hash(&inventory)))
}

struct Pins {
    resources: Option<String>,
    executable: String,
    scenario: Option<String>,
    daemon: Option<String>,
}

fn pins(instance: &Instance) -> Result<Pins> {
    let executable = hash_file(&instance.executable)?;
    let scenario = instance
        .settings
        .scenario
        .as_deref()
        .map(hash_file)
        .transpose()?;
    let daemon = instance
        .settings
        .daemon
        .as_deref()
        .map(hash_file)
        .transpose()?;
    Ok(Pins {
        resources: instance
            .settings
            .daemon
            .as_deref()
            .map(resource_digest)
            .transpose()?
            .flatten(),
        executable,
        scenario,
        daemon,
    })
}

fn check_pins(
    instance: &Instance,
    model: ExternalModel,
    expected: &ProviderIdentity,
) -> Result<()> {
    let mismatch =
        |reason: &str| incompatible(format!("provider instance {}: {reason}", instance.id));
    if instance.id != expected.instance_id || instance.adapter != expected.adapter {
        return Err(mismatch("instance identity differs"));
    }
    if let Some(kind) = instance.adapter.klein() {
        let pins = instance.klein_pins(kind, model);
        if expected.klein_pins.as_ref() != Some(&pins.identity()) {
            return Err(mismatch("Klein installation or snapshot pins differ"));
        }
        return Ok(());
    }
    let pins = pins(instance).map_err(|error| mismatch(&error.detail))?;
    if pins.executable != expected.executable_sha256 || pins.scenario != expected.scenario_sha256 {
        return Err(mismatch("executable or scenario digest differs"));
    }
    if pins.resources.as_deref() != expected.engine_resources() {
        return Err(mismatch("Engine resource digest differs"));
    }
    if pins.daemon != expected.daemon_sha256 {
        return Err(mismatch("daemon digest differs"));
    }
    Ok(())
}

fn begin_attempt(
    store: &mut Store,
    run: &RunRecord,
    block_index: usize,
    mode: Mode,
) -> Result<BlockResult> {
    let block = &run.schedule[block_index];
    let previous = run
        .block_results
        .iter()
        .rev()
        .find(|attempt| attempt.block_index == block_index);
    if let Some(previous) = previous
        && mode == Mode::PerInvocation
    {
        return Ok(previous.clone());
    }

    let (attempt, first_trial_id) = if let Some(previous) = previous {
        let max_planned = run
            .schedule
            .last()
            .and_then(|block| block.trials.last())
            .expect("validated schedule has trials")
            .trial_id;
        let first = run
            .block_results
            .iter()
            .map(|block| u64::from(block.first_trial_id) + block.trial_count as u64)
            .fold(u64::from(max_planned) + 1, u64::max);
        let last = first + block.trials.len() as u64 - 1;
        if last > u64::from(u32::MAX) {
            return Err(Error::new(
                "trial_id_exhausted",
                "no trial IDs remain for the block",
            ));
        }
        (previous.attempt + 1, first as u32)
    } else {
        (1, block.trials[0].trial_id)
    };
    let result = BlockResult {
        block_index,
        attempt,
        status: BlockStatus::InProgress,
        excluded_from_statistics: true,
        first_trial_id,
        trial_count: block.trials.len(),
        started_trials: 0,
        host_before: Vec::new(),
        host_after: Vec::new(),
        host_samples: Vec::new(),
        recovery: None,
        lifetime_memory: None,
        daemon_identification: None,
        measurement_lease: None,
        failure: None,
        stderr: None,
    };
    store.begin_block(run, &result, previous)?;
    Ok(result)
}

fn execute(
    store: &mut Store,
    run: &RunRecord,
    suite: &Suite,
    receipt_seed: Option<&TempDir>,
    probe: &mut dyn HostProbe,
    cancelled: &dyn Fn() -> bool,
) -> Result<RunSummary> {
    let deadlines = suite.phase_deadlines();
    let finished: BTreeSet<_> = run.trials.iter().map(|trial| trial.trial_id).collect();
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
        let model = suite.external_model(instance);
        let mut attempt = begin_attempt(store, run, block_index, identity.mode)?;
        if let Err(error) = check_pins(instance, model, identity) {
            return invalidate(store, run, &mut attempt, error, &[]);
        }
        let before = host::check(probe, &run.host_policy, &[], &run.host_baseline, cancelled);
        let refusal = host_refusal(&before, run, "before block");
        attempt.host_before.push(before);
        store.save_attempt(run, &attempt)?;
        if cancelled() {
            return Err(cancelled_error());
        }
        if let Some(failure) = refusal {
            return refuse_block(store, run, &mut attempt, failure, &[]);
        }

        let mut scratch = RunProvider::engine_scratch(store, instance)?;
        let mut provider = RunProvider::new(
            instance,
            scratch.path(),
            identity.daemon_sha256.as_deref(),
            suite.sample_interval_ms,
            model,
        )?;
        let engine = instance.adapter == AdapterKind::ResutEngine;
        let klein = instance.adapter.klein().is_some();
        if let RunProvider::Engine(engine) = &mut provider {
            engine.set_workloads(suite.engine_settings(instance));
            provider.prepare_engine(identity, receipt_seed.map(TempDir::path))?;
        }
        store.mark_provider(&PendingProvider::Block {
            run_id: run.run_id.clone(),
            block_index,
            attempt: attempt.attempt,
            scratch: scratch.path().to_owned(),
        })?;
        let mut run_block = |provider: &mut RunProvider,
                             attempt: &mut BlockResult|
         -> Result<Option<TrialFailure>> {
            if !engine
                && let Err(failure) = phases(
                    provider,
                    &[
                        Phase::Capabilities,
                        Phase::Preflight,
                        Phase::Start,
                        Phase::Load,
                    ],
                    &deadlines,
                    cancelled,
                )
            {
                return Ok(Some(failure));
            }

            for (index, slot) in block.trials.iter().enumerate() {
                let trial_id = attempt.first_trial_id + index as u32;
                if finished.contains(&trial_id) {
                    continue;
                }

                let mut trial_scratch = if engine || klein {
                    tempfile::tempdir_in(scratch.path())?
                } else {
                    store.scratch()?
                };
                let workload = suite.workload(slot.alternate);
                let mut requested = instance.request(workload, slot);
                if engine && requested["model"] == resut_bench_adapters::Z_IMAGE_MODEL {
                    let scheduler = identity.z_image_scheduler.as_deref().ok_or_else(|| {
                        Error::new(
                            "integrity_failed",
                            "admitted Engine Z-Image scheduler missing",
                        )
                    })?;
                    requested.insert("scheduler".into(), Value::String(scheduler.into()));
                }
                provider.configure_trial(trial_scratch.path(), requested.clone(), slot.kind);
                let started = now()?;
                // Persist admission before sending any trial request. A killed
                // worker can leave an admitted slot without a finished record.
                if attempt.started_trials <= index {
                    attempt.started_trials = index + 1;
                    store.save_attempt(run, attempt)?;
                }
                let mut effective = None;
                let result = (|| -> std::result::Result<(), TrialFailure> {
                    if slot.kind == TrialKind::ProcessCold {
                        return phase(provider, Phase::Start, &deadlines, cancelled).map(|_| ());
                    }
                    if slot.kind == TrialKind::Warmup {
                        phase(provider, Phase::Warmup, &deadlines, cancelled)?;
                    }
                    match phase(provider, Phase::Generate, &deadlines, cancelled)? {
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
                                "provider did not report trial settings",
                            ));
                        }
                    }
                    phase(provider, Phase::Collect, &deadlines, cancelled)?;
                    Ok(())
                })();

                if slot.kind == TrialKind::ProcessCold {
                    attempt.daemon_identification = provider.daemon_identification();
                }
                let mismatches = effective
                    .as_ref()
                    .map(|effective| differences(&requested, effective, engine, klein))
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
                    if klein {
                        trial_scratch.disable_cleanup(true);
                    }
                    failure = Some(trial_failure(None, fault.status, fault.detail));
                }
                let stderr = provider.take_stderr();
                let mut evidence = provider.evidence(
                    identity.mode,
                    slot.kind,
                    suite.sample_interval_ms,
                    resut_bench_adapters::reads_weights_per_job(&workload.model),
                );
                if run.run_revision < OTHER_CPU_RUN_REVISION {
                    evidence.metrics.other_cpu_percent = None;
                }
                if failure
                    .as_ref()
                    .is_some_and(|failure| failure.status == Status::Cancelled)
                {
                    return Ok(failure);
                }

                let mut record = TrialRecord {
                    trial_id,
                    instance_id: instance.id.clone(),
                    provider_build_id: identity.build_id.clone(),
                    provider_job_id: evidence.job_id,
                    round: block.round,
                    position: block.position,
                    block_attempt: attempt.attempt,
                    block_trial_index: index,
                    kind: slot.kind,
                    engine_phase: evidence.engine_phase,
                    warmup_excluded: slot.kind == TrialKind::Warmup,
                    started_at_unix_ms: started,
                    metrics: evidence.metrics,
                    host_compromised: attempt.host_compromised(&run.host_policy),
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
                        output_source: evidence.output.as_ref().map(|_| evidence.source),
                    },
                };
                store.commit_trial(
                    run,
                    attempt,
                    &mut record,
                    evidence.output.as_deref(),
                    &stderr,
                )?;
                if failure.is_some() {
                    return Ok(failure);
                }
                if slot.kind == TrialKind::ProcessCold
                    && let RunProvider::Engine(provider) = provider
                {
                    let holder = format!("{}-{block_index}-{}", run.run_id, attempt.attempt);
                    let result = provider.acquire_measurement_lease(
                        &holder,
                        deadlines.context(Phase::Start, cancelled),
                    );
                    attempt.measurement_lease = provider.measurement_lease().cloned();
                    store.save_attempt(run, attempt)?;
                    if let Err(fault) = result {
                        return Ok(Some(trial_failure(None, fault.status, fault.detail)));
                    }
                }
            }
            Ok(phases(
                provider,
                if klein {
                    &[Phase::Unload, Phase::Stop]
                } else {
                    &[Phase::Unload, Phase::Stop, Phase::VerifyTermination]
                },
                &deadlines,
                cancelled,
            )
            .err())
        };
        let ((result, klein_attestation, cleanup, teardown_finished), host_samples) =
            host::sample_block(probe, run.host_policy.study_sample_interval_ms, || {
                let result = run_block(&mut provider, &mut attempt);

                let klein_attestation = if klein && provider.cleanup().is_ok() {
                    phase(&mut provider, Phase::VerifyTermination, &deadlines, &|| {
                        false
                    })
                    .err()
                } else {
                    None
                };
                let cleanup = provider.cleanup();
                (result, klein_attestation, cleanup, Instant::now())
            });
        attempt.host_samples = host_samples;
        if let RunProvider::Engine(provider) = &provider {
            attempt.measurement_lease = provider.measurement_lease().cloned();
            store.save_attempt(run, &attempt)?;
        }
        if cleanup.is_ok() {
            store.clear_provider()?;
        } else {
            scratch.disable_cleanup(true);
        }
        let stderr = provider.take_stderr();
        let owned = provider.unverified_owned_processes();
        let after = if run.host_policy.study() && cleanup.is_ok() {
            let (after, recovery) = host::study_recovery(
                probe,
                &run.host_policy,
                &owned,
                &run.host_baseline,
                cancelled,
                teardown_finished,
            );
            attempt.recovery = Some(recovery);
            after
        } else {
            host::check(
                probe,
                &run.host_policy,
                &owned,
                &run.host_baseline,
                cancelled,
            )
        };
        let refusal = host_refusal(
            &after,
            run,
            "before the next block after failed teardown recovery",
        );
        attempt.host_after.push(after);
        if identity.mode == Mode::Resident {
            let memory = provider.take_block_high_water().unwrap_or_else(|| {
                MemoryCounters::unavailable("resident lifetime resource usage was not obtained")
            });
            attempt.lifetime_memory = Some(ProcessMemory::high_water(memory));
        }
        if let Err(error) = check_pins(instance, model, identity) {
            return invalidate(store, run, &mut attempt, error, &stderr);
        }
        if let Some(failure) = &klein_attestation
            && failure.status == Status::IncompatibleVersion
        {
            return invalidate(store, run, &mut attempt, provider_error(failure), &stderr);
        }
        let failure = match (cleanup, result) {
            (Err(fault), _) => Some(trial_failure(None, fault.status, fault.detail)),
            (Ok(()), Ok(failure)) => klein_attestation.or(failure),
            (Ok(()), Err(error)) => {
                store.save_attempt(run, &attempt)?;
                return Err(error);
            }
        };
        if failure
            .as_ref()
            .map_or_else(cancelled, |failure| failure.status == Status::Cancelled)
        {
            if identity.mode == Mode::Resident {
                attempt.set_status(BlockStatus::Interrupted);
            }
            store.save_attempt(run, &attempt)?;
            return Err(cancelled_error());
        }
        let (status, block_status, failure) = if let Some(failure) = failure {
            let block_status = if failure.status == Status::Compromised {
                BlockStatus::Compromised
            } else {
                BlockStatus::Failed
            };
            (RunStatus::Failed, block_status, Some(failure))
        } else {
            let block_status = if attempt.host_compromised(&run.host_policy) {
                BlockStatus::Compromised
            } else {
                BlockStatus::Complete
            };
            if block_index + 1 == run.schedule.len() {
                (RunStatus::Complete, block_status, None)
            } else if refusal.is_some() {
                (RunStatus::HostRefused, block_status, refusal)
            } else {
                (RunStatus::InProgress, block_status, None)
            }
        };
        store.finish_block(
            run,
            &mut attempt,
            status,
            block_status,
            failure.as_ref(),
            &stderr,
        )?;
        if status != RunStatus::InProgress {
            return Ok(summary(run, status, failure.as_ref()));
        }
    }
    Err(Error::new(
        "integrity_failed",
        "in-progress run has no remaining block",
    ))
}

fn host_refusal(check: &host::HostCheck, run: &RunRecord, boundary: &str) -> Option<TrialFailure> {
    let refuse = match run.host_policy.on_recovery_failure {
        RecoveryFailure::Refuse => !check.violations.is_empty(),
        RecoveryFailure::Compromised => false,
        RecoveryFailure::Record => host::violates_admission(&check.violations, &run.host_policy),
    };
    refuse.then(|| {
        trial_failure(
            None,
            Status::Compromised,
            format!(
                "host policy refused work {boundary}: {:?}",
                check.violations
            ),
        )
    })
}

fn refuse_block(
    store: &mut Store,
    run: &RunRecord,
    attempt: &mut BlockResult,
    failure: TrialFailure,
    stderr: &[u8],
) -> Result<RunSummary> {
    let status = RunStatus::HostRefused;
    store.finish_block(
        run,
        attempt,
        status,
        BlockStatus::HostRefused,
        Some(&failure),
        stderr,
    )?;
    Ok(summary(run, status, Some(&failure)))
}

fn invalidate(
    store: &mut Store,
    run: &RunRecord,
    block: &mut BlockResult,
    error: Error,
    stderr: &[u8],
) -> Result<RunSummary> {
    // Record invalidation even if the quota leaves no room for diagnostics.
    let failure = trial_failure(None, Status::Compromised, &error.detail);
    match store.finish_block(
        run,
        block,
        RunStatus::Invalidated,
        BlockStatus::Invalidated,
        Some(&failure),
        stderr,
    ) {
        Err(write) if write.status == "disk_full" && !stderr.is_empty() => {
            store.finish_block(
                run,
                block,
                RunStatus::Invalidated,
                BlockStatus::Invalidated,
                Some(&failure),
                &[],
            )?;
        }
        other => other?,
    }
    Err(error)
}

fn differences(
    requested: &BTreeMap<String, Value>,
    effective: &BTreeMap<String, Value>,
    engine: bool,
    klein: bool,
) -> Vec<SettingMismatch> {
    requested
        .keys()
        .chain(effective.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|key| {
            !(engine && key.as_str() == "prompt" || (engine || klein) && key.as_str() == "reported")
        })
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
    provider: &mut dyn Provider,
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
    provider: &mut dyn Provider,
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
        Status::Unsupported => "unsupported",
        Status::IncompatibleVersion => "incompatible_version",
        Status::Compromised => "compromised",
        Status::DeadlineExceeded => "deadline_exceeded",
        _ => "provider_failure",
    };
    Error {
        code: crate::cli::status_exit(failure.status),
        ..Error::new(status, &failure.detail)
    }
}

pub(crate) fn provider_fault(fault: Fault) -> Error {
    provider_error(&trial_failure(None, fault.status, fault.detail))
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
    #[serde(skip_serializing_if = "Option::is_none")]
    study_label: Option<&'static str>,
    pub status: RunStatus,
    pub failure: Option<TrialFailure>,
}

fn summary(run: &RunRecord, status: RunStatus, failure: Option<&TrialFailure>) -> RunSummary {
    RunSummary {
        run_id: run.run_id.clone(),
        study_label: run.host_policy.study().then_some(STUDY_LABEL),
        status,
        failure: failure.cloned(),
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod host_tests;

#[cfg(test)]
#[path = "klein_tests.rs"]
mod klein_tests;

#[cfg(test)]
#[path = "legacy_precision_tests.rs"]
mod legacy_precision_tests;

#[cfg(test)]
#[path = "../tests/support/suite.rs"]
mod suite_fixture;
