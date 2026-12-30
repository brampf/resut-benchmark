use crate::process::{OwnedProcess, mach_absolute_time, sample_cpu};
use std::{
    collections::BTreeMap,
    mem::MaybeUninit,
    sync::OnceLock,
    time::{Duration, Instant},
};

pub(crate) type Processes = Result<Vec<OwnedProcess>, String>;
pub(crate) type Load = Result<f64, String>;

type HostTicks = [u32; libc::HOST_CPU_LOAD_INFO_COUNT as usize];

static RUN_SUPERVISOR: OnceLock<libc::pid_t> = OnceLock::new();

/// Register the parent of the supervised run worker for CPU attribution.
pub fn track_runner_supervisor(pid: libc::pid_t) {
    let _ = RUN_SUPERVISOR.set(pid);
}

struct RunnerCpu {
    ticks: u64,
    supervisor_started_at: Option<u64>,
}

pub(crate) struct TrialTimer {
    start: Instant,
    before: Result<Boundary, String>,
}

struct Boundary {
    at: u64,
    ticks: HostTicks,
    runner: RunnerCpu,
    processes: BTreeMap<OwnedProcess, (u64, u64)>,
}

impl TrialTimer {
    pub(crate) fn start(processes: Processes) -> Self {
        let before = (|| {
            let processes = owned_cpu(processes?)?;
            let runner = runner_cpu()?;
            let ticks = host_ticks()?;
            Ok(Boundary {
                // SAFETY: this is a read-only monotonic clock.
                at: unsafe { mach_absolute_time() },
                ticks,
                runner,
                processes,
            })
        })();
        Self {
            start: Instant::now(),
            before,
        }
    }

    pub(crate) fn finish(self, processes: impl FnOnce() -> Processes) -> (Duration, Load) {
        let elapsed = self.start.elapsed();
        // SAFETY: this is a read-only monotonic clock.
        let at = unsafe { mach_absolute_time() };
        let ticks = host_ticks();
        let runner = runner_cpu();
        let processes = processes().and_then(owned_cpu);
        let load = self.before.and_then(|before| {
            let after = Boundary {
                at,
                ticks: ticks?,
                runner: runner?,
                processes: processes?,
            };
            let own_ticks = before.own_delta(&after)?;
            let seconds_per_mach_tick = seconds_per_mach_tick()?;
            percent(
                before.ticks,
                after.ticks,
                elapsed,
                own_ticks as f64 * seconds_per_mach_tick,
                clock_ticks_per_second()?,
                logical_cpus()?,
            )
        });
        (elapsed, load)
    }
}

impl Boundary {
    fn own_delta(&self, after: &Boundary) -> Result<u64, String> {
        if self.runner.supervisor_started_at != after.runner.supervisor_started_at {
            return Err("runner supervisor identity changed during the CPU window".into());
        }
        let mut own = delta(self.runner.ticks, after.runner.ticks)?;
        for process in self.processes.keys() {
            if !after.processes.contains_key(process) {
                return Err("an owned process disappeared during the CPU window".into());
            }
        }
        for (process, &(started_at, cpu)) in &after.processes {
            let used = match self.processes.get(process) {
                Some(&(start, before)) if start == started_at => delta(before, cpu)?,
                None if started_at >= self.at && started_at <= after.at && started_at > 0 => cpu,
                _ => return Err("an owned process has no matching initial CPU reading".into()),
            };
            own = own.checked_add(used).ok_or("owned CPU time overflowed")?;
        }
        Ok(own)
    }
}

fn delta(before: u64, after: u64) -> Result<u64, String> {
    after
        .checked_sub(before)
        .ok_or("owned CPU time went backwards".into())
}

fn runner_cpu() -> Result<RunnerCpu, String> {
    let mut ticks = sample_cpu(std::process::id())
        .and_then(|sample| sample.including_children())
        .map_err(|_| "runner and reaped child CPU time was unavailable")?;
    let mut supervisor_started_at = None;
    if let Some(&pid) = RUN_SUPERVISOR.get() {
        // SAFETY: this read-only query takes no arguments.
        let is_parent = || unsafe { libc::getppid() } == pid;
        if !is_parent() {
            return Err("runner supervisor no longer owns the worker".into());
        }
        let supervisor =
            sample_cpu(pid as u32).map_err(|_| "runner supervisor CPU time unavailable")?;
        if !is_parent() {
            return Err("runner supervisor changed during CPU sampling".into());
        }
        ticks = ticks
            .checked_add(supervisor.cpu_ticks)
            .ok_or("runner CPU time overflowed")?;
        supervisor_started_at = Some(supervisor.started_at);
    }
    Ok(RunnerCpu {
        ticks,
        supervisor_started_at,
    })
}

fn owned_cpu(
    mut processes: Vec<OwnedProcess>,
) -> Result<BTreeMap<OwnedProcess, (u64, u64)>, String> {
    let mut readings = BTreeMap::new();
    while let Some(process) = processes.pop() {
        if let std::collections::btree_map::Entry::Vacant(entry) = readings.entry(process) {
            let sample = process.cpu_sample()?;
            entry.insert((sample.started_at, sample.including_children()?));
            // Follow only known owned parents, including a detached daemon.
            processes.extend(process.cpu_children()?);
        }
    }
    Ok(readings)
}

unsafe extern "C" {
    fn mach_port_deallocate(
        task: libc::mach_port_t,
        name: libc::mach_port_t,
    ) -> libc::kern_return_t;
}

// Use the existing libc dependency for the macOS ABI.
#[allow(deprecated)]
fn host_ticks() -> Result<HostTicks, String> {
    let mut ticks = HostTicks::default();
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    // SAFETY: the receive buffer has HOST_CPU_LOAD_INFO_COUNT natural_t
    // entries. Release the send right returned by mach_host_self.
    let result = unsafe {
        let host = libc::mach_host_self();
        let result = libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            ticks.as_mut_ptr().cast(),
            &mut count,
        );
        mach_port_deallocate(libc::mach_task_self(), host);
        result
    };
    if result != 0 || count != libc::HOST_CPU_LOAD_INFO_COUNT {
        return Err(format!(
            "host CPU ticks unavailable (Mach status {result}, count {count})"
        ));
    }
    Ok(ticks)
}

#[allow(deprecated)]
fn seconds_per_mach_tick() -> Result<f64, String> {
    let mut timebase = MaybeUninit::<libc::mach_timebase_info>::uninit();
    // SAFETY: a writable structure of the SDK-defined size is supplied.
    if unsafe { libc::mach_timebase_info(timebase.as_mut_ptr()) } != 0 {
        return Err("Mach timebase unavailable".into());
    }
    // SAFETY: the successful call initialized both fields.
    let timebase = unsafe { timebase.assume_init() };
    if timebase.numer == 0 || timebase.denom == 0 {
        return Err("invalid Mach timebase".into());
    }
    Ok(f64::from(timebase.numer) / f64::from(timebase.denom) / 1e9)
}

fn clock_ticks_per_second() -> Result<f64, String> {
    positive_sysconf(libc::_SC_CLK_TCK, "host CPU tick rate")
}

fn logical_cpus() -> Result<f64, String> {
    positive_sysconf(libc::_SC_NPROCESSORS_CONF, "logical CPU count")
}

fn positive_sysconf(key: libc::c_int, name: &str) -> Result<f64, String> {
    // SAFETY: key selects a read-only system parameter without output pointers.
    let value = unsafe { libc::sysconf(key) };
    if value <= 0 {
        return Err(format!("{name} unavailable"));
    }
    Ok(value as f64)
}

fn percent(
    before: HostTicks,
    after: HostTicks,
    elapsed: Duration,
    own_seconds: f64,
    ticks_per_second: f64,
    logical_cpus: f64,
) -> Load {
    let elapsed = elapsed.as_secs_f64();
    if elapsed == 0.0 {
        return Err("CPU window has zero elapsed time".into());
    }
    if before == after {
        return Err("host CPU counters did not advance during the trial".into());
    }
    let used = std::array::from_fn::<_, { libc::HOST_CPU_LOAD_INFO_COUNT as usize }, _>(|index| {
        u64::from(after[index].wrapping_sub(before[index]))
    });
    let total: u64 = used.iter().sum();
    let total_seconds = total as f64 / ticks_per_second;
    // macOS may return a cached snapshot without a timestamp. Idle ticks
    // help detect inconsistent windows and are never included in busy time.
    let tick_resolution = logical_cpus / ticks_per_second;
    if (total_seconds - elapsed * logical_cpus).abs() > 4.0 * tick_resolution {
        return Err("host CPU ticks did not cover the trial duration".into());
    }
    let idle = used[libc::CPU_STATE_IDLE as usize];
    let busy_seconds = (total - idle) as f64 / ticks_per_second;
    let resolution = 3.0 * tick_resolution;
    let other = busy_seconds - own_seconds;
    if other < -resolution {
        return Err("owned CPU time exceeded host busy time beyond tick resolution".into());
    }
    Ok(100.0 * other.max(0.0) / elapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_tick_wrap_and_rounding_use_the_timed_duration() {
        let duration = Duration::from_secs(2);
        let load = |before, after, own| percent(before, after, duration, own, 100.0, 4.0);
        // 300 busy ticks = three CPU-seconds, half of which are owned.
        assert_eq!(
            load(
                [u32::MAX - 4, u32::MAX, u32::MAX, 0],
                [195, 79, 499, 20],
                1.5
            ),
            Ok(75.0)
        );
        assert_eq!(load([0; 4], [150, 0, 650, 0], 1.51), Ok(0.0));
        assert_eq!(load([0; 4], [0, 0, 800, 0], 0.0), Ok(0.0));
        assert!(load([0; 4], [150, 0, 650, 0], 2.0).is_err());
        assert_eq!(
            load([0; 4], [0; 4], 0.0),
            Err("host CPU counters did not advance during the trial".into())
        );
        assert_eq!(
            load([0; 4], [150, 0, 250, 0], 0.0),
            Err("host CPU ticks did not cover the trial duration".into())
        );
    }

    #[test]
    fn mac_cpu_counters_advance_and_attribute_a_reaped_child() {
        let ticks = host_ticks().unwrap();
        let runner = runner_cpu().unwrap().ticks;
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(250) {
            std::hint::spin_loop();
        }
        let seconds_per_tick = seconds_per_mach_tick().unwrap();
        let own = (runner_cpu().unwrap().ticks - runner) as f64 * seconds_per_tick;
        assert!((0.02..0.8).contains(&own), "own CPU seconds: {own}");
        // The global host-statistics cache may serve identical samples within
        // one second, especially when other processes also query the counters.
        std::thread::sleep(Duration::from_millis(1100));
        assert_ne!(host_ticks().unwrap(), ticks);

        // A shell builtin loop runs in one direct child, with no external commands.
        let before = sample_cpu(std::process::id()).unwrap();
        let started = Instant::now();
        assert!(
            std::process::Command::new("/bin/sh")
                .args([
                    "-c",
                    "i=0; while [ \"$i\" -lt 100000 ]; do i=$((i + 1)); done"
                ])
                .status()
                .unwrap()
                .success()
        );
        let after = sample_cpu(std::process::id()).unwrap();
        let child = (after.child_ticks - before.child_ticks) as f64 * seconds_per_tick;
        assert!(
            child > 0.005 && child < 2.0 * started.elapsed().as_secs_f64(),
            "reaped child CPU seconds: {child}"
        );
    }
}
