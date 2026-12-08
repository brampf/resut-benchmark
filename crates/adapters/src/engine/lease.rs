use super::{DAEMON, EngineProvider, command_error, document, malformed, validate};
use crate::{Fault, PhaseContext, Status, process::Process};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const TTL_SECONDS: u64 = 3600;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum MeasurementLease {
    Unsupported,
    Refused,
    Acquired {
        holder: String,
        acquired_unix_ms: u64,
        expires_unix_ms: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        release: Option<LeaseRelease>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeaseRelease {
    TerminatedAndReaped,
    LostAndReaped,
    Unverified,
}

pub(super) struct Holder {
    pub(super) process: Process,
    deadline: Instant,
    lost: bool,
}

impl Holder {
    fn check(&mut self) -> Result<(), Fault> {
        if !self.process.is_running()? || Instant::now() >= self.deadline {
            self.lost = true;
        }
        if self.lost {
            return Err(Fault::new(
                Status::Compromised,
                "Engine measurement lease ended before block teardown",
            ));
        }
        Ok(())
    }
}

impl EngineProvider {
    pub fn measurement_lease(&self) -> Option<&MeasurementLease> {
        self.measurement_lease.as_ref()
    }

    pub fn acquire_measurement_lease(
        &mut self,
        holder: &str,
        context: PhaseContext<'_>,
    ) -> Result<(), Fault> {
        self.measurement_lease = Some(MeasurementLease::Refused);
        if !self.lease_in_start_status
            && !super::array(&self.capabilities(context)?["models"])
                .iter()
                .any(|model| model.get("admissible_max_square").is_some())
        {
            self.measurement_lease = Some(MeasurementLease::Unsupported);
            return Ok(());
        }
        let ttl = TTL_SECONDS.to_string();
        context.check()?;
        // Use the time before spawn for a conservative local TTL bound.
        let started = Instant::now();
        let mut process = self.spawn(
            &["measurement", "lock", holder, "--ttl-seconds", &ttl],
            false,
        )?;
        let grant = (|| {
            let (exit, bytes) = process.initial_output(context)?;
            let reply = document(&bytes)?;
            if bytes[..bytes.len() - 1].contains(&b'\n') {
                return Err(malformed(
                    "Engine measurement lock must return one JSON line",
                ));
            }
            if reply.get("error_revision").is_some() {
                let exit = match exit {
                    Some(exit) => exit,
                    None => process.command_output(context, None)?.0,
                };
                return Err(command_error(exit, &reply));
            }
            validate(&DAEMON, &reply)?;
            self.check_epoch(&reply["engine"])?;
            let lease = &reply["measurement_lease"];
            let invalid_grant =
                || malformed("Engine measurement lock did not report the requested grant");
            let (Some(acquired), Some(expires)) = (
                lease["acquired_unix_ms"].as_f64(),
                lease["expires_unix_ms"].as_f64(),
            ) else {
                return Err(invalid_grant());
            };
            if reply["state"] != "ready" || lease["holder"] != holder || expires <= acquired {
                return Err(invalid_grant());
            }
            self.measurement_lease = Some(MeasurementLease::Acquired {
                holder: holder.into(),
                acquired_unix_ms: acquired as u64,
                expires_unix_ms: expires as u64,
                release: None,
            });
            Ok((
                exit.is_some(),
                Duration::from_millis((expires - acquired) as u64),
            ))
        })();
        match grant {
            Ok((lost, lifetime)) => {
                self.holder = Some(Holder {
                    process,
                    deadline: started + lifetime.min(Duration::from_secs(TTL_SECONDS)),
                    lost,
                });
                self.check_measurement_lease()
            }
            Err(error) => {
                let cleanup = process.terminate();
                self.retain_stderr(&mut process);
                if let Err(fault) = cleanup {
                    self.holder = Some(Holder {
                        process,
                        deadline: started,
                        lost: true,
                    });
                    return Err(fault);
                }
                Err(error)
            }
        }
    }

    pub(super) fn check_measurement_lease(&mut self) -> Result<(), Fault> {
        self.holder.as_mut().map_or(Ok(()), Holder::check)
    }

    pub(super) fn release_measurement_lease(&mut self) -> Result<(), Fault> {
        let Some(mut holder) = self.holder.take() else {
            return Ok(());
        };
        let live = holder.check();
        let result = holder.process.terminate();
        self.retain_stderr(&mut holder.process);
        if let Some(MeasurementLease::Acquired { release, .. }) = &mut self.measurement_lease {
            *release = Some(match (&result, &live) {
                (Err(_), _) => LeaseRelease::Unverified,
                (Ok(()), Err(_)) => LeaseRelease::LostAndReaped,
                (Ok(()), Ok(())) => LeaseRelease::TerminatedAndReaped,
            });
        }
        if result.is_err() {
            self.holder = Some(holder);
        }
        result.and(live)
    }
}
