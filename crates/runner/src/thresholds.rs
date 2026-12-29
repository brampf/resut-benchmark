use crate::{
    bench_error::{Error, Result},
    execute::now,
    suite::{hash, read_limited},
};
use resut_bench_reporting::{Budgets, Metric, Phase};
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ThresholdFile {
    pub sha256: String,
    pub created_at_unix_ms: u64,
    pub modified_at_unix_ms: u64,
    pub metadata_changed_at_unix_ms: u64,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ThresholdCommitment {
    pub file: ThresholdFile,
    pub recorded_at_unix_ms: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Thresholds {
    pub thresholds_revision: u8,
    pub budgets: Budgets,
}

impl ThresholdFile {
    pub fn read(path: &Path) -> Result<(Self, Thresholds)> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        let before = file.metadata()?;
        let bytes = read_limited(file.try_clone()?, 16 * 1024)?;
        let after = file.metadata()?;
        let created = before.created()?;
        let modified = before.modified()?;
        if before.len() != after.len()
            || created != after.created()?
            || modified != after.modified()?
            || (before.ctime(), before.ctime_nsec()) != (after.ctime(), after.ctime_nsec())
        {
            return Err(Error::new(
                "invalid_thresholds",
                "threshold file changed while reading",
            ));
        }
        let source = std::str::from_utf8(&bytes).map_err(invalid)?;
        let thresholds: Thresholds = toml::from_str(source).map_err(invalid)?;
        if thresholds.thresholds_revision != 1
            || thresholds.budgets.is_empty()
            || thresholds.budgets.iter().any(|(phase, metrics)| {
                *phase == Phase::UnverifiedWarm
                    || metrics.is_empty()
                    || metrics.iter().any(|(metric, budget)| {
                        let allowed = match phase {
                            Phase::PracticalGeneration | Phase::PracticalModelCold => {
                                *metric == Metric::WallTime
                            }
                            Phase::PracticalBlock => *metric == Metric::PeakPhysicalFootprint,
                            _ => !matches!(
                                metric,
                                Metric::PeakPhysicalFootprint
                                    | Metric::EstimatedPeakBytes
                                    | Metric::MlxActiveBytes
                                    | Metric::MlxCachedBytes
                                    | Metric::MlxModelLoadPeakBytes
                                    | Metric::TextEncoding
                                    | Metric::FirstDenoisingStep
                                    | Metric::LaterDenoisingStepMean
                                    | Metric::Decoding
                                    | Metric::EngineRunTime
                            ),
                        };
                        !allowed || !budget.is_finite() || !(0.0..1.0).contains(budget)
                    })
            })
        {
            return Err(Error::new(
                "invalid_thresholds",
                "expected revision 1 and nonempty budgets in [0, 1) for measured timing and peak memory",
            ));
        }
        Ok((
            Self {
                sha256: hash(&bytes),
                created_at_unix_ms: millis(created)?,
                modified_at_unix_ms: millis(modified)?,
                metadata_changed_at_unix_ms: change_time_ms(&before)?,
            },
            thresholds,
        ))
    }

    pub fn commit(self) -> Result<ThresholdCommitment> {
        let recorded_at_unix_ms = now()?;
        if self.is_late(recorded_at_unix_ms) {
            return Err(Error::new(
                "invalid_thresholds",
                "threshold file has a future timestamp",
            ));
        }
        Ok(ThresholdCommitment {
            file: self,
            recorded_at_unix_ms,
        })
    }

    pub fn is_late(&self, cutoff: u64) -> bool {
        self.created_at_unix_ms > cutoff
            || self.modified_at_unix_ms > cutoff
            || self.metadata_changed_at_unix_ms > cutoff
    }
}

fn invalid(error: impl std::fmt::Display) -> Error {
    Error::new("invalid_thresholds", error.to_string())
}

fn millis(time: SystemTime) -> Result<u64> {
    let elapsed = time.duration_since(UNIX_EPOCH).map_err(invalid)?;
    u64::try_from(elapsed.as_millis()).map_err(invalid)
}

fn change_time_ms(metadata: &std::fs::Metadata) -> Result<u64> {
    // On APFS, cloning a file can preserve its birth and modification times.
    let seconds = u64::try_from(metadata.ctime()).map_err(invalid)?;
    let nanos = u64::try_from(metadata.ctime_nsec()).map_err(invalid)?;
    Ok(seconds * 1000 + nanos / 1_000_000)
}
