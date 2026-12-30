use crate::{
    Fault, PhaseContext, Status,
    measurement::{MemoryCounters, Sampler, nonzero_counter, resource_usage},
};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    mem::{MaybeUninit, size_of},
    os::{
        fd::AsFd,
        unix::{
            ffi::OsStrExt,
            process::{CommandExt, ExitStatusExt},
        },
    },
    path::Path,
    process::{ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(5);
const TERM_GRACE: Duration = Duration::from_millis(120);
const KILL_GRACE: Duration = Duration::from_secs(1);
pub(crate) const DIAGNOSTIC_LIMIT: usize = 64 * 1024;
const STDOUT_LIMIT: usize = 1024 * 1024;
// Selectors from the macOS SDK's sys/proc_info.h.
const PROC_ALL_PIDS: u32 = 1;

const PROC_PGRP_ONLY: u32 = 2;
const PROC_PPID_ONLY: u32 = 6;

pub(crate) struct Process {
    status: Option<ExitStatus>,
    collect_memory: bool,
    high_water: Option<MemoryCounters>,
    tree: Tree,
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    stderr: ChildStderr,
    stderr_nonblocking: bool,
    stdout_eof: bool,
    pending: Vec<u8>,
    diagnostic: Vec<u8>,
    teardown_attempted: bool,
}

impl Process {
    pub(crate) fn spawn(
        command: &mut Command,
        resident: bool,
        collect_memory: bool,
    ) -> Result<Self, Fault> {
        let mut child = command
            .process_group(0)
            .stdin(if resident {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pid = child.id() as libc::pid_t;
        let mut process = Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take().expect("piped stdout"),
            stderr: child.stderr.take().expect("piped stderr"),
            stderr_nonblocking: false,
            status: None,
            collect_memory,
            high_water: None,
            tree: Tree::new(pid),
            stdout_eof: false,
            pending: Vec::new(),
            diagnostic: Vec::new(),
            teardown_attempted: false,
        };
        // Set stderr first so every cleanup path can drain it without blocking.
        nonblocking(&process.stderr)?;
        process.stderr_nonblocking = true;
        nonblocking(&process.stdout)?;
        if let Some(stdin) = &process.stdin {
            nonblocking(stdin)?;
        }
        process.tree.observe()?;
        Ok(process)
    }

    pub(crate) fn exchange(
        &mut self,
        request: &[u8],
        exits: bool,
        context: PhaseContext<'_>,
        sampler: Option<&mut Sampler>,
    ) -> Result<Vec<u8>, Fault> {
        self.exchange_inner(request, exits, context, sampler, None, false)
    }

    pub(crate) fn command_output(
        &mut self,
        context: PhaseContext<'_>,
        daemon: Option<(OwnedProcess, &mut Sampler)>,
    ) -> Result<(ExitStatus, Vec<u8>), Fault> {
        let output = self.exchange_inner(&[], true, context, None, daemon, true)?;
        Ok((self.status.expect("waited for command exit"), output))
    }

    pub(crate) fn initial_output(
        &mut self,
        context: PhaseContext<'_>,
    ) -> Result<(Option<ExitStatus>, Vec<u8>), Fault> {
        let output = self.exchange_inner(&[], false, context, None, None, true)?;
        Ok((self.status, output))
    }

    pub(crate) fn is_running(&mut self) -> Result<bool, Fault> {
        self.drain_stderr();
        Ok(self.try_wait()?.is_none())
    }

    fn exchange_inner(
        &mut self,
        mut request: &[u8],
        exits: bool,
        context: PhaseContext<'_>,
        mut sampler: Option<&mut Sampler>,
        mut daemon: Option<(OwnedProcess, &mut Sampler)>,
        allow_nonzero: bool,
    ) -> Result<Vec<u8>, Fault> {
        loop {
            context.check()?;
            self.tree.observe()?;
            self.drain_stderr();
            let status = self.try_wait()?;
            if let Some(status) = status {
                if !allow_nonzero || status.signal().is_some() {
                    check_exit(status)?;
                }
                if !exits && !allow_nonzero {
                    return Err(Fault::new(
                        Status::MissingOutput,
                        "resident process exited before stop",
                    ));
                }
            }
            if !request.is_empty() && status.is_none() {
                let stdin = self
                    .stdin
                    .as_mut()
                    .expect("requests require resident stdin");
                match stdin.write(request) {
                    Ok(bytes) => request = &request[bytes..],
                    Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
                        // The next poll can report the actual process exit status.
                        self.stdin.take();
                        request = &[];
                    }
                    Err(error) if is_pending(&error) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            if request.is_empty()
                && status.is_none()
                && let Some(sampler) = &mut sampler
            {
                sampler.sample(self.tree.root);
            }
            if let Some((process, sampler)) = &mut daemon
                && process.is_live()?
            {
                sampler.sample(process.pid);
            }
            self.read_stdout()?;
            context.check()?;
            if exits && status.is_some() && self.stdout_eof {
                return Ok(std::mem::take(&mut self.pending));
            }
            if !exits && (self.pending.contains(&b'\n') || self.stdout_eof) {
                return Ok(std::mem::take(&mut self.pending));
            }
            let next = sampler
                .as_deref()
                .filter(|_| request.is_empty())
                .or_else(|| daemon.as_ref().map(|(_, sampler)| &*(*sampler)))
                .map_or(context.deadline, |sampler| {
                    context.deadline.min(sampler.next())
                });
            pause_until(next);
        }
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_some() {
            return Ok(self.status);
        }
        let pid = self.tree.root;
        let mut raw = 0;
        let mut usage = MaybeUninit::<libc::rusage>::uninit();
        let footprint = if self.collect_memory {
            // SAFETY: zero gives si_pid = 0 when there is no waitable child.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: WNOWAIT leaves this exact child unreaped for the resource query.
            let ready = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid as libc::id_t,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if ready != 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    return Ok(None);
                }
                // A failed observation must not prevent wait4 from reaping the child.
                Some(Err(format!("waitid before footprint collection: {error}")))
            } else {
                if info.si_pid == 0 {
                    return Ok(None);
                }
                Some(
                    resource_usage(pid)
                        .map_err(|error| error.to_string())
                        .and_then(|usage| {
                            nonzero_counter(
                                usage.ri_lifetime_max_phys_footprint,
                                "lifetime footprint",
                            )
                        }),
                )
            }
        } else {
            None
        };
        // SAFETY: this is the only waiter for this owned child. Both outputs are writable.
        match unsafe { libc::wait4(pid, &mut raw, libc::WNOHANG, usage.as_mut_ptr()) } {
            0 => return Ok(None),
            -1 => {
                let error = io::Error::last_os_error();
                return if error.kind() == io::ErrorKind::Interrupted {
                    Ok(None)
                } else {
                    Err(error)
                };
            }
            _ => {}
        }
        if let Some(footprint_bytes) = footprint {
            // SAFETY: wait4 returned the child's PID and filled usage.
            let usage = unsafe { usage.assume_init() };
            self.high_water = Some(MemoryCounters {
                rss_bytes: nonzero_counter(
                    u64::try_from(usage.ru_maxrss).unwrap_or(0),
                    "ru_maxrss",
                ),
                footprint_bytes,
            });
        }
        self.status = Some(ExitStatus::from_raw(raw));
        Ok(self.status)
    }

    pub(crate) fn take_high_water(&mut self) -> Option<MemoryCounters> {
        self.high_water.take()
    }

    pub(crate) fn owned_processes(&self) -> impl Iterator<Item = OwnedProcess> + '_ {
        self.tree.records.values().map(|record| OwnedProcess {
            pid: record.pid,
            start: record.identity.start,
        })
    }

    // Use identities already found by lifecycle tracking. Reaped direct
    // children contribute through the runner's cumulative child counter.
    pub(crate) fn cpu_processes(&self) -> crate::cpu::Processes {
        let mut live = Vec::new();
        for process in self.owned_processes() {
            if process
                .is_live()
                .map_err(|_| "owned process identity unavailable")?
            {
                live.push(process);
            }
        }
        if self
            .tree
            .reparented
            .iter()
            .any(|process| !live.contains(process))
        {
            return Err("a reparented provider process disappeared before CPU accounting".into());
        }
        if self.status.is_none() && !live.iter().any(|process| process.pid == self.tree.root) {
            return Err("CPU accounting could not identify the provider child".into());
        }
        Ok(live)
    }

    pub(crate) fn reaped_cpu_complete(&self) -> Result<(), String> {
        if self.status.is_some() && self.tree.reparented.is_empty() {
            Ok(())
        } else {
            Err("provider CPU time could not be accounted for through reaping".into())
        }
    }

    pub(crate) fn observe_owned(&mut self) -> Result<Vec<OwnedProcess>, Fault> {
        self.tree.observe()?;
        Ok(self.owned_processes().collect())
    }

    fn read_stdout(&mut self) -> Result<(), Fault> {
        let mut buffer = [0; 4096];
        loop {
            match self.stdout.read(&mut buffer) {
                Ok(0) => {
                    self.stdout_eof = true;
                    break;
                }
                Ok(bytes) => {
                    self.pending.extend_from_slice(&buffer[..bytes]);
                    if self.pending.len() > STDOUT_LIMIT {
                        return Err(Fault::new(
                            Status::ExtraOutput,
                            "stdout exceeds the protocol limit",
                        ));
                    }
                }
                Err(error) if is_pending(&error) => break,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    fn drain_stderr(&mut self) {
        if !self.stderr_nonblocking {
            return;
        }
        let mut buffer = [0; 4096];
        // Bound each poll independently of how much diagnostic output the provider emits.
        for _ in 0..16 {
            let Ok(bytes) = self.stderr.read(&mut buffer) else {
                break;
            };
            if bytes == 0 {
                break;
            }
            let kept = bytes.min(DIAGNOSTIC_LIMIT - self.diagnostic.len());
            self.diagnostic.extend_from_slice(&buffer[..kept]);
        }
    }

    pub(crate) fn take_stderr(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.diagnostic)
    }

    pub(crate) fn terminate(&mut self) -> Result<(), Fault> {
        self.teardown_attempted = true;
        self.stdin.take();
        let mut deadline = Instant::now() + TERM_GRACE;
        let mut signal = libc::SIGTERM;
        let mut signalled = BTreeMap::new();
        loop {
            let snapshot = self.tree.observe().map_err(compromised)?;
            self.drain_stderr();
            let reaped = self.try_wait().map_err(compromised)?.is_some();
            if reaped && snapshot.owned.is_empty() && snapshot.unknown.is_empty() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                if signal == libc::SIGKILL {
                    return Err(Fault::new(
                        Status::Compromised,
                        format!(
                            "termination unverified; live owned PIDs {:?}, unverified group PIDs {:?}",
                            snapshot
                                .owned
                                .iter()
                                .map(|process| process.pid)
                                .collect::<Vec<_>>(),
                            snapshot.unknown,
                        ),
                    ));
                }
                signal = libc::SIGKILL;
                signalled.clear();
                deadline = Instant::now() + KILL_GRACE;
            }
            // Revalidate and signal each member of the group individually. An
            // unverified group member must never be reached by a broadcast.
            for record in snapshot.owned.iter().rev() {
                if signalled.get(&record.pid) != Some(&record.identity.start)
                    && self.tree.signal(*record, signal).map_err(compromised)?
                {
                    signalled.insert(record.pid, record.identity.start);
                }
            }
            pause_until(deadline);
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if !self.teardown_attempted {
            let _ = self.terminate();
        }
    }
}

fn compromised(error: impl std::fmt::Display) -> Fault {
    Fault::new(Status::Compromised, error.to_string())
}

fn nonblocking(pipe: &impl AsFd) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = pipe.as_fd().as_raw_fd();
    // SAFETY: fd is borrowed from a live pipe; fcntl sets its file status flags.
    let result = unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) };
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn is_pending(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn pause_until(deadline: Instant) {
    thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
}

fn check_exit(status: ExitStatus) -> Result<(), Fault> {
    if status.success() {
        return Ok(());
    }
    let kind = if status.signal().is_some() {
        Status::Crashed
    } else {
        Status::ExitFailure
    };
    Err(Fault::new(kind, status.to_string()))
}

type Pid = libc::pid_t;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    start: (u64, u64),
    parent: Pid,
    group: Pid,
}

#[derive(Clone, Copy)]
struct Record {
    pid: Pid,
    identity: Identity,
    depth: usize,
}

struct Tree {
    root: Pid,
    records: BTreeMap<Pid, Record>,
    reparented: std::collections::BTreeSet<OwnedProcess>,
}

struct Snapshot {
    // Parent records precede their descendants.
    owned: Vec<Record>,
    unknown: Vec<Pid>,
}

impl Tree {
    fn new(root: Pid) -> Self {
        Self {
            root,
            records: BTreeMap::new(),
            reparented: std::collections::BTreeSet::new(),
        }
    }

    fn observe(&mut self) -> io::Result<Snapshot> {
        let group = list_pids(PROC_PGRP_ONLY, self.root)?;
        let mut owned = Vec::new();
        for record in self.records.values().copied() {
            if let Some(current) = identity(record.pid)?
                && current.start == record.identity.start
            {
                if current.parent != record.identity.parent {
                    self.reparented.insert(OwnedProcess {
                        pid: record.pid,
                        start: record.identity.start,
                    });
                }
                owned.push(record);
            }
        }
        if !self.records.contains_key(&self.root)
            && let Some(root) = identity(self.root)?
            && root.parent == std::process::id() as Pid
            && root.group == self.root
        {
            let record = Record {
                pid: self.root,
                identity: root,
                depth: 0,
            };
            self.records.insert(self.root, record);
            owned.push(record);
        }
        let mut index = 0;
        while let Some(parent) = owned.get(index).copied() {
            index += 1;
            for pid in list_pids(PROC_PPID_ONLY, parent.pid)? {
                if owned.iter().any(|record| record.pid == pid) {
                    continue;
                }
                if let Some(child) = identity(pid)?
                    && child.parent == parent.pid
                    && identity(parent.pid)?
                        .is_some_and(|current| current.start == parent.identity.start)
                {
                    let record = Record {
                        pid,
                        identity: child,
                        depth: parent.depth + 1,
                    };
                    self.records.insert(pid, record);
                    owned.push(record);
                }
            }
        }
        owned.sort_by_key(|record| record.depth);
        let unknown = group
            .into_iter()
            .filter(|pid| !owned.iter().any(|record| record.pid == *pid))
            .collect();
        Ok(Snapshot { owned, unknown })
    }

    fn signal(&self, record: Record, signal: libc::c_int) -> io::Result<bool> {
        let Some(current) = identity(record.pid)? else {
            return Ok(false);
        };
        if current.start != record.identity.start || current.group != self.root {
            // Escaped processes can only exit through the adapter's documented stop.
            return Ok(false);
        }
        if current.parent != record.identity.parent && current.parent != 1 {
            return Ok(false);
        }
        if current.parent == record.identity.parent && record.pid != self.root {
            let expected = self.records.get(&current.parent).expect("recorded parent");
            if !identity(current.parent)?
                .is_some_and(|parent| parent.start == expected.identity.start)
            {
                return Ok(false);
            }
        }
        if identity(record.pid)? != Some(current) {
            return Ok(false);
        }
        // SAFETY: a positive PID targets one process, following the ownership checks above.
        if unsafe { libc::kill(record.pid, signal) } == 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            Ok(false)
        } else {
            Err(error)
        }
    }
}

fn identity(pid: Pid) -> io::Result<Option<Identity>> {
    let mut buffer = MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: a writable buffer of exactly the SDK-defined size is supplied.
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            buffer.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes == size {
        // SAFETY: proc_pidinfo wrote the full structure.
        let info = unsafe { buffer.assume_init() };
        return Ok(Some(Identity {
            start: (info.pbi_start_tvsec, info.pbi_start_tvusec),
            parent: info.pbi_ppid as Pid,
            group: info.pbi_pgid as Pid,
        }));
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(None)
    } else {
        Err(io::Error::other(format!(
            "proc_pidinfo({pid}) returned {bytes}: {error}"
        )))
    }
}

fn list_pids(kind: u32, id: Pid) -> io::Result<Vec<Pid>> {
    let mut pids = vec![0; 32];
    loop {
        let capacity = std::mem::size_of_val(pids.as_slice()) as libc::c_int;
        // SAFETY: proc_listpids receives an initialized, writable PID array and its byte size.
        let bytes =
            unsafe { libc::proc_listpids(kind, id as u32, pids.as_mut_ptr().cast(), capacity) };
        if bytes < 0 {
            return Err(io::Error::last_os_error());
        }
        if bytes < capacity {
            pids.truncate(bytes as usize / size_of::<Pid>());
            pids.retain(|pid| *pid > 0);
            return Ok(pids);
        }
        if pids.len() >= 32768 {
            return Err(io::Error::other("process listing exceeded its limit"));
        }
        pids.resize(pids.len() * 2, 0);
    }
}

/// A provider process observed by the owned-tree tracker, bound to its start time.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct OwnedProcess {
    pid: Pid,
    start: (u64, u64),
}

impl OwnedProcess {
    pub(crate) fn is_live(self) -> io::Result<bool> {
        Ok(identity(self.pid)?.is_some_and(|current| current.start == self.start))
    }

    pub(crate) fn executable_is(self, path: &Path) -> bool {
        executable_is(self.pid, path) && self.is_live().unwrap_or(false)
    }

    pub(crate) fn cpu_children(self) -> crate::cpu::Processes {
        let read = || -> io::Result<Vec<Self>> {
            let mut children = Vec::new();
            for pid in list_pids(PROC_PPID_ONLY, self.pid)? {
                if let Some(child) = identity(pid)?
                    && child.parent == self.pid
                {
                    children.push(Self {
                        pid,
                        start: child.start,
                    });
                }
            }
            if !self.is_live()? {
                return Err(io::Error::other("owned parent identity changed"));
            }
            Ok(children)
        };
        read().map_err(|_| "CPU accounting could not verify an owned process's children".into())
    }

    pub(crate) fn cpu_sample(self) -> Result<CpuSample, String> {
        let live = || self.is_live().unwrap_or(false);
        if live()
            && let Ok(sample) = sample_cpu(self.pid as u32)
            && live()
        {
            return Ok(sample);
        }
        Err("CPU time unavailable for an owned provider process".into())
    }

    pub(crate) fn lifetime_memory(self) -> io::Result<MemoryCounters> {
        if !self.is_live()? {
            return Err(io::Error::other(
                "daemon no longer has the observed identity",
            ));
        }
        let usage = resource_usage(self.pid)?;
        Ok(MemoryCounters {
            rss_bytes: Err("macOS wait4 lifetime RSS is unavailable for the daemon".into()),
            footprint_bytes: nonzero_counter(
                usage.ri_lifetime_max_phys_footprint,
                "daemon lifetime footprint",
            ),
        })
    }
}

fn executable_is(pid: Pid, path: &Path) -> bool {
    let mut buffer = [0_u8; 4096];
    // SAFETY: libproc receives a writable buffer and its exact capacity.
    let count = unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    count > 0
        && buffer[..count as usize]
            .strip_suffix(&[0])
            .unwrap_or(&buffer[..count as usize])
            == path.as_os_str().as_bytes()
}

/// Census for read-only observation and termination verification. Its entries
/// are never used as signal targets.
pub(crate) fn executable_processes(path: &Path) -> io::Result<Vec<OwnedProcess>> {
    let mut processes = Vec::new();
    for pid in list_pids(PROC_ALL_PIDS, 0)? {
        if executable_is(pid, path)
            && let Some(record) = identity(pid)?
        {
            processes.push(OwnedProcess {
                pid,
                start: record.start,
            });
        }
    }
    Ok(processes)
}

pub struct ProcessScreen<T = (u32, String)> {
    pub matches: Vec<T>,
    pub incomplete_reason: Option<String>,
}

pub fn competing_processes(names: &[String], owned: &[OwnedProcess]) -> io::Result<ProcessScreen> {
    let mut screen = ProcessScreen {
        matches: Vec::new(),
        incomplete_reason: None,
    };
    if names.is_empty() {
        return Ok(screen);
    }
    let pids = list_pids(PROC_ALL_PIDS, 0)?;
    if pids.is_empty() {
        return Err(io::Error::other("macOS did not return a process list"));
    }
    for pid in pids {
        if pid == std::process::id() as Pid {
            continue;
        }
        let mut name = [0_u8; 2 * libc::MAXCOMLEN + 1];
        // SAFETY: proc_name receives a writable buffer and its size.
        let bytes = unsafe { libc::proc_name(pid, name.as_mut_ptr().cast(), name.len() as u32) };
        if bytes <= 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ESRCH) && screen.incomplete_reason.is_none() {
                screen.incomplete_reason = Some(format!(
                    "some process names were unavailable: proc_name({pid}): {error}"
                ));
            }
            continue;
        }
        let name = String::from_utf8_lossy(&name[..bytes as usize]);
        if names.iter().any(|configured| configured == &name) {
            if owned.iter().any(|process| process.pid == pid) {
                match identity(pid) {
                    Ok(Some(current))
                        if owned.contains(&OwnedProcess {
                            pid,
                            start: current.start,
                        }) =>
                    {
                        continue;
                    }
                    Ok(None) => continue,
                    Err(error) if screen.incomplete_reason.is_none() => {
                        screen.incomplete_reason = Some(error.to_string());
                    }
                    _ => {}
                }
            }
            screen.matches.push((pid as u32, name.into_owned()));
        }
    }
    screen.matches.sort_unstable();
    Ok(screen)
}

pub struct ProcessActivity {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: Result<f64, String>,
}

pub(crate) struct CpuSample {
    sampled_at: u64,
    pub(crate) started_at: u64,
    pub(crate) cpu_ticks: u64,
    pub(crate) child_ticks: u64,
}

unsafe extern "C" {
    pub(crate) fn mach_absolute_time() -> u64;
}

pub(crate) fn sample_cpu(pid: u32) -> Result<CpuSample, String> {
    let usage =
        resource_usage(pid as Pid).map_err(|error| format!("proc_pid_rusage({pid}): {error}"))?;
    Ok(CpuSample {
        // SAFETY: this read-only clock takes no arguments. The rusage CPU
        // counters and the elapsed clock use the same Mach timebase.
        sampled_at: unsafe { mach_absolute_time() },
        started_at: usage.ri_proc_start_abstime,
        cpu_ticks: usage.ri_user_time.saturating_add(usage.ri_system_time),
        child_ticks: usage
            .ri_child_user_time
            .saturating_add(usage.ri_child_system_time),
    })
}

impl CpuSample {
    pub(crate) fn including_children(&self) -> Result<u64, String> {
        self.cpu_ticks
            .checked_add(self.child_ticks)
            .ok_or("owned CPU time overflowed".into())
    }
}

fn cpu_percent(first: CpuSample, last: CpuSample) -> Result<f64, String> {
    if first.started_at != last.started_at {
        return Err("PID was reused during CPU sampling".into());
    }
    let elapsed = last.sampled_at.checked_sub(first.sampled_at);
    let used = last.cpu_ticks.checked_sub(first.cpu_ticks);
    match (used, elapsed) {
        (Some(used), Some(elapsed)) if elapsed > 0 => Ok(100.0 * used as f64 / elapsed as f64),
        _ => Err("CPU time delta was unavailable".into()),
    }
}

/// Samples cumulative user and system CPU time for the matching processes
/// observed at the start and end of the window. A process visible at only one
/// boundary stays in the record with an unavailable observation.
pub fn competing_process_activity(
    names: &[String],
    owned: &[OwnedProcess],
    window: Duration,
) -> io::Result<ProcessScreen<ProcessActivity>> {
    let first = competing_processes(names, owned)?;
    let mut samples: BTreeMap<_, _> = first
        .matches
        .into_iter()
        .map(|key| {
            let cpu = sample_cpu(key.0);
            (key, cpu)
        })
        .collect();
    thread::sleep(window);
    let last = competing_processes(names, owned);
    let (last, incomplete_reason) = match last {
        Ok(last) => (
            last.matches,
            first.incomplete_reason.or(last.incomplete_reason),
        ),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };
    let mut matches: Vec<_> = last
        .into_iter()
        .map(|(pid, name)| {
            let start = samples.remove(&(pid, name.clone()));
            let cpu_percent = match start {
                Some(start) => start.and_then(|start| cpu_percent(start, sample_cpu(pid)?)),
                None => Err("process was not visible at the start of CPU sampling".into()),
            };
            ProcessActivity {
                pid,
                name,
                cpu_percent,
            }
        })
        .collect();
    matches.extend(
        samples
            .into_iter()
            .map(|((pid, name), start)| ProcessActivity {
                pid,
                name,
                cpu_percent: start.and(Err(
                    "process was not visible at the end of CPU sampling".into()
                )),
            }),
    );
    matches.sort_unstable_by(|a, b| (&a.pid, &a.name).cmp(&(&b.pid, &b.name)));
    Ok(ProcessScreen {
        matches,
        incomplete_reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_excludes_owned_pid_only_at_its_recorded_start_time() {
        let mut process =
            Process::spawn(Command::new("/bin/sleep").arg("3"), false, false).unwrap();
        let root = process.tree.root as u32;
        let names = ["sleep".into()];
        let detects_child = |owned: &[OwnedProcess]| {
            competing_processes(&names, owned)
                .unwrap()
                .matches
                .iter()
                .any(|(pid, _)| *pid == root)
        };
        assert!(detects_child(&[]));
        let mut owned: Vec<_> = process.owned_processes().collect();
        assert_eq!(owned.len(), 1);
        assert!(!detects_child(&owned));
        let activity =
            competing_process_activity(&names, &owned, Duration::from_millis(10)).unwrap();
        assert!(activity.matches.iter().all(|process| process.pid != root));
        owned[0].start = (0, 0);
        assert!(detects_child(&owned), "stale PID must not suppress a match");
        process.terminate().unwrap();
    }
}
