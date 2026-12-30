use std::{
    io,
    mem::MaybeUninit,
    time::{Duration, Instant},
};

pub type Counter = Result<u64, String>;

#[derive(Debug)]
pub struct MemoryCounters {
    pub rss_bytes: Counter,
    pub footprint_bytes: Counter,
}

impl MemoryCounters {
    pub fn unavailable(reason: &str) -> Self {
        Self {
            rss_bytes: Err(reason.into()),
            footprint_bytes: Err(reason.into()),
        }
    }
}

#[derive(Debug)]
pub struct SampledMemory {
    pub peaks: MemoryCounters,
    pub sample_count: u64,
    pub interval: Duration,
}

#[derive(Debug)]
pub enum TrialMemory {
    HighWater(MemoryCounters),
    Sampled(SampledMemory),
}

#[derive(Debug)]
pub struct GenerationMeasurements {
    pub wall_time: Duration,
    pub other_cpu_percent: Result<f64, String>,
    pub memory: TrialMemory,
}

pub(crate) fn resource_usage(pid: libc::pid_t) -> io::Result<libc::rusage_info_v4> {
    let mut usage = MaybeUninit::<libc::rusage_info_v4>::uninit();
    // SAFETY: the query is read-only and the writable buffer is the size required by V4.
    let result =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    if result == 0 {
        // SAFETY: a successful call filled the requested structure.
        Ok(unsafe { usage.assume_init() })
    } else {
        Err(io::Error::last_os_error())
    }
}

pub(crate) fn nonzero_counter(value: u64, name: &str) -> Counter {
    if value == 0 {
        Err(format!(
            "macOS did not report a positive {name} for the owned process"
        ))
    } else {
        Ok(value)
    }
}

pub(crate) struct Sampler {
    interval: Duration,
    next: Instant,
    count: u64,
    rss: u64,
    footprint: u64,
    reason: Option<String>,
}

impl Sampler {
    pub(crate) fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: Instant::now(),
            count: 0,
            rss: 0,
            footprint: 0,
            reason: None,
        }
    }

    pub(crate) fn sample(&mut self, pid: libc::pid_t) {
        let now = Instant::now();
        if now < self.next {
            return;
        }
        self.next = now + self.interval;
        match resource_usage(pid) {
            Ok(usage) if usage.ri_proc_exit_abstime == 0 => {
                self.count += 1;
                self.rss = self.rss.max(usage.ri_resident_size);
                self.footprint = self.footprint.max(usage.ri_phys_footprint);
            }
            Ok(_) => self.reason = Some("provider exited before sampling".into()),
            Err(error) => self.reason = Some(error.to_string()),
        }
    }

    pub(crate) fn next(&self) -> Instant {
        self.next
    }

    pub(crate) fn finish(self) -> SampledMemory {
        let peaks = if self.count == 0 {
            MemoryCounters::unavailable(
                self.reason
                    .as_deref()
                    .unwrap_or("no live process sample obtained"),
            )
        } else {
            MemoryCounters {
                rss_bytes: nonzero_counter(self.rss, "sampled RSS"),
                footprint_bytes: nonzero_counter(self.footprint, "sampled footprint"),
            }
        };
        SampledMemory {
            peaks,
            sample_count: self.count,
            interval: self.interval,
        }
    }
}
