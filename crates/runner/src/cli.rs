use crate::{Deadlines, probe, run};
use resut_bench_adapters::{MockProvider, Mode, Phase, Provider, Status};
use serde_json::json;
use std::{
    ffi::OsString,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicI32, Ordering},
};

const USAGE: &str = "Usage:
  resut-bench engines discover --json
  resut-bench probe --provider mock [--mode per-invocation|resident] [--scenario FILE]";

static SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn cancel(signal: libc::c_int) {
    let _ = SIGNAL.compare_exchange(0, signal, Ordering::Relaxed, Ordering::Relaxed);
}

fn install_handlers() -> io::Result<()> {
    // SAFETY: zero is a valid starting state for sigaction; the handler only
    // performs a lock-free atomic operation on this target.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = cancel as *const () as libc::sighandler_t;
    // SAFETY: both calls take pointers to live, initialized sigaction storage.
    unsafe {
        libc::sigemptyset(&mut action.sa_mask);
        for signal in [libc::SIGINT, libc::SIGTERM] {
            if libc::sigaction(signal, &action, std::ptr::null_mut()) == -1 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(())
}

enum Request {
    Help,
    Discover,
    Probe {
        mode: Mode,
        scenario: Option<PathBuf>,
    },
}

fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Request> {
    let first = args.next()?;
    if first == "--help" && args.next().is_none() {
        return Some(Request::Help);
    }
    if first == "engines"
        && args.next()? == "discover"
        && args.next()? == "--json"
        && args.next().is_none()
    {
        return Some(Request::Discover);
    }
    if first != "probe" || args.next()? != "--provider" || args.next()? != "mock" {
        return None;
    }
    let mut mode = None;
    let mut scenario = None;
    while let Some(flag) = args.next() {
        if flag == "--mode" && mode.is_none() {
            mode = Some(match args.next()?.to_str()? {
                "per-invocation" => Mode::PerInvocation,
                "resident" => Mode::Resident,
                _ => return None,
            });
        } else if flag == "--scenario" && scenario.is_none() {
            scenario = Some(PathBuf::from(args.next()?));
        } else {
            return None;
        }
    }
    Some(Request::Probe {
        mode: mode.unwrap_or(Mode::PerInvocation),
        scenario,
    })
}

/// CLI entry point. The executable directory contains the development mock.
pub fn main_entry(args: impl Iterator<Item = OsString>, executable_dir: &Path) -> u8 {
    let Some(request) = parse(args) else {
        eprintln!("{USAGE}");
        return 2;
    };
    if matches!(request, Request::Help) {
        println!("{USAGE}");
        return 0;
    }
    match install_handlers().and_then(|()| execute(request, executable_dir)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("resut-bench: {error}");
            1
        }
    }
}

fn execute(request: Request, executable_dir: &Path) -> io::Result<u8> {
    let mock = executable_dir.join("mock-provider");
    let (mode, scenario) = match &request {
        Request::Discover => match mock.try_exists()? {
            true => (Mode::PerInvocation, None),
            false => {
                write_json(json!({"providers": [{"id": "mock", "available": false}]}))?;
                return Ok(0);
            }
        },
        Request::Probe { mode, scenario } => (*mode, scenario.clone()),
        Request::Help => unreachable!("help is handled before executing"),
    };
    let scratch = tempfile::Builder::new()
        .prefix("resut-bench-")
        .tempdir_in(executable_dir)?;
    let mut provider = MockProvider::new(mock, scratch.path().to_owned(), scenario, mode);
    let cancelled = || SIGNAL.load(Ordering::Relaxed) != 0;
    let deadlines = Deadlines::default();
    let report = if matches!(request, Request::Discover) {
        run(&mut provider, &[Phase::Discover], &deadlines, &cancelled)
    } else {
        probe(&mut provider, &deadlines, &cancelled)
    };
    // Deliver the result even if the caller has closed the diagnostic stream.
    let _ = io::stderr().lock().write_all(&provider.take_stderr());
    let status = report.status;
    if matches!(request, Request::Discover) {
        write_json(
            json!({"providers": [{"id": "mock", "available": status == Status::Ok, "discovery": report}]}),
        )?;
    } else {
        write_json(serde_json::to_value(report)?)?;
    }
    Ok(match status {
        Status::Ok => 0,
        Status::MissingCapability => 3,
        Status::Compromised => 4,
        Status::DeadlineExceeded => 124,
        Status::Cancelled => 128 + SIGNAL.load(Ordering::Relaxed) as u8,
        _ => 1,
    })
}

fn write_json(document: serde_json::Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &document)?;
    writeln!(out)
}
