use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};

const BENCH: &str = env!("CARGO_BIN_EXE_resut-bench");

struct Case {
    temp: tempfile::TempDir,
    mock: PathBuf,
    scenario: PathBuf,
}

impl Case {
    fn new() -> Self {
        let target = Path::new(BENCH).parent().unwrap();
        let temp = tempfile::Builder::new()
            .prefix("m3-")
            .tempdir_in(target)
            .unwrap();
        let mock = target.join("mock-provider");
        assert!(
            mock.is_file(),
            "build both workspace binaries before running this test"
        );
        let scenario = temp.path().join("scenario.json");
        fs::write(
            &scenario,
            r#"{"memory_growth_kib":16384,"speed_factor":0.04}"#,
        )
        .unwrap();
        Self {
            temp,
            mock,
            scenario,
        }
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(BENCH);
        command
            .env("RESUT_BENCH_DATA_ROOT", self.temp.path().join("data"))
            .env_remove("RESUT_BENCH_OBJECT_LIMIT_BYTES");
        command
    }

    fn suite(&self, mode: &str, lock: Option<&Path>) -> PathBuf {
        let path = self.temp.path().join("suite.toml");
        let lock = lock
            .map(|path| format!("cooperating_lock = {path:?}"))
            .unwrap_or_default();
        let suite = include_str!("../../../schemas/benchmark/v1/fixtures/m3-host-suite.toml")
            .replace(r#"cooperating_lock = "/example/cooperating.lock""#, &lock)
            .replace(r#""/example/mock-provider""#, &format!("{:?}", self.mock))
            .replace(
                r#""/example/scenario.json""#,
                &format!("{:?}", self.scenario),
            )
            .replace(r#"mode = "per_invocation""#, &format!("mode = {mode:?}"));
        fs::write(&path, suite).unwrap();
        path
    }

    fn run(&self, path: &Path) -> Value {
        let run = document(
            self.cli()
                .args(["run", "--suite"])
                .arg(path)
                .output()
                .unwrap(),
            0,
        );
        document(
            self.cli()
                .args(["runs", "show", run["run_id"].as_str().unwrap()])
                .output()
                .unwrap(),
            0,
        )
    }
}

fn document(output: Output, exit: i32) -> Value {
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn measured(metric: &Value) -> u64 {
    assert_eq!(metric["observation"]["status"], "measured", "{metric}");
    metric["observation"]["value"].as_u64().unwrap()
}

#[test]
fn memory_growth_stores_distinct_child_high_water_counters() {
    let case = Case::new();
    let run = case.run(&case.suite("per_invocation", None));
    let metrics = &run["trials"][0]["metrics"];
    assert_eq!(run["trials"].as_array().unwrap().len(), 1);
    let rss = &metrics["memory"]["rss"];
    let footprint = &metrics["memory"]["physical_footprint"];
    assert_eq!(rss["source"], "wait4_ru_maxrss");
    assert_eq!(
        footprint["source"],
        "proc_pid_rusage_lifetime_max_phys_footprint"
    );
    for metric in [rss, footprint] {
        assert_eq!(metric["scope"], "process");
        assert_eq!(metric["method"], json!({"kind":"high_water"}));
        assert_eq!(metric["unit"], "bytes");
        assert!(measured(metric) >= 16 * 1024 * 1024, "{metric}");
    }
    assert_ne!(measured(rss), measured(footprint));
    assert_eq!(metrics["wall_time"]["unit"], "nanoseconds");
    assert!(measured(&metrics["wall_time"]) >= 50_000_000);
    assert!(run["block_results"][0]["lifetime_memory"].is_null());
}

#[test]
fn resident_trial_samples_and_block_lifetime_counters_are_distinct() {
    let case = Case::new();
    let run = case.run(&case.suite("resident", None));
    let trials = run["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 2);
    for trial in trials {
        let memory = &trial["metrics"]["memory"];
        for (key, source) in [
            ("rss", "proc_pid_rusage_resident_size"),
            ("physical_footprint", "proc_pid_rusage_phys_footprint"),
        ] {
            let metric = &memory[key];
            assert_eq!(metric["source"], source);
            assert_eq!(metric["scope"], "process");
            assert_eq!(metric["method"]["kind"], "sampled_peak");
            assert_eq!(metric["method"]["target_interval_ms"], 2);
            assert!(metric["method"]["sample_count"].as_u64().unwrap() >= 2);
            assert!(measured(metric) >= 16 * 1024 * 1024);
        }
    }
    let block = &run["block_results"][0]["lifetime_memory"];
    for key in ["rss", "physical_footprint"] {
        assert_eq!(block[key]["method"], json!({"kind":"high_water"}));
        assert!(measured(&block[key]) >= 16 * 1024 * 1024);
    }
}

struct PipeChild(Child);

impl Drop for PipeChild {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

#[test]
fn cooperating_lock_contends_with_lockf_in_another_process() {
    let case = Case::new();
    let lock = case.temp.path().join("cooperating.lock");
    let suite = case.suite("per_invocation", Some(&lock));
    let mut holder = PipeChild(
        Command::new("/usr/bin/lockf")
            .arg("-k")
            .arg(&lock)
            .args(["/bin/sh", "-c", "echo locked; read -r line"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(holder.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready.trim(), "locked");
    let busy = document(
        case.cli()
            .args(["run", "--suite"])
            .arg(&suite)
            .output()
            .unwrap(),
        5,
    );
    assert_eq!(busy["status"], "busy");
    let runs = document(case.cli().args(["runs", "list"]).output().unwrap(), 0);
    assert_eq!(runs["runs"], json!([]));
    drop(holder);
    assert_eq!(case.run(&suite)["status"], "complete");
    assert!(lock.is_file());
}

#[test]
fn competitor_screen_keeps_visible_matches_when_other_names_are_withheld() {
    let case = Case::new();
    let suite = case.suite("per_invocation", None);
    let source = fs::read_to_string(&suite).unwrap().replace(
        r#"on_recovery_failure = "compromised""#,
        "on_recovery_failure = \"refuse\"\ncompeting_process_names = [\"mock-provider\"]",
    );
    fs::write(&suite, source).unwrap();
    // This unrelated mock only waits for input. Its own pipe controls its lifetime.
    let competitor = PipeChild(
        Command::new(&case.mock)
            .arg("resident")
            .arg("--output")
            .arg(case.temp.path())
            .args(["--mode", "resident"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let refused = document(
        case.cli()
            .args(["run", "--suite"])
            .arg(suite)
            .output()
            .unwrap(),
        7,
    );
    assert_eq!(refused["status"], "host_refused");
    let run = document(
        case.cli()
            .args(["runs", "show", refused["run_id"].as_str().unwrap()])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(run["trials"], json!([]));
    let before = &run["block_results"][0]["host_before"][0];
    assert!(
        before["violations"]
            .as_array()
            .unwrap()
            .contains(&json!("competing_processes"))
    );
    let screen = &before["initial"]["competitors"]["observation"];
    assert!(screen["value"].as_array().unwrap().contains(&json!({
        "pid": competitor.0.id(), "name": "mock-provider"
    })));
}

#[test]
#[ignore = "stand-in process invoked by the activity-screen test"]
fn activity_fixture() {
    println!("CPU fixture ready");
    if std::env::var_os("M6_BUSY_FIXTURE").is_some() {
        let finished = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let _ = std::io::stdin().read_line(&mut String::new());
                finished.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            while !finished.load(std::sync::atomic::Ordering::Relaxed) {
                std::hint::spin_loop();
            }
        });
    } else {
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

#[test]
fn active_competitor_cpu_time_distinguishes_idle_and_busy_processes() {
    let case = Case::new();
    let lock = case.temp.path().join("activity.lock");
    let suite = case.suite("per_invocation", Some(&lock));
    let name = format!("m6-cpu-{}", std::process::id());
    let fixture = case.temp.path().join(&name);
    fs::copy(std::env::current_exe().unwrap(), &fixture).unwrap();
    let policy = format!(
        "on_recovery_failure = \"refuse\"\nactive_competing_process_names = [{name:?}]\nactive_competitor_min_cpu_percent = 10\nactive_competitor_window_ms = 250"
    );
    let source = fs::read_to_string(&suite)
        .unwrap()
        .replace("on_recovery_failure = \"compromised\"", &policy);
    fs::write(&suite, source).unwrap();
    for busy in [false, true] {
        let mut command = Command::new(&fixture);
        command
            .args(["--ignored", "--exact", "activity_fixture", "--nocapture"])
            .env_remove("M6_BUSY_FIXTURE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if busy {
            command.env("M6_BUSY_FIXTURE", "1");
        }
        let mut child = PipeChild(command.spawn().unwrap());
        let mut stdout = BufReader::new(child.0.stdout.take().unwrap());
        assert!(
            (&mut stdout)
                .lines()
                .any(|line| line.unwrap().contains("CPU fixture ready"))
        );
        let output = case
            .cli()
            .args(["run", "--suite"])
            .arg(&suite)
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        let run = document(
            case.cli()
                .args(["runs", "show", result["run_id"].as_str().unwrap()])
                .output()
                .unwrap(),
            0,
        );
        let before = &run["block_results"][0]["host_before"][0];
        let process = before["initial"]["active_competitors"]["observation"]["value"]
            .as_array()
            .unwrap()
            .iter()
            .find(|process| process["pid"] == child.0.id())
            .unwrap();
        assert_eq!(process["name"], name);
        let cpu = &process["cpu_percent"];
        assert_eq!(cpu["source"], "proc_pid_rusage_cpu_time");
        assert_eq!(
            cpu["method"],
            json!({"kind":"cpu_time_delta","target_window_ms":250})
        );
        assert_eq!(cpu["observation"]["status"], "measured");
        let percent = cpu["observation"]["value"].as_f64().unwrap();
        assert_eq!(percent >= 10.0, busy, "{cpu}");
        assert_eq!(
            output.status.code(),
            Some(if busy { 7 } else { 0 }),
            "{result}"
        );
        assert_eq!(
            result["status"],
            if busy { "host_refused" } else { "complete" }
        );
        assert_eq!(
            before["violations"]
                .as_array()
                .unwrap()
                .contains(&json!("active_competing_processes")),
            busy,
        );
        assert_eq!(run["trials"].as_array().unwrap().is_empty(), busy);
        drop(child);
    }
}

#[test]
fn suite_validates_activity_screen_limits_and_name_list() {
    let case = Case::new();
    let suite = case.suite("per_invocation", None);
    let source = fs::read_to_string(&suite).unwrap();
    for (fields, code) in [
        (
            "active_competing_process_names = [\"fixture\"]\nactive_competitor_min_cpu_percent = 10\nactive_competitor_window_ms = 250",
            0,
        ),
        ("active_competing_process_names = [\" \"]", 2),
        ("active_competing_process_names = \"fixture\"", 2),
        ("active_competitor_min_cpu_percent = 0", 2),
        ("active_competitor_min_cpu_percent = 10001", 2),
        ("active_competitor_window_ms = 0", 2),
        ("active_competitor_window_ms = 1001", 2),
    ] {
        fs::write(
            &suite,
            source.replace("[host_policy]", &format!("[host_policy]\n{fields}")),
        )
        .unwrap();
        document(
            case.cli()
                .args(["validate", "--suite"])
                .arg(&suite)
                .output()
                .unwrap(),
            code,
        );
    }
}

#[test]
#[ignore = "unsandboxed reference-Mac check; requires RESUT_BENCH_HOST_COUNTERS=1"]
fn reference_mac_counters_match_time_l() {
    assert_eq!(
        std::env::var("RESUT_BENCH_HOST_COUNTERS").as_deref(),
        Ok("1")
    );
    let case = Case::new();
    let run = case.run(&case.suite("per_invocation", None));
    let trial = &run["trials"][0];
    assert_eq!(trial["status"], "ok");
    let reference_output = case.temp.path().join("reference-output");
    fs::create_dir(&reference_output).unwrap();
    let output = Command::new("/usr/bin/time")
        .env("LC_ALL", "C")
        .arg("-l")
        .arg(&case.mock)
        .args(["generate", "--output"])
        .arg(reference_output)
        .args(["--mode", "per_invocation", "--scenario"])
        .arg(&case.scenario)
        .arg("--requested")
        .arg(trial["requested_settings"].to_string())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let counters = String::from_utf8(output.stderr).unwrap();
    for (key, label) in [
        ("rss", "maximum resident set size"),
        ("physical_footprint", "peak memory footprint"),
    ] {
        let runner = measured(&trial["metrics"]["memory"][key]);
        let time: u64 = counters
            .lines()
            .find_map(|line| line.trim().strip_suffix(label))
            .unwrap_or_else(|| panic!("missing {label} in {counters}"))
            .trim()
            .parse()
            .unwrap();
        assert!(time > 0, "{label}: {counters}");
        let tolerance = (2 * 1024 * 1024).max(time / 10);
        println!("{label}: runner={runner} B, time -l={time} B, tolerance={tolerance} B");
        assert!(runner.abs_diff(time) <= tolerance);
    }
}
