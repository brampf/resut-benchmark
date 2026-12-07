use crate::{Fault, PhaseContext, Status};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    mem::{MaybeUninit, size_of},
    os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const POLL: Duration = Duration::from_millis(5);
const TERM_GRACE: Duration = Duration::from_millis(120);
const KILL_GRACE: Duration = Duration::from_secs(1);
pub(crate) const DIAGNOSTIC_LIMIT: usize = 64 * 1024;
const STDOUT_LIMIT: usize = 16 * 1024;
// Selectors from the macOS SDK's sys/proc_info.h.
const PROC_PGRP_ONLY: u32 = 2;
const PROC_PPID_ONLY: u32 = 6;

pub(crate) struct Process {
    child: Child,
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
    pub(crate) fn spawn(command: &mut Command, resident: bool) -> Result<Self, Fault> {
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
            child,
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
        mut request: &[u8],
        exits: bool,
        context: PhaseContext<'_>,
    ) -> Result<Vec<u8>, Fault> {
        loop {
            context.check()?;
            self.tree.observe()?;
            self.drain_stderr();
            let status = self.child.try_wait()?;
            if let Some(status) = status {
                check_exit(status)?;
                if !exits {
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
            self.read_stdout()?;
            context.check()?;
            if exits && status.is_some() && self.stdout_eof {
                return Ok(std::mem::take(&mut self.pending));
            }
            if !exits && (self.pending.contains(&b'\n') || self.stdout_eof) {
                return Ok(std::mem::take(&mut self.pending));
            }
            pause_until(context.deadline);
        }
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
            let reaped = self.child.try_wait().map_err(compromised)?.is_some();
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
        }
    }

    fn observe(&mut self) -> io::Result<Snapshot> {
        let group = list_pids(PROC_PGRP_ONLY, self.root)?;
        let mut owned = Vec::new();
        for record in self.records.values().copied() {
            if identity(record.pid)?.is_some_and(|current| current.start == record.identity.start) {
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
