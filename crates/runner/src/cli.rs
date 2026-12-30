use crate::{
    Deadlines,
    bench_error::{Error, Result},
    evidence::{self, Selection as ExportSelection},
    execute::{self, RunSummary},
    probe,
    record::RunStatus,
    reporting::{self, Selection},
    run,
    store::{Store, data_override, data_root},
    study::{self, RecoveryPolicy},
    suite::LoadedSuite,
};
use resut_bench_adapters::{MockProvider, Mode, Phase, Provider, Status};
use serde::Serialize;
use serde_json::json;
use std::{
    ffi::OsString,
    io::{self, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicI32, Ordering},
    thread,
    time::Duration,
};

const USAGE: &str = "Usage:
  resut-bench engines discover --json
  resut-bench probe --provider mock [--mode per-invocation|resident] [--scenario FILE]
  resut-bench validate --suite FILE [--sha256 DIGEST]
  resut-bench run --suite FILE [--sha256 DIGEST] [--thresholds FILE]
  resut-bench resume RUN_ID [--suite FILE]
  resut-bench runs list
  resut-bench runs show RUN_ID
  resut-bench report RUN_ID --format json|html
  resut-bench export RUN_ID --format evidence-bundle (--trial ID | --all-eligible) --output DIR
  resut-bench verify-bundle DIR
  resut-bench study [--policy FILE] RUN_ID [RUN_ID ...]
  resut-bench compare --run RUN_ID --baseline-instance A --candidate-instance B (--thresholds FILE | --descriptive)
  resut-bench compare --baseline RUN_ID --candidate RUN_ID (--thresholds FILE | --descriptive)
      [--baseline-instance A] [--candidate-instance B] [--allow-incompatible]";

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
    Validate {
        path: PathBuf,
        digest: Option<String>,
    },
    Run {
        path: PathBuf,
        digest: Option<String>,
        thresholds: Option<PathBuf>,
    },
    Report {
        id: String,
        html: bool,
    },
    Export {
        id: String,
        selection: ExportSelection,
        destination: PathBuf,
    },
    VerifyBundle(PathBuf),
    Study {
        ids: Vec<String>,
        policy: Option<PathBuf>,
    },
    Compare {
        selection: Selection,
        thresholds: Option<PathBuf>,
    },
    Resume {
        id: String,
        path: Option<PathBuf>,
    },
    List,
    Show(String),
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
    if first == "validate" || first == "run" {
        if args.next()? != "--suite" {
            return None;
        }
        let path = PathBuf::from(args.next()?);
        let mut digest = None;
        let mut thresholds = None;
        while let Some(flag) = args.next() {
            match flag.to_str()? {
                "--sha256" if digest.is_none() => digest = Some(args.next()?.into_string().ok()?),
                "--thresholds" if first == "run" && thresholds.is_none() => {
                    thresholds = Some(PathBuf::from(args.next()?));
                }
                _ => return None,
            }
        }
        return Some(if first == "validate" {
            Request::Validate { path, digest }
        } else {
            Request::Run {
                path,
                digest,
                thresholds,
            }
        });
    }
    if first == "report" {
        let id = args.next()?.into_string().ok()?;
        if args.next()? != "--format" {
            return None;
        }
        let html = match args.next()?.to_str()? {
            "html" => true,
            "json" => false,
            _ => return None,
        };
        return args
            .next()
            .is_none()
            .then_some(Request::Report { id, html });
    }
    if first == "export" {
        let id = args.next()?.into_string().ok()?;
        if args.next()? != "--format" || args.next()? != "evidence-bundle" {
            return None;
        }
        let mut selection = None;
        let mut destination = None;
        while let Some(flag) = args.next() {
            match flag.to_str()? {
                "--trial" if selection.is_none() => {
                    selection = Some(ExportSelection::Trial(args.next()?.to_str()?.parse().ok()?));
                }
                "--all-eligible" if selection.is_none() => {
                    selection = Some(ExportSelection::AllEligible);
                }
                "--output" if destination.is_none() => {
                    destination = Some(PathBuf::from(args.next()?))
                }
                _ => return None,
            }
        }
        return Some(Request::Export {
            id,
            selection: selection?,
            destination: destination?,
        });
    }
    if first == "verify-bundle" {
        let path = PathBuf::from(args.next()?);
        return args.next().is_none().then_some(Request::VerifyBundle(path));
    }
    if first == "study" {
        let mut policy = None;
        let mut ids = Vec::new();
        while let Some(arg) = args.next() {
            if arg == "--policy" && policy.is_none() && ids.is_empty() {
                policy = Some(PathBuf::from(args.next()?));
            } else {
                let id = arg.into_string().ok()?;
                if id.starts_with('-') {
                    return None;
                }
                ids.push(id);
            }
        }
        return (!ids.is_empty()).then_some(Request::Study { ids, policy });
    }
    if first == "compare" {
        return parse_compare(args);
    }
    if first == "resume" {
        let id = args.next()?.into_string().ok()?;
        let path = match args.next() {
            None => None,
            Some(flag) if flag == "--suite" => Some(PathBuf::from(args.next()?)),
            _ => return None,
        };
        return args
            .next()
            .is_none()
            .then_some(Request::Resume { id, path });
    }
    if first == "runs" {
        let command = args.next()?;
        return match command.to_str()? {
            "list" if args.next().is_none() => Some(Request::List),
            "show" => {
                let id = args.next()?.into_string().ok()?;
                args.next().is_none().then_some(Request::Show(id))
            }
            _ => None,
        };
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

fn parse_compare(mut args: impl Iterator<Item = OsString>) -> Option<Request> {
    let mut options = std::collections::BTreeMap::new();
    let mut allow_incompatible = false;
    let mut descriptive = false;
    while let Some(flag) = args.next() {
        match flag.to_str()? {
            "--allow-incompatible" if !allow_incompatible => allow_incompatible = true,
            "--descriptive" if !descriptive => descriptive = true,
            "--run"
            | "--baseline"
            | "--candidate"
            | "--baseline-instance"
            | "--candidate-instance"
            | "--thresholds" => {
                if options.insert(flag, args.next()?).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let thresholds = options
        .remove(std::ffi::OsStr::new("--thresholds"))
        .map(PathBuf::from);
    if descriptive == thresholds.is_some() {
        return None;
    }
    let mut take = |flag| {
        options
            .remove(std::ffi::OsStr::new(flag))
            .and_then(|value| value.into_string().ok())
    };
    let baseline = take("--baseline-instance");
    let candidate = take("--candidate-instance");
    let selection = if let Some(run) = take("--run") {
        if allow_incompatible {
            return None;
        }
        Selection::Within {
            run,
            baseline: baseline?,
            candidate: candidate?,
        }
    } else {
        Selection::Cross {
            baseline_run: take("--baseline")?,
            candidate_run: take("--candidate")?,
            baseline,
            candidate,
            allow_incompatible,
        }
    };
    options.is_empty().then_some(Request::Compare {
        selection,
        thresholds,
    })
}

/// CLI entry point. The executable directory contains the development mock.
pub fn main_entry(args: impl Iterator<Item = OsString>, executable_dir: &Path) -> u8 {
    let mut args: Vec<OsString> = args.collect();
    let parent = if args.first().is_some_and(|arg| arg == "--run-worker") {
        if args.len() < 3 {
            return 2;
        }
        let parent = args[1]
            .to_str()
            .and_then(|pid| pid.parse::<libc::pid_t>().ok());
        let Some(parent) = parent.filter(|parent| *parent > 1) else {
            return 2;
        };
        args.drain(..2);
        Some(parent)
    } else {
        None
    };
    let Some(request) = parse(args.iter().cloned()) else {
        eprintln!("{USAGE}");
        return 2;
    };
    if matches!(request, Request::Help) {
        println!("{USAGE}");
        return 0;
    }
    let mutating = matches!(request, Request::Run { .. } | Request::Resume { .. });
    if mutating && let Some(parent) = parent {
        resut_bench_adapters::track_runner_supervisor(parent);
    }
    let outcome = install_handlers().map_err(Error::from).and_then(|()| {
        if mutating && parent.is_none() {
            supervise(&args).map_err(Error::from)
        } else {
            execute_request(request, executable_dir, parent)
        }
    });
    match outcome {
        Ok(code) => code,
        Err(error) => {
            let _ = write_json(json!({"status": error.status, "detail": error.detail}));
            error.code
        }
    }
}

fn supervise(args: &[OsString]) -> io::Result<u8> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--run-worker")
        .arg(std::process::id().to_string())
        .args(args)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()?;
    let mut forwarded = false;
    loop {
        if let Some(status) = child.try_wait()? {
            use std::os::unix::process::ExitStatusExt;
            return Ok(status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
                as u8);
        }
        let signal = SIGNAL.load(Ordering::Relaxed);
        if signal != 0 && !forwarded {
            // SAFETY: this is our direct child and it has not been reaped.
            unsafe { libc::kill(child.id() as libc::pid_t, signal) };
            forwarded = true;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn execute_request(
    request: Request,
    executable_dir: &Path,
    parent: Option<libc::pid_t>,
) -> Result<u8> {
    let cancelled = || {
        // SAFETY: getppid has no arguments or caller safety conditions.
        SIGNAL.load(Ordering::Relaxed) != 0
            || parent.is_some_and(|pid| unsafe { libc::getppid() } != pid)
    };
    match request {
        Request::Validate { path, digest } => {
            let loaded = LoadedSuite::read(&path, digest.as_deref())?;
            write_json(
                json!({"status": "ok", "suite_sha256": loaded.digest, "schedule": loaded.suite.schedule()}),
            )?;
        }
        Request::List => {
            let runs = Store::reader(&data_root()?)?
                .map_or_else(|| Ok(Vec::new()), |store| store.list())?;
            write_json(json!({"runs": runs}))?;
        }
        Request::Show(id) => {
            let store =
                Store::reader(&data_root()?)?.ok_or_else(|| Error::new("run_not_found", &id))?;
            write_json(serde_json::to_value(store.show(&id)?)?)?;
        }
        Request::Report { id, html } => {
            let store =
                Store::reader(&data_root()?)?.ok_or_else(|| Error::new("run_not_found", &id))?;
            reporting::report(&store, &id, html, io::stdout().lock())?;
        }
        Request::Export {
            id,
            selection,
            destination,
        } => {
            write_json(evidence::export(
                &data_root()?,
                &id,
                selection,
                &destination,
                &cancelled,
            )?)?;
        }
        Request::VerifyBundle(path) => write_json(evidence::verify(&path)?)?,
        Request::Study { ids, policy } => {
            let store = Store::reader(&data_root()?)?
                .ok_or_else(|| Error::new("run_not_found", "run store is empty"))?;
            let policy = policy.as_deref().map(RecoveryPolicy::read).transpose()?;
            write_json(study::analyze(&store, &ids, policy)?)?;
        }
        Request::Compare {
            selection,
            thresholds,
        } => {
            let store = Store::reader(&data_root()?)?
                .ok_or_else(|| Error::new("run_not_found", "run store is empty"))?;
            let comparison = reporting::compare(&store, selection, thresholds.as_deref())?;
            let code = comparison
                .verdict
                .map_or(0, resut_bench_reporting::Verdict::exit_code);
            write_json(comparison)?;
            return Ok(code);
        }
        Request::Run {
            path,
            digest,
            thresholds,
        } => {
            return write_run(execute::new_run(
                &path,
                digest.as_deref(),
                thresholds.as_deref(),
                &cancelled,
            )?);
        }
        Request::Resume { id, path } => {
            return write_run(execute::resume(&id, path.as_deref(), &cancelled)?);
        }
        Request::Discover | Request::Probe { .. } => {
            return execute_probe(request, executable_dir, &cancelled);
        }
        Request::Help => unreachable!("help is handled before executing"),
    }
    Ok(0)
}

fn write_run(summary: RunSummary) -> Result<u8> {
    let code = match summary.status {
        RunStatus::Invalidated => 6,
        RunStatus::HostRefused => 7,
        _ => summary
            .failure
            .as_ref()
            .map_or(0, |failure| status_exit(failure.status)),
    };
    write_json(summary)?;
    Ok(code)
}

fn execute_probe(
    request: Request,
    executable_dir: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<u8> {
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
        _ => unreachable!("not a probe request"),
    };
    let mut builder = tempfile::Builder::new();
    builder.prefix("resut-bench-");
    let scratch = if let Some(root) = data_override()? {
        std::fs::create_dir_all(&root)?;
        builder.tempdir_in(root)?
    } else {
        builder.tempdir()?
    };
    let mut provider = MockProvider::new(mock, scratch.path().to_owned(), scenario, mode);
    let deadlines = Deadlines::default();
    let report = if matches!(request, Request::Discover) {
        run(&mut provider, &[Phase::Discover], &deadlines, cancelled)
    } else {
        probe(&mut provider, &deadlines, cancelled)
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
    Ok(status_exit(status))
}

pub(crate) fn status_exit(status: Status) -> u8 {
    match status {
        Status::Ok => 0,
        Status::MissingCapability | Status::Unsupported | Status::IncompatibleVersion => 3,
        Status::Compromised => 4,
        Status::DeadlineExceeded => 124,
        Status::Cancelled => {
            128 + match SIGNAL.load(Ordering::Relaxed) {
                0 => libc::SIGTERM as u8,
                signal => signal as u8,
            }
        }
        _ => 1,
    }
}

fn write_json(document: impl Serialize) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &document)?;
    writeln!(out)
}
