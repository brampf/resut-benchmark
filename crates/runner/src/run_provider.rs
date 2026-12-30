use crate::{
    bench_error::Result,
    measurement::TrialMetrics,
    record::{EnginePhase, OutputSource, ProviderIdentity},
    store::Store,
    suite::{AdapterKind, Instance, TrialKind},
};
use resut_bench_adapters::{
    DaemonIdentification, EngineModelSource, EngineProvider, ExternalModel, Fault, KleinProvider,
    MemoryCounters, MockProvider, Mode, Outcome, OwnedProcess, Phase, PhaseContext, Provider,
};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, time::Duration};
use tempfile::{Builder, TempDir};

pub(crate) enum RunProvider {
    Mock(Box<MockProvider>),
    Engine(Box<EngineProvider>),
    Klein(Box<KleinProvider>),
}

pub(crate) struct Evidence {
    pub job_id: Option<String>,
    pub output: Option<Vec<u8>>,
    pub source: OutputSource,
    pub metrics: TrialMetrics,
    pub engine_phase: Option<EnginePhase>,
}

impl RunProvider {
    pub fn engine_scratch(store: &Store, instance: &Instance) -> Result<TempDir> {
        if instance.adapter == AdapterKind::ResutEngine {
            Ok(Builder::new()
                .prefix("rb-")
                .tempdir_in(std::env::temp_dir().canonicalize()?)?)
        } else {
            store.scratch()
        }
    }

    pub fn new(
        instance: &Instance,
        scratch: &Path,
        daemon_sha256: Option<&str>,
        interval_ms: u32,
        model: ExternalModel,
    ) -> Result<Self> {
        let interval = Duration::from_millis(u64::from(interval_ms));
        if instance.adapter == AdapterKind::ResutEngine {
            let provider = EngineProvider::new(
                instance.executable.clone(),
                instance
                    .settings
                    .daemon
                    .clone()
                    .expect("validated daemon path"),
                daemon_sha256.expect("pinned daemon digest").into(),
                instance.settings.model_store.clone(),
                scratch.into(),
                interval,
            )
            .map_err(crate::execute::provider_fault)?;
            Ok(Self::Engine(Box::new(provider)))
        } else if let Some(kind) = instance.adapter.klein() {
            Ok(Self::Klein(Box::new(KleinProvider::new(
                kind,
                model,
                instance.klein_paths(),
                instance.klein_pins(kind, model),
                scratch.into(),
            ))))
        } else {
            let mut provider = MockProvider::new(
                instance.executable.clone(),
                scratch.into(),
                instance.settings.scenario.clone(),
                instance.mode(),
            );
            provider.enable_measurements(interval);
            Ok(Self::Mock(Box::new(provider)))
        }
    }

    pub fn configure_trial(
        &mut self,
        scratch: &Path,
        requested: BTreeMap<String, Value>,
        kind: TrialKind,
    ) {
        match self {
            Self::Mock(provider) => provider.configure_trial(scratch.into(), requested),
            Self::Klein(provider) => provider.configure_trial(scratch.into(), requested),
            Self::Engine(provider) if kind != TrialKind::ProcessCold => {
                let cold = match kind {
                    TrialKind::ModelCold | TrialKind::FirstJob => Some(true),
                    TrialKind::StudySwitch => None,
                    _ => Some(false),
                };
                provider.configure_trial(scratch.into(), requested, cold);
            }
            Self::Engine(_) => {}
        }
    }

    pub fn prepare_engine(
        &mut self,
        identity: &ProviderIdentity,
        seed: Option<&Path>,
    ) -> Result<()> {
        if let Self::Engine(provider) = self {
            provider.expect_build(
                identity
                    .engine_build
                    .clone()
                    .expect("Engine build discovered"),
            );
            if provider.model_source() == EngineModelSource::HuggingFaceCache
                && let Some(seed) = seed
            {
                provider
                    .seed_verification_receipts(seed)
                    .map_err(crate::execute::provider_fault)?;
            }
        }
        Ok(())
    }

    pub fn evidence(
        &mut self,
        mode: Mode,
        kind: TrialKind,
        interval: u32,
        staged: bool,
    ) -> Evidence {
        match self {
            Self::Mock(provider) => Evidence {
                job_id: None,
                output: provider.take_verified_output(),
                source: OutputSource::MockVerifiedGeneratedFile,
                metrics: TrialMetrics::new(provider.take_generation_measurements(), mode, interval),
                engine_phase: None,
            },
            Self::Klein(provider) => Evidence {
                job_id: None,
                output: provider.take_output(),
                source: match provider.model() {
                    ExternalModel::Klein => OutputSource::KleinDecodedPng,
                    ExternalModel::ZImage => OutputSource::ZImageDecodedPng,
                },
                metrics: TrialMetrics::new(provider.take_measurement(), mode, interval),
                engine_phase: None,
            },
            Self::Engine(provider) => Evidence {
                job_id: provider.take_job_id(),
                output: provider.take_output(),
                source: OutputSource::EngineVerifiedArtifact,
                metrics: TrialMetrics::new(
                    provider.take_generation(),
                    if kind == TrialKind::ProcessCold {
                        Mode::PerInvocation
                    } else {
                        mode
                    },
                    interval,
                )
                .engine(
                    (kind != TrialKind::ProcessCold).then(|| {
                        provider.take_cli_memory().unwrap_or_else(|| {
                            MemoryCounters::unavailable(
                                "generation CLI resource usage was not obtained",
                            )
                        })
                    }),
                    provider.take_measurements(),
                ),
                engine_phase: Some(match kind {
                    TrialKind::ProcessCold => EnginePhase::ProcessCold,
                    TrialKind::ModelCold => EnginePhase::ModelCold,
                    TrialKind::FirstJob => EnginePhase::FirstJob,
                    TrialKind::FollowUpJob => EnginePhase::FollowUpJob,
                    TrialKind::Warmup if staged => EnginePhase::FollowUpJob,
                    TrialKind::StudySwitch if provider.take_model_reloaded() => {
                        EnginePhase::ModelReload
                    }
                    _ => EnginePhase::Warm,
                }),
            },
        }
    }

    pub fn take_block_high_water(&mut self) -> Option<MemoryCounters> {
        match self {
            Self::Mock(provider) => provider.take_block_high_water(),
            Self::Engine(provider) => provider.take_lifetime(),
            Self::Klein(_) => None,
        }
    }

    pub fn daemon_identification(&self) -> Option<DaemonIdentification> {
        match self {
            Self::Mock(_) | Self::Klein(_) => None,
            Self::Engine(provider) => provider.daemon_identification(),
        }
    }

    pub fn unverified_owned_processes(&self) -> Vec<OwnedProcess> {
        match self {
            Self::Mock(provider) => provider.unverified_owned_processes(),
            Self::Engine(provider) => provider.unverified_owned(),
            Self::Klein(provider) => provider.unverified_owned(),
        }
    }
}

impl Provider for RunProvider {
    fn phase(
        &mut self,
        phase: Phase,
        context: PhaseContext<'_>,
    ) -> std::result::Result<Outcome, Fault> {
        match self {
            Self::Mock(provider) => provider.phase(phase, context),
            Self::Engine(provider) => provider.phase(phase, context),
            Self::Klein(provider) => provider.phase(phase, context),
        }
    }

    fn cleanup(&mut self) -> std::result::Result<(), Fault> {
        match self {
            Self::Mock(provider) => provider.cleanup(),
            Self::Engine(provider) => provider.cleanup(),
            Self::Klein(provider) => provider.cleanup(),
        }
    }

    fn take_stderr(&mut self) -> Vec<u8> {
        match self {
            Self::Mock(provider) => provider.take_stderr(),
            Self::Engine(provider) => provider.take_stderr(),
            Self::Klein(provider) => provider.take_stderr(),
        }
    }
}
