use resut_bench::{Deadlines, Report, probe};
use resut_bench_adapters::{MockProvider, Mode, Outcome, Phase, PhaseData, Provider, Status};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const MOCK: &str = env!("CARGO_BIN_EXE_mock-provider");
const MODES: [Mode; 2] = [Mode::PerInvocation, Mode::Resident];

struct Case {
    dir: TempDir,
}

impl Case {
    fn new() -> Self {
        let target = Path::new(MOCK).parent().unwrap();
        let dir = tempfile::Builder::new()
            .prefix("lifecycle-")
            .tempdir_in(target)
            .unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn scenario(&self, scenario: Value) -> PathBuf {
        let path = self.path("scenario.json");
        fs::write(&path, serde_json::to_vec(&scenario).unwrap()).unwrap();
        path
    }

    fn run(&self, mode: Mode, scenario: Value, deadlines: &Deadlines) -> (Report, Vec<u8>) {
        let mut provider = MockProvider::new(
            PathBuf::from(MOCK),
            self.dir.path().to_owned(),
            Some(self.scenario(scenario)),
            mode,
        );
        let report = probe(&mut provider, deadlines, &|| false);
        (report, provider.take_stderr())
    }
}

#[test]
fn all_phases_run_in_order_in_both_modes() {
    for mode in MODES {
        let case = Case::new();
        let (report, diagnostic) = case.run(
            mode,
            json!({"build_id": "candidate-b", "slow_start_ms": 20, "speed_factor": 2.0,
                   "memory_growth_kib": 128, "memory_factor": 1.5}),
            &Deadlines::default(),
        );
        assert_eq!(report.status, Status::Ok, "{report:?}");
        assert!(diagnostic.is_empty());
        assert_eq!(
            report
                .phases
                .iter()
                .map(|phase| phase.phase)
                .collect::<Vec<_>>(),
            Phase::ALL
        );
        for phase in report.phases {
            let expected = match phase.phase {
                Phase::Discover => Outcome::Supported(PhaseData::Discovery {
                    build_id: "candidate-b".into(),
                    mode,
                }),
                Phase::Capabilities => {
                    Outcome::Supported(PhaseData::Capabilities { generate: true })
                }
                Phase::Generate => Outcome::Supported(PhaseData::Generated {
                    bytes: 21,
                    includes_start_load_unload: mode == Mode::PerInvocation,
                }),
                Phase::Start | Phase::Load | Phase::Unload if mode == Mode::PerInvocation => {
                    Outcome::NotApplicable("included in each generate invocation".into())
                }
                _ => Outcome::Supported(PhaseData::Done),
            };
            assert_eq!(phase.outcome, expected, "{mode:?} {:?}", phase.phase);
        }
        assert_eq!(
            fs::read(case.path("generated.txt")).unwrap(),
            b"resut benchmark mock\n"
        );
    }
}

#[test]
fn hangs_respect_each_applicable_phase_deadline() {
    for mode in MODES {
        for phase in Phase::ALL {
            if mode == Mode::PerInvocation
                && matches!(phase, Phase::Start | Phase::Load | Phase::Unload)
            {
                continue; // Covered as NotApplicable in the success path.
            }
            let case = Case::new();
            let ready_file = case.path("phase-entered");
            let mut deadlines = Deadlines::default();
            let short = Duration::from_millis(300);
            deadlines.set(phase, short);
            let start = Instant::now();
            let (report, _) = case.run(
                mode,
                json!({"fault": {"phase": phase.name(), "kind": "hang"}, "ready_file": ready_file}),
                &deadlines,
            );
            let elapsed = start.elapsed();
            assert_fault(&report, phase, Status::DeadlineExceeded);
            assert!(
                ready_file.is_file(),
                "{mode:?} {phase:?} never reached the injected hang"
            );
            assert!(
                elapsed >= short && elapsed < Duration::from_secs(2),
                "{mode:?} {phase:?}: {elapsed:?}"
            );
        }
    }
}

#[test]
fn classifies_failures_independently_of_stderr() {
    let diagnostic =
        "{\"phase\":\"generate\",\"bytes\":21}\ncrashed, deadline_exceeded, missing capability";
    let faults = [
        ("crash", Status::Crashed),
        ("nonzero", Status::ExitFailure),
        ("malformed", Status::MalformedOutput),
        ("missing", Status::MissingOutput),
        ("extra", Status::ExtraOutput),
        ("missing_file", Status::MissingOutput),
        ("malformed_file", Status::MalformedOutput),
    ];
    for mode in MODES {
        for (mut scenario, expectation) in faults
            .into_iter()
            .map(|(kind, status)| {
                (
                    json!({"fault": {"phase": "generate", "kind": kind}}),
                    Some((Phase::Generate, status)),
                )
            })
            .chain([
                (
                    json!({"missing_capability": true}),
                    Some((Phase::Capabilities, Status::MissingCapability)),
                ),
                (json!({}), None),
            ])
        {
            let case = Case::new();
            let (quiet, quiet_stderr) = case.run(mode, scenario.clone(), &Deadlines::default());
            scenario["stderr"] = json!(diagnostic);
            let (noisy, noisy_stderr) = case.run(mode, scenario, &Deadlines::default());
            if let Some((phase, status)) = expectation {
                assert_fault(&quiet, phase, status);
            } else {
                assert_eq!(quiet.status, Status::Ok, "{quiet:?}");
            }
            assert_eq!(quiet, noisy);
            assert!(quiet_stderr.is_empty());
            let noisy_stderr = String::from_utf8(noisy_stderr).unwrap();
            assert!(noisy_stderr.contains(diagnostic), "{noisy_stderr}");
        }
    }
}

#[test]
fn hung_trees_are_gone_before_teardown_returns() {
    for mode in MODES {
        let case = Case::new();
        let ready = case.path("owned.json");
        let mut deadlines = Deadlines::default();
        deadlines.set(Phase::Generate, Duration::from_millis(350));
        let (report, _) = case.run(mode, tree_hang(&ready), &deadlines);
        assert_fault(&report, Phase::Generate, Status::DeadlineExceeded);
        assert_gone(&tree_pids(&ready));
    }
}

#[test]
fn interrupted_runner_terminates_only_its_own_tree() {
    for (signal, mode) in [
        (libc::SIGINT, "per-invocation"),
        (libc::SIGTERM, "resident"),
    ] {
        let case = Case::new();
        let unrelated_marker = case.path("unrelated-ready");
        let mut unrelated = OwnedChild(
            Command::new(MOCK)
                .arg("tree-leaf")
                .arg(&unrelated_marker)
                .spawn()
                .unwrap(),
        );
        wait_for_file(&unrelated_marker, &mut unrelated.0);
        std::os::unix::fs::symlink(MOCK, case.path("mock-provider")).unwrap();
        let ready = case.path("owned.json");
        let scenario = case.scenario(tree_hang(&ready));
        let stdout = case.path("runner-out");
        let mut runner = OwnedChild(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "runner_subprocess", "--ignored", "--nocapture"])
                .env("RESUT_BENCH_DATA_ROOT", case.path("probe-data"))
                .env("MOCK_TEST_CLI_SCENARIO", scenario)
                .env("MOCK_TEST_CLI_MODE", mode)
                .stdout(fs::File::create(&stdout).unwrap())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        wait_for_file(&ready, &mut runner.0);
        let pids = tree_pids(&ready);
        assert!(pids.iter().all(|pid| exists(*pid)));
        // SAFETY: this is the direct test child just spawned and still unreaped.
        assert_eq!(
            unsafe { libc::kill(runner.0.id() as libc::pid_t, signal) },
            0
        );
        let status = wait_for_exit(&mut runner.0);
        let text = fs::read_to_string(stdout).unwrap();
        assert_eq!(status.code(), Some(128 + signal), "{status}: {text}");
        let report: Report =
            serde_json::from_str(text.lines().find(|line| line.starts_with('{')).unwrap()).unwrap();
        assert_fault(&report, Phase::Generate, Status::Cancelled);
        assert_gone(&pids);
        assert!(
            unrelated.0.try_wait().unwrap().is_none(),
            "unrelated mock was terminated"
        );
    }
}

// Cargo exposes the standalone mock binary to these tests. This subprocess
// calls the same CLI entry point as resut-bench for signal/exit-code tests.
#[test]
#[ignore = "subprocess fixture driven by interrupted_runner_terminates_only_its_own_tree"]
fn runner_subprocess() {
    let Some(scenario) = std::env::var_os("MOCK_TEST_CLI_SCENARIO") else {
        return;
    };
    let executable_dir = Path::new(&scenario).parent().unwrap();
    let args = [
        OsString::from("probe"),
        "--provider".into(),
        "mock".into(),
        "--mode".into(),
        std::env::var_os("MOCK_TEST_CLI_MODE").unwrap(),
        "--scenario".into(),
        scenario.clone(),
    ];
    std::process::exit(i32::from(resut_bench::cli::main_entry(
        args.into_iter(),
        executable_dir,
    )));
}

fn assert_fault(report: &Report, phase: Phase, status: Status) {
    assert_eq!(report.status, status, "{report:?}");
    let failure = report.failure.as_ref().unwrap();
    assert_eq!(
        (failure.phase, failure.fault.status),
        (phase, status),
        "{report:?}"
    );
    assert!(report.cleanup_failure.is_none(), "{report:?}");
    assert_eq!(report.phases.len(), phase as usize, "{report:?}");
}

fn tree_hang(ready: &Path) -> Value {
    json!({"fault": {"phase": "generate", "kind": "hang"}, "tree": true, "ready_file": ready})
}

fn tree_pids(path: &Path) -> [libc::pid_t; 3] {
    let pids: [libc::pid_t; 3] = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(pids.iter().all(|pid| *pid > 1), "{pids:?}");
    assert!(
        pids[0] != pids[1] && pids[0] != pids[2] && pids[1] != pids[2],
        "{pids:?}"
    );
    pids
}

fn exists(pid: libc::pid_t) -> bool {
    // SAFETY: signal zero checks existence without sending a signal.
    unsafe {
        libc::kill(pid, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    }
}

fn assert_gone(pids: &[libc::pid_t]) {
    for &pid in pids {
        assert!(!exists(pid), "owned mock process {pid} survived teardown");
    }
}

fn wait_for_file(path: &Path, child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !path.try_exists().unwrap() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "child exited before {path:?}"
        );
        assert!(Instant::now() < deadline, "timed out waiting for {path:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_exit(child: &mut Child) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "runner did not exit after interruption"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

struct OwnedChild(Child);

impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "timing calibration, run in isolation with --nocapture"]
fn collector_overhead() {
    let case = Case::new();
    let scenario = case.scenario(json!({"memory_growth_kib": 4096, "speed_factor": 0.1}));
    let context = || resut_bench_adapters::PhaseContext {
        deadline: Instant::now() + Duration::from_secs(2),
        cancelled: &|| false,
    };
    for mode in MODES {
        let mut providers = [false, true].map(|enabled| {
            let scratch = case.path(if enabled { "on" } else { "off" });
            fs::create_dir_all(&scratch).unwrap();
            let mut provider =
                MockProvider::new(PathBuf::from(MOCK), scratch, Some(scenario.clone()), mode);
            if enabled {
                provider.enable_measurements(Duration::from_millis(5));
            }
            provider.phase(Phase::Start, context()).unwrap();
            provider
        });
        let mut times = [Vec::new(), Vec::new()];
        let mut collector_count = 0;
        for pair in 0..21 {
            for index in [pair % 2, 1 - pair % 2] {
                let provider = &mut providers[index];
                let phase_context = context();
                let start = Instant::now();
                provider.phase(Phase::Generate, phase_context).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1_000.0;
                let measurements = provider.take_generation_measurements();
                assert_eq!(measurements.is_some(), index == 1);
                if let Some(measurement) = measurements
                    && let resut_bench_adapters::TrialMemory::Sampled(sampled) = measurement.memory
                {
                    collector_count += sampled.sample_count;
                }
                if pair > 0 {
                    times[index].push(elapsed);
                }
            }
        }
        for provider in &mut providers {
            provider.cleanup().unwrap();
        }
        let [off, on] = times.map(|mut durations| {
            durations.sort_by(f64::total_cmp);
            (durations[9] + durations[10]) / 2.0
        });
        println!(
            "{mode:?}: n=20 per condition, off median={off:.3} ms, on median={on:.3} ms, delta={:+.3} ms, live samples including warmup={collector_count}",
            on - off
        );
    }
}
