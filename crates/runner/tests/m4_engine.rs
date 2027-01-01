mod engine_stand_in;
#[path = "support/suite.rs"]
mod suite_fixture;

use serde_json::Value;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const BENCH: &str = env!("CARGO_BIN_EXE_resut-bench");
const SUITE: &str = include_str!("../../../suites/engine-klein-builds.toml");
const CASES: [&str; 2] = ["baseline", "candidate"];

const FLUX3_SMOKE: &str = include_str!("../../../suites/engine-flux3-smoke.toml");
const QWEN_SUITE: &str = include_str!("../../../suites/engine-qwen-turbo-builds.toml");

struct Case {
    temp: tempfile::TempDir,
    suite: PathBuf,
}

impl Case {
    fn new(baseline: &str, candidate: &str, aa: bool) -> Self {
        Self::with_suite(SUITE, baseline, candidate, aa)
    }

    fn qwen(baseline: &str, candidate: &str) -> Self {
        let case = Self::with_suite(QWEN_SUITE, baseline, candidate, false);
        case.use_cache(2);
        case
    }

    fn flux3(baseline: &str, candidate: &str) -> Self {
        let case = Self::with_suite(FLUX3_SMOKE, baseline, candidate, false);
        case.use_cache(2);
        case
    }

    fn with_suite(source: &str, baseline: &str, candidate: &str, aa: bool) -> Self {
        let temp = tempfile::Builder::new()
            .prefix("rbm4-")
            .tempdir_in(Path::new(BENCH).parent().unwrap())
            .unwrap();
        let suite = temp.path().join("suite.toml");
        let text = suite_fixture::without_other_cpu_limit(source)
            .replace("../../logs/gpu.lock", "gpu.lock")
            .replace("keep_awake = true", "keep_awake = false")
            .replace(
                "/resutd\"\n",
                "/resutd\"\nmodel_store = \"fixture-store\"\n",
            )
            .replace("../build/engines/", "engines/")
            .replace("warmups = 1", "warmups = 0")
            .replace("repetitions = 5", "repetitions = 1")
            .replace(
                "minimum_free_memory_percent = 15",
                "minimum_free_memory_percent = 0",
            )
            .replace(
                "maximum_swap_increase_bytes = 536870912",
                "maximum_swap_increase_bytes = 9223372036854775807",
            )
            .replace(
                "require_no_thermal_warning = true",
                "require_no_thermal_warning = false",
            )
            .replace(
                "competing_process_names = [\"resutd\"]",
                "competing_process_names = []",
            )
            .replace(
                &source[source.find("active_competing_process_names = [").unwrap()
                    ..source.find("# 10% of one logical CPU").unwrap()],
                "active_competing_process_names = []\n",
            )
            .replace(
                "minimum_free_memory_percent = 40",
                "minimum_free_memory_percent = 0",
            )
            .replace(
                "minimum_free_memory_percent = 50",
                "minimum_free_memory_percent = 0",
            )
            .replace("generate = 600000", "generate = 7000")
            .replace("recovery_timeout_ms = 30000", "recovery_timeout_ms = 0")
            .replace("recovery_timeout_ms = 5000", "recovery_timeout_ms = 0")
            .replace("sample_interval_ms = 10", "sample_interval_ms = 5")
            .replace("generate = 300000", "generate = 7000")
            .replace(
                "aa_control = false",
                if aa {
                    "aa_control = true"
                } else {
                    "aa_control = false"
                },
            );
        fs::write(&suite, text).unwrap();
        let current = std::env::current_exe().unwrap();
        let current = current.to_str().unwrap().replace('\'', "'\\''");
        for (index, (label, scenario)) in CASES.into_iter().zip([baseline, candidate]).enumerate() {
            let pair = temp.path().join("engines").join(label);
            fs::create_dir_all(&pair).unwrap();
            if scenario.ends_with("v07") {
                for name in ["Metal", "Models", "Engine", "Contracts"] {
                    let dir = pair.join(format!("Resut_Resut{name}.bundle/Resources"));
                    fs::create_dir_all(&dir).unwrap();
                    fs::write(dir.join("payload"), name).unwrap();
                }
            }
            let executable = pair.join("resut");
            fs::write(&executable, format!(
                "#!/bin/sh\nexport FIXTURE_EXE=\"$0\" FIXTURE_ACTION=\"$1\" FIXTURE_SUB=\"$2\" FIXTURE_VALUE=\"$3\" FIXTURE_OPTION=\"$4\" FIXTURE_TTL=\"$5\" FIXTURE_INDEX={index} FIXTURE_SCENARIO={scenario}\nexec '{current}' --ignored --exact engine_stand_in::fixture_cli --nocapture 3>&1 >/dev/null\n"
            )).unwrap();
            fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
            let daemon = pair.join("resutd");
            fs::copy(std::env::current_exe().unwrap(), &daemon).unwrap();
            if index == 1 && !aa && candidate != "identical" {
                use std::io::Write;
                fs::OpenOptions::new()
                    .append(true)
                    .open(&daemon)
                    .unwrap()
                    .write_all(b"candidate")
                    .unwrap();
            }
        }
        Self { temp, suite }
    }

    fn cli(&self) -> Command {
        let mut command = Command::new(BENCH);
        command
            .env("RESUT_BENCH_DATA_ROOT", self.temp.path().join("bench-data"))
            .env("TMPDIR", self.temp.path())
            .env("RESUT_BENCH_REAL", "1")
            .env("FIXTURE_ROOT", self.temp.path())
            .env("HF_HUB_CACHE", self.temp.path().join("fixture-hub"));
        command
    }

    fn run(&self) -> (Output, Value) {
        json_output(self.cli().arg("run").arg("--suite").arg(&self.suite))
    }

    fn use_cache_for_baseline(&self) {
        self.use_cache(1);
    }

    fn use_cache(&self, instances: usize) {
        let suite = fs::read_to_string(&self.suite).unwrap();
        fs::write(
            &self.suite,
            suite.replacen("model_store = \"fixture-store\"\n", "", instances),
        )
        .unwrap();
    }

    fn show(&self, id: &str) -> Value {
        let (output, value) = json_output(self.cli().args(["runs", "show", id]));
        assert!(output.status.success(), "{value}");
        value
    }

    fn log(&self, index: usize) -> String {
        fs::read_to_string(self.temp.path().join(format!("log-{index}"))).unwrap_or_default()
    }

    fn runtime(&self) -> Option<PathBuf> {
        self.find_runtime(engine_stand_in::daemon_present)
    }

    fn find_runtime(&self, matches: impl Fn(&Path) -> bool) -> Option<PathBuf> {
        fs::read_dir(self.temp.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("run"))
            .find(|path| matches(path))
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime() {
            let _ = fs::write(runtime.join("stop"), b"stop");
            let deadline = Instant::now() + Duration::from_secs(2);
            while engine_stand_in::daemon_present(&runtime) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

fn json_output(command: &mut Command) -> (Output, Value) {
    read_json_output(command.output().unwrap())
}

fn read_json_output(output: Output) -> (Output, Value) {
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "stdout {:?}, stderr {:?}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output, value)
}

#[test]
fn census_samples_one_detached_daemon_and_refuses_ambiguous_measurements() {
    let case = Case::new("detached", "detached_pair", false);
    let worker = case
        .cli()
        .arg("run")
        .arg("--suite")
        .arg(&case.suite)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for label in ["baseline", "candidate", "candidate", "baseline"] {
        let runtime = wait_for(|| case.find_runtime(|path| path.join("launch-detached").exists()));
        let request = runtime.join("launch-detached");
        let count = fs::read_to_string(&request).unwrap();
        fs::remove_file(request).unwrap();
        // Launch outside the CLI's ancestry. The helper exits, and its
        // daemon children wait for reparenting before reporting readiness.
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "engine_stand_in::fixture_detached_launcher",
            ])
            .env("FIXTURE_ROOT", case.temp.path())
            .env("RESUT_RUNTIME_ROOT", runtime)
            .env(
                "FIXTURE_DAEMON_PATH",
                case.temp.path().join("engines").join(label).join("resutd"),
            )
            .env("FIXTURE_DETACHED_COUNT", count)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }
    let (output, summary) = read_json_output(worker.wait_with_output().unwrap());
    assert!(output.status.success(), "{summary}");
    let run = case.show(run_id(&summary));
    for (index, block) in run["block_results"].as_array().unwrap().iter().enumerate() {
        let singleton = index == 0 || index == 3;
        if singleton {
            assert_eq!(block["daemon_identification"], "census");
            assert_eq!(
                block["lifetime_memory"]["physical_footprint"]["observation"]["status"],
                "measured"
            );
        } else {
            assert!(block["daemon_identification"].is_null());
            let footprint = &block["lifetime_memory"]["physical_footprint"]["observation"];
            assert_eq!(footprint["status"], "unavailable");
            assert!(
                footprint["reason"]
                    .as_str()
                    .unwrap()
                    .contains("2 new identities"),
                "{footprint}"
            );
        }
        for trial in &run["trials"].as_array().unwrap()[index * 3 + 1..index * 3 + 3] {
            for metric in ["rss", "physical_footprint"] {
                let sample = &trial["metrics"]["memory"][metric];
                let count = sample["method"]["sample_count"].as_u64().unwrap();
                if singleton {
                    assert!(count > 0, "{sample}");
                    assert_eq!(sample["observation"]["status"], "measured");
                } else {
                    assert_eq!(count, 0);
                    assert_eq!(sample["observation"]["status"], "unavailable");
                    assert!(
                        sample["observation"]["reason"]
                            .as_str()
                            .unwrap()
                            .contains("2 new identities"),
                        "{sample}"
                    );
                }
            }
        }
    }
    assert!(case.runtime().is_none());
}

fn wait_for<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + engine_stand_in::FIXTURE_WAIT;
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for fixture state"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn run_id(summary: &Value) -> &str {
    summary["run_id"].as_str().unwrap()
}

fn fixture_thresholds(case: &Case) -> PathBuf {
    let path = case.temp.path().join("thresholds.toml");
    fs::write(
        &path,
        "thresholds_revision = 1\n[budgets.warm]\nmlx_peak_bytes = 0.05\n",
    )
    .unwrap();
    path
}

fn run_with_thresholds(case: &Case, thresholds: &Path) -> (Output, Value) {
    json_output(
        case.cli()
            .args(["run", "--suite"])
            .arg(&case.suite)
            .arg("--thresholds")
            .arg(thresholds),
    )
}

fn compare_with_thresholds(case: &Case, id: &str, thresholds: &Path) -> (Output, Value) {
    json_output(
        case.cli()
            .args([
                "compare",
                "--run",
                id,
                "--baseline-instance",
                "baseline",
                "--candidate-instance",
                "candidate",
                "--thresholds",
            ])
            .arg(thresholds),
    )
}

#[test]
fn same_commit_instrumentation_pair_keeps_variant_and_features() {
    let case = Case::new("ok", "instrumentation", false);
    let suite = fs::read_to_string(&case.suite).unwrap();
    fs::write(
        &case.suite,
        suite.replace("practical_performance", "instrumentation_overhead"),
    )
    .unwrap();
    let thresholds = fixture_thresholds(&case);
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}");
    let (output, comparison) = compare_with_thresholds(&case, run_id(&summary), &thresholds);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(comparison["same_commit_instrumentation_pair"], true);
    assert_eq!(
        comparison["baseline"]["identity"]["recorded"]["engine_build"]["variant"],
        "minimal"
    );
    assert_eq!(
        comparison["candidate"]["identity"]["recorded"]["engine_build"]["variant"],
        "observable"
    );
    assert_eq!(
        comparison["candidate"]["identity"]["recorded"]["engine_build"]["features"],
        serde_json::json!(["telemetry"])
    );
}

#[test]
fn two_builds_finish_abba_with_cold_and_warm_metrics() {
    let case = Case::new("benign_flags", "ok", false);
    let thresholds = fixture_thresholds(&case);
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}, {}", case.log(0));
    assert_eq!(summary["status"], "complete");
    let run = case.show(run_id(&summary));
    let schema = include_str!("../../../schemas/benchmark/v7/run.schema.json");
    jsonschema::draft202012::new(&serde_json::from_str(schema).unwrap())
        .unwrap()
        .validate(&run)
        .unwrap();
    let blocks = run["schedule"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["instance_id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(blocks, ["baseline", "candidate", "candidate", "baseline"]);
    for block in run["block_results"].as_array().unwrap() {
        assert_eq!(block["daemon_identification"], "tree");
        assert_eq!(block["measurement_lease"]["status"], "unsupported");
    }
    assert_ne!(
        run["providers"][0]["daemon_sha256"],
        run["providers"][1]["daemon_sha256"]
    );
    assert_eq!(run["providers"][0]["engine_build"]["dirty"], false);
    assert_eq!(run["providers"][1]["engine_build"]["dirty"], true);
    assert!(
        run["providers"][1]["build_id"]
            .as_str()
            .unwrap()
            .contains("dirty, not reproducible")
    );

    let trials = run["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 12);
    for [start, cold, warm] in trials.as_chunks::<3>().0 {
        assert_eq!(start["engine_phase"], "process_cold");
        assert_eq!(start["output"], Value::Null);
        assert!(
            start["metrics"]["wall_time"]["observation"]["value"]
                .as_u64()
                .unwrap()
                > 0
        );
        assert_eq!(cold["engine_phase"], "model_cold");
        assert_eq!(warm["engine_phase"], "warm");
        for trial in [cold, warm] {
            assert_eq!(trial["status"], "ok");
            assert_eq!(trial["provider_job_id"], "job-fixture");
            assert_eq!(
                trial["provenance"]["output_source"],
                "engine_verified_artifact"
            );
            assert_eq!(trial["requested_settings"]["guidance"], 1.0);
            assert_eq!(trial["requested_settings"]["seed"], 42);
            assert!(trial["setting_mismatches"].as_array().unwrap().is_empty());
            let metrics = &trial["metrics"];
            assert_eq!(metrics["cli_memory"]["rss"]["source"], "wait4_ru_maxrss");
            assert_eq!(
                metrics["cli_memory"]["physical_footprint"]["method"]["kind"],
                "high_water"
            );
            assert_eq!(
                metrics["memory"]["rss"]["source"],
                "proc_pid_rusage_resident_size"
            );
            assert!(
                metrics["memory"]["rss"]["method"]["sample_count"]
                    .as_u64()
                    .unwrap()
                    > 0,
                "{metrics}"
            );
            assert_eq!(
                metrics["memory"]["physical_footprint"]["method"]["kind"],
                "sampled_peak"
            );
            assert_eq!(metrics["engine"][0]["source"], "engine_result");
            assert_eq!(metrics["engine"][0]["scope"], "job");
            assert_eq!(metrics["engine"][0]["observation"]["value"], 1234);
            assert_eq!(
                metrics["engine"][3]["observation"]["availability"],
                "estimated"
            );
        }
    }
    let id = run_id(&summary);
    check_evidence_export(&case, id, trials);
    let (output, comparison) = compare_with_thresholds(&case, id, &thresholds);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(
        comparison["candidate"]["identity"]["labels"],
        serde_json::json!([
            "dirty · build not reproducible",
            "Model source · explicit Engine store"
        ])
    );
    assert_eq!(comparison["same_commit_instrumentation_pair"], false);
    assert_eq!(comparison["metrics"][0]["baseline_median"], 1234.0);
    assert_eq!(
        comparison["metrics"][0]["ratio_interval"],
        serde_json::json!([1.0, 1.0])
    );

    let output = case
        .cli()
        .args(["report", id, "--format", "html"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let original = case.temp.path().join("report.html");
    fs::write(&original, output.stdout).unwrap();
    let isolated = case.temp.path().join("offline");
    fs::create_dir(&isolated).unwrap();
    let copied = isolated.join("copy.html");
    fs::copy(&original, &copied).unwrap();
    fs::remove_file(original).unwrap();
    let html = fs::read_to_string(copied).unwrap();
    assert!(html.contains("dirty · build not reproducible"));
    assert!(html.contains("default-src 'none'; img-src data:"));
    for label in [
        " href=", " srcset=", " url(", "<script", "<iframe", "<link", " @import", "http://",
        "https://",
    ] {
        assert!(
            !html.contains(label),
            "unexpected external reference {label}"
        );
    }
    let pngs: Vec<_> = html
        .split(" src=\"")
        .skip(1)
        .map(|attribute| {
            let uri = attribute.split('"').next().unwrap();
            let data = uri.strip_prefix("data:image/png;base64,").unwrap();
            base64::decode(data).unwrap()
        })
        .collect();
    let expected = include_bytes!("../../../tests/fixtures/engine/solid-512.png");
    assert_eq!(pngs.len(), 8);
    assert!(pngs.iter().all(|png| png == expected));

    assert!(case.runtime().is_none());
    assert_eq!(
        fs::read_to_string(case.temp.path().join("starts")).unwrap(),
        "probe start 0\nprobe stop 0\nprobe start 1\nprobe stop 1\n0\n1\n1\n0\n"
    );
    for index in 0..2 {
        let log = case.log(index);
        assert_eq!(
            log.lines()
                .filter(|line| line.starts_with("start "))
                .count(),
            3
        );
        assert_eq!(
            log.lines().filter(|line| line.starts_with("stop ")).count(),
            3
        );
        let roots = log
            .lines()
            .filter_map(|line| line.strip_prefix("start "))
            .collect::<Vec<_>>();
        assert_eq!(
            roots
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            3
        );
        let probe_root = roots[0];
        let probe_commands: Vec<_> = log
            .lines()
            .filter_map(|line| {
                let (action, path) = line.split_once(' ')?;
                (path == probe_root).then_some(action)
            })
            .collect();
        assert_eq!(
            probe_commands,
            ["--version", "start", "capabilities", "stop"]
        );
    }
}

#[test]
fn measurement_lease_grants_cover_generation_and_are_reaped_before_stop() {
    let case = Case::new("lease_status", "lease_grant", false);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let run = case.show(run_id(&summary));
    for (index, block) in run["block_results"].as_array().unwrap().iter().enumerate() {
        let lease = &block["measurement_lease"];
        assert_eq!(lease["status"], "acquired");
        assert_eq!(lease["holder"], format!("{}-{index}-1", run_id(&summary)));
        assert_eq!(lease["acquired_unix_ms"], 1000);
        assert_eq!(lease["expires_unix_ms"], 3601000);
        assert_eq!(lease["release"], "terminated_and_reaped");
    }
    for index in 0..=1 {
        let log = case.log(index);
        assert_eq!(log.matches("holder reaped").count(), 2);
        for exchange in log.split("measurement ").skip(1) {
            assert!(exchange.find("generate ").unwrap() < exchange.find("holder reaped").unwrap());
        }
    }
}

#[test]
fn measurement_lease_refusal_loss_and_generation_error_are_recorded() {
    for (scenario, failure, lease_status, release, generated) in [
        ("lease_refused", "exit_failure", "refused", None, false),
        (
            "lease_lost",
            "compromised",
            "acquired",
            Some("lost_and_reaped"),
            true,
        ),
        (
            "lease_tamper",
            "malformed_output",
            "acquired",
            Some("terminated_and_reaped"),
            true,
        ),
    ] {
        let case = Case::new(scenario, "ok", false);
        let (output, summary) = case.run();
        assert!(!output.status.success(), "{scenario}: {summary}");
        assert_eq!(
            summary["failure"]["status"], failure,
            "{scenario}: {summary}"
        );
        let run = case.show(run_id(&summary));
        let block = &run["block_results"][0];
        assert_eq!(block["excluded_from_statistics"], true);
        let lease = &block["measurement_lease"];
        assert_eq!(lease["status"], lease_status);
        assert_eq!(lease["release"].as_str(), release);
        let log = case.log(0);
        assert_eq!(log.contains("generate "), generated);
        assert_eq!(log.contains("holder reaped"), release.is_some());
        assert!(case.runtime().is_none(), "{scenario}: {log}");
    }
}

#[test]
fn cancellation_releases_and_reaps_the_measurement_holder() {
    let case = Case::new("lease_cancel", "ok", false);
    let child = case
        .cli()
        .arg("run")
        .arg("--suite")
        .arg(&case.suite)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + engine_stand_in::FIXTURE_WAIT;
    while case
        .find_runtime(|root| root.join("generating").exists())
        .is_none()
    {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    // SAFETY: this is the live CLI child spawned by this test.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(143));
    assert!(case.log(0).contains("holder reaped"));
    assert!(case.runtime().is_none());
    let (_, list) = json_output(case.cli().args(["runs", "list"]));
    let run = case.show(list["runs"][0]["run_id"].as_str().unwrap());
    let block = &run["block_results"][0];
    assert_eq!(block["status"], "interrupted");
    assert_eq!(
        block["measurement_lease"]["release"],
        "terminated_and_reaped"
    );
}

fn check_evidence_export(case: &Case, run_id: &str, trials: &[Value]) {
    let suite: toml::Value = toml::from_str(&fs::read_to_string(&case.suite).unwrap()).unwrap();
    let suite_revision = suite["suite_revision"].as_integer().unwrap().to_string();
    let collection = case.temp.path().join("evidence");
    let export = || {
        let mut command = case.cli();
        command.args([
            "export",
            run_id,
            "--format",
            "evidence-bundle",
            "--all-eligible",
            "--output",
        ]);
        command.arg(&collection);
        command
    };
    let (output, result) = json_output(&mut export());
    assert!(output.status.success(), "{result}");
    let bundles = result["bundles"].as_array().unwrap();
    assert_eq!(bundles.len(), 8);
    for (entry, trial) in bundles
        .iter()
        .zip(trials.iter().filter(|trial| !trial["output"].is_null()))
    {
        assert_eq!(entry["trial_id"], trial["trial_id"]);
        let dir = collection.join(entry["path"].as_str().unwrap());
        let manifest = fs::read_to_string(dir.join("bundle.json")).unwrap();
        for forbidden in ["/private/", "prompts", "stderr", "model_store"] {
            assert!(!manifest.contains(forbidden), "{forbidden}");
        }
        let bundle: Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(bundle["producer"]["job_id"], trial["provider_job_id"]);
        assert_eq!(bundle["suite_revision"], suite_revision);
        assert_eq!(
            bundle["producer"]["build"],
            trial["provenance"]["provider"]["engine_build"]
        );
        assert_eq!(
            bundle["outputs"][0]["artifact"]["sha256"],
            trial["output"]["sha256"]
        );
        let metrics = &trial["metrics"];
        let exported = bundle["measurements"].as_array().unwrap();
        assert_eq!(
            exported.len(),
            5 + metrics["engine"].as_array().unwrap().len()
        );
        assert_eq!(exported[0]["metric"], "wall_time");
        assert_eq!(
            exported[0]["observation"]["method"]["aggregation"],
            "duration"
        );
        assert_eq!(
            exported[0]["observation"]["value"],
            metrics["wall_time"]["observation"]["value"]
        );
        for (index, scope, field) in [
            (1, "memory", "rss"),
            (2, "memory", "physical_footprint"),
            (3, "cli_memory", "rss"),
            (4, "cli_memory", "physical_footprint"),
        ] {
            let source = &metrics[scope][field];
            let observed = &exported[index]["observation"];
            assert_eq!(observed["availability"], source["observation"]["status"]);
            assert_eq!(observed["value"], source["observation"]["value"]);
            assert_eq!(exported[index]["source"], source["source"]);
            if observed["availability"] == "measured" {
                if scope == "memory" {
                    assert_eq!(observed["method"]["aggregation"], "sampled_peak");
                    assert_eq!(
                        observed["method"]["sample_count"],
                        source["method"]["sample_count"]
                    );
                    assert_eq!(observed["method"]["target_interval_ns"], 5_000_000);
                } else {
                    assert_eq!(observed["method"]["aggregation"], "high_water");
                }
            }
        }
        for (measurement, stored) in exported[5..]
            .iter()
            .zip(metrics["engine"].as_array().unwrap())
        {
            if stored["metric"] == "mlx_cache_bytes" {
                assert_eq!(measurement["metric"], "mlx_cached_bytes");
            } else {
                assert_eq!(measurement["metric"], stored["metric"]);
            }
            assert_eq!(measurement["source"], stored["engine_source"]);
            assert_eq!(measurement["stage"], stored["stage"]);
            assert_eq!(measurement["observation"], stored["observation"]);
        }
        let (output, verified) = json_output(case.cli().args(["verify-bundle"]).arg(&dir));
        assert!(output.status.success(), "{verified}");
        assert_eq!(verified["verified_outputs"], 1);
    }
    let (output, result) = json_output(&mut export());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(result["status"], "destination_exists");

    let trial_id = bundles[0]["trial_id"].to_string();
    let single = case.temp.path().join("single");
    let single_export = |destination: &Path| {
        let mut command = case.cli();
        command.args([
            "export",
            run_id,
            "--format",
            "evidence-bundle",
            "--trial",
            &trial_id,
            "--output",
        ]);
        command.arg(destination).stdout(Stdio::piped());
        command
    };
    fs::create_dir(&single).unwrap();
    let (output, result) = json_output(&mut single_export(&single));
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(result["status"], "destination_exists");
    assert_eq!(fs::read_dir(&single).unwrap().count(), 0);

    let raced = case.temp.path().join("concurrent");
    let first = single_export(&raced).spawn().unwrap();
    let second = single_export(&raced).spawn().unwrap();
    let mut outcomes = [first, second].map(|child| {
        let (output, result) = read_json_output(child.wait_with_output().unwrap());
        (
            output.status.code().unwrap(),
            result["status"].as_str().unwrap().to_owned(),
        )
    });
    outcomes.sort_unstable();
    assert_eq!(
        outcomes,
        [(0, "ok".to_owned()), (1, "destination_exists".to_owned())]
    );
    let (output, verified) = json_output(case.cli().args(["verify-bundle"]).arg(&raced));
    assert!(output.status.success(), "{verified}");

    let inside_store = case.temp.path().join("bench-data/bundle");
    let (_, result) = json_output(&mut single_export(&inside_store));
    assert_eq!(result["status"], "invalid_destination");
    assert!(!inside_store.exists());
}

#[test]
fn private_engine_compiler_flags_refuse_publication() {
    let case = Case::new("ok", "private_flags", false);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let id = run_id(&summary);
    let run = case.show(id);
    let trial = run["trials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|trial| trial["instance_id"] == "candidate" && !trial["output"].is_null())
        .unwrap();
    assert_eq!(
        trial["provenance"]["provider"]["engine_build"]["compiler_flags"],
        serde_json::json!(["--remap-path-prefix=/private/fixture=public"])
    );
    let trial_id = trial["trial_id"].to_string();
    for selection in [&["--trial", trial_id.as_str()][..], &["--all-eligible"][..]] {
        let destination = case.temp.path().join("refused-bundle");
        let (output, response) = json_output(
            case.cli()
                .args(["export", id, "--format", "evidence-bundle"])
                .args(selection)
                .arg("--output")
                .arg(&destination),
        );
        assert_eq!(output.status.code(), Some(1), "{response}");
        assert_eq!(response["status"], "private_metadata");
        assert!(
            response["detail"]
                .as_str()
                .unwrap()
                .contains("engine.compiler_flags")
        );
        assert!(!response.to_string().contains("/private/fixture"));
        assert!(!destination.exists());
        assert!(!fs::read_dir(case.temp.path()).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".resut-evidence-")
        }));
    }
}

#[test]
fn identical_daemon_requires_an_explicit_aa_control() {
    let case = Case::new("ok", "identical", false);
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(2));
    assert!(summary["detail"].as_str().unwrap().contains("aa_control"));
    assert!(!case.log(0).contains("start "));
    let case = Case::new("ok", "ok", true);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
}

#[test]
fn rejects_incompatible_version_and_capabilities_before_measured_start() {
    for (scenario, probe_count) in [
        ("old_version", 0),
        ("new_version", 0),
        ("wide_minor", 0),
        ("wide_minor_v06", 0),
        ("new_major", 0),
        ("new_revision", 1),
        ("new_discovery", 1),
    ] {
        let case = Case::new(scenario, "ok", false);
        let (output, summary) = case.run();
        assert_eq!(output.status.code(), Some(3), "{summary}");
        assert_eq!(summary["status"], "incompatible_version");
        if probe_count == 0 {
            assert!(
                summary["detail"]
                    .as_str()
                    .unwrap()
                    .contains("0.1.x through 0.7.x")
            );
            assert!(!case.log(1).contains("start "));
        }
        let log = case.log(0);
        assert_eq!(
            log.lines()
                .filter(|line| line.starts_with("start "))
                .count(),
            probe_count
        );
        assert_eq!(
            log.lines().filter(|line| line.starts_with("stop ")).count(),
            probe_count
        );
        assert!(!case.log(0).contains("generate "));
        assert!(case.runtime().is_none());
    }
}

#[test]
fn cache_and_isolated_explicit_store_are_recorded_in_runs_and_reports() {
    let case = Case::new("v05", "v05_retired", false);
    case.use_cache_for_baseline();
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    assert_eq!(summary["status"], "complete");
    let id = run_id(&summary);
    let run = case.show(id);
    let expected = ["hugging_face_cache", "engine_store"];
    for (provider, source) in run["providers"].as_array().unwrap().iter().zip(expected) {
        assert_eq!(provider["engine_model_source"], source);
    }
    let mut generated = [0; 2];
    for trial in run["trials"].as_array().unwrap() {
        let index = usize::from(trial["instance_id"] == "candidate");
        assert_eq!(
            trial["provenance"]["provider"]["engine_model_source"],
            expected[index]
        );
        if trial["output"].is_object() {
            assert_eq!(trial["status"], "ok");
            assert_eq!(trial["effective_settings"]["precision"], "bf16");
            generated[index] += 1;
        }
    }
    assert_eq!(generated, [4, 4]);
    let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
    assert!(output.status.success(), "{report}");
    let report = report.to_string();
    assert!(report.contains("Model source · Hugging Face cache"));
    assert!(report.contains("Model source · explicit Engine store"));
    assert!(!report.contains("fixture-hub"));
}

#[test]
fn cache_probe_receipts_seed_the_second_probe_and_every_measured_block() {
    let case = Case::new("receipts", "receipts", true);
    case.use_cache(2);
    let suite = fs::read_to_string(&case.suite).unwrap();
    fs::write(
        &case.suite,
        suite.replace("capabilities = 10000", "capabilities = 2000"),
    )
    .unwrap();
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    assert_eq!(summary["status"], "complete");
    assert_eq!(case.log(0).matches("verify ").count(), 1);
    assert_eq!(case.log(1).matches("verify ").count(), 0);
    assert_eq!(case.log(0).matches("seeded ").count(), 2);
    assert_eq!(case.log(1).matches("seeded ").count(), 3);

    let (output, resumed) = json_output(case.cli().args(["resume", run_id(&summary)]));
    assert!(output.status.success(), "{resumed}");
    assert_eq!(case.log(0).matches("verify ").count(), 2);
    assert_eq!(case.log(1).matches("verify ").count(), 0);
    assert_eq!(case.log(0).matches("seeded ").count(), 2);
    assert_eq!(case.log(1).matches("seeded ").count(), 4);
}

#[test]
fn probes_and_blocks_tolerate_missing_receipts() {
    let case = Case::new("v03", "v04", true);
    case.use_cache(2);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    assert_eq!(summary["status"], "complete");
}

#[test]
fn cache_verification_allowance_leaves_explicit_probes_and_generation_bounded() {
    let explicit = Case::new("slow_explicit_probe", "ok", false);
    let suite = fs::read_to_string(&explicit.suite).unwrap();
    fs::write(
        &explicit.suite,
        suite.replace("capabilities = 10000", "capabilities = 2000"),
    )
    .unwrap();
    let (output, failure) = explicit.run();
    assert!(!output.status.success(), "{failure}");
    assert_eq!(failure["status"], "deadline_exceeded");
    assert!(explicit.log(0).contains("capabilities "));
    assert!(!explicit.log(0).contains("generate "));

    let cache = Case::new("receipts_slow_generate", "ok", false);
    cache.use_cache_for_baseline();
    let suite = fs::read_to_string(&cache.suite).unwrap();
    fs::write(
        &cache.suite,
        suite
            .replace("capabilities = 10000", "capabilities = 2000")
            .replace("generate = 7000", "generate = 1000"),
    )
    .unwrap();
    let (output, failed) = cache.run();
    assert!(!output.status.success(), "{failed}");
    assert_eq!(failed["failure"]["phase"], "generate", "{failed}");
    assert_eq!(failed["failure"]["status"], "deadline_exceeded", "{failed}");
    assert!(cache.log(0).contains("generate "));
    assert_eq!(cache.log(0).matches("verify ").count(), 1);
    assert_eq!(cache.log(0).matches("seeded ").count(), 1);
}

#[test]
fn cache_requires_a_compatible_engine_and_a_usable_reported_precision() {
    for scenario in ["ok", "v02"] {
        let case = Case::new(scenario, "ok", false);
        case.use_cache_for_baseline();
        let (output, summary) = case.run();
        assert_eq!(output.status.code(), Some(3), "{summary}");
        assert!(summary.to_string().contains("settings.model_store"));
        assert!(!case.log(0).contains("start "));
    }
    for (scenario, reason) in [
        ("wrong_source", "did not confirm hugging_face_cache"),
        ("cache_error", "model state \"error\""),
    ] {
        let case = Case::new(scenario, "v02", false);
        case.use_cache_for_baseline();
        let (output, summary) = case.run();
        assert!(output.status.success(), "{summary}");
        let run = case.show(run_id(&summary));
        let provider = &run["providers"][0];
        assert!(
            provider["admission_failure"]["detail"]
                .as_str()
                .unwrap()
                .contains(reason)
        );
        assert!(provider.get("engine_model_source").is_none());
        assert!(!case.log(0).contains("generate "));
    }
}

#[test]
fn unsupported_workload_never_enters_the_measured_schedule() {
    assert_workload_excluded("unsupported", "capabilities", "precision");
}

#[test]
fn a_store_with_only_retired_precision_never_enters_the_measured_schedule() {
    assert_workload_excluded(
        "v05_retired_only",
        "preflight",
        "provide the pinned BF16 conversion in the store selected by settings.model_store",
    );
}

fn assert_workload_excluded(scenario: &str, phase: &str, detail: &str) {
    let case = Case::new(scenario, "v05", false);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let run = case.show(run_id(&summary));
    let failure = &run["providers"][0]["admission_failure"];
    assert_eq!(failure["status"], "unsupported");
    assert_eq!(failure["phase"], phase);
    assert!(
        failure["detail"].as_str().unwrap().contains(detail),
        "{failure}"
    );
    for records in ["schedule", "trials"] {
        assert!(
            run[records]
                .as_array()
                .unwrap()
                .iter()
                .all(|record| record["instance_id"] == "candidate")
        );
    }
    let log = case.log(0);
    assert_eq!(
        log.lines()
            .filter(|line| line.starts_with("start "))
            .count(),
        1
    );
    assert_eq!(
        log.lines().filter(|line| line.starts_with("stop ")).count(),
        1
    );
    assert!(!log.contains("generate "));
    assert_eq!(
        case.log(1)
            .lines()
            .filter(|line| line.starts_with("generate "))
            .count(),
        4
    );
}

#[test]
fn unverifiable_probe_stop_refuses_the_run_before_any_block() {
    let case = Case::new("probe_cannot_stop", "ok", false);
    let (output, refusal) = case.run();
    assert_eq!(output.status.code(), Some(4), "{refusal}");
    assert_eq!(refusal["status"], "compromised");
    assert!(
        refusal["detail"]
            .as_str()
            .unwrap()
            .contains("preflight probe")
    );
    let (_, list) = json_output(case.cli().args(["runs", "list"]));
    assert_eq!(list["runs"].as_array().unwrap().len(), 0);
    assert_eq!(
        fs::read_to_string(case.temp.path().join("starts")).unwrap(),
        "probe start 0\n"
    );
    assert!(
        case.runtime().is_some(),
        "escaped probe is only eligible for documented stop"
    );
    let (output, refusal) = case.run();
    assert_eq!(output.status.code(), Some(4), "{refusal}");
    assert_eq!(refusal["status"], "compromised");
    assert_eq!(
        fs::read_to_string(case.temp.path().join("starts")).unwrap(),
        "probe start 0\n"
    );
}

#[test]
fn refusal_codes_are_structured_without_retry_and_tampering_is_rejected() {
    for (scenario, status, exit) in [
        ("resource_refused", "resource_refused", 1),
        ("unsupported_capability", "unsupported", 3),
        ("incompatible_version", "incompatible_version", 3),
        ("tamper", "malformed_output", 1),
    ] {
        let case = Case::new(scenario, "ok", false);
        let (output, summary) = case.run();
        assert_eq!(output.status.code(), Some(exit), "{summary}");
        let run = case.show(run_id(&summary));
        assert_eq!(run["trials"][1]["status"], status);
        assert_eq!(run["trials"][1]["output"], Value::Null);
        assert_eq!(
            case.log(0)
                .lines()
                .filter(|line| line.starts_with("generate "))
                .count(),
            1
        );
        assert!(case.runtime().is_none());
    }
}

#[test]
fn uniform_weight_precision_and_mathematical_integers_match_the_request() {
    let case = Case::new("engine_precision", "numeric_settings", false);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let run = case.show(run_id(&summary));
    let generated: Vec<_> = run["trials"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|trial| trial["output"].is_object())
        .collect();
    assert_eq!(generated.len(), 8);
    for trial in generated {
        let effective = &trial["effective_settings"];
        assert_eq!(effective["precision"], "bf16");
        assert_eq!(effective["width"], 512);
        assert_eq!(effective["height"], 512);
        assert_eq!(effective["steps"], 4);
        assert_eq!(effective["guidance"], 1.0);
        assert_eq!(trial["setting_mismatches"].as_array().unwrap().len(), 0);
        if trial["instance_id"] == "baseline" {
            let components = effective["reported"]["precision"].as_array().unwrap();
            let ids: Vec<_> = components
                .iter()
                .map(|component| component["component"].as_str().unwrap())
                .collect();
            assert_eq!(
                ids,
                ["text_encoder", "denoiser", "scheduler", "vae", "pixels"]
            );
        } else {
            assert!(effective["reported"]["width"].is_f64());
            assert!(effective["reported"]["height"].is_f64());
            assert!(effective["reported"]["steps"].is_f64());
            assert!(effective["reported"]["guidance"].is_u64());
        }
    }
}

#[test]
fn mixed_weight_precision_preserves_the_reported_mismatch() {
    let case = Case::new("mixed_precision", "ok", false);
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(1), "{summary}");
    assert_eq!(summary["failure"]["status"], "settings_mismatch");
    let run = case.show(run_id(&summary));
    let trial = &run["trials"][1];
    let precision = &trial["effective_settings"]["reported"]["precision"];
    assert_eq!(precision[0]["weights"], "bf16");
    assert_eq!(precision[1]["weights"], "f16");
    assert_eq!(trial["effective_settings"]["precision"], *precision);
    assert_eq!(
        trial["setting_mismatches"],
        serde_json::json!([
            {"key": "precision", "requested": "bf16", "effective": precision}
        ])
    );
}

#[test]
fn warm_generation_requires_verified_residency() {
    let case = Case::new("lost_residency", "ok", false);
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(3), "{summary}");
    let run = case.show(run_id(&summary));
    assert_eq!(run["trials"][1]["status"], "ok");
    assert_eq!(run["trials"][2]["status"], "unsupported");
    assert_eq!(run["trials"][2]["engine_phase"], "warm");
    assert_eq!(
        case.log(0)
            .lines()
            .filter(|line| line.starts_with("generate "))
            .count(),
        1,
    );
    assert!(case.runtime().is_none());
}

#[test]
fn an_escaped_daemon_lying_about_stop_compromises_the_block() {
    let case = Case::new("escaped", "ok", false);
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(4), "{summary}");
    let run = case.show(run_id(&summary));
    assert_eq!(run["block_results"][0]["status"], "compromised");
    assert!(
        case.runtime().is_some(),
        "escaped daemon is only eligible for documented stop"
    );
    assert_eq!(
        case.log(1)
            .lines()
            .filter(|line| line.starts_with("start "))
            .count(),
        1
    );
}

#[test]
fn killing_the_worker_reports_the_running_orphan_on_resume_and_new_run() {
    let case = Case::new("orphan", "ok", false);
    let mut child = case
        .cli()
        .args([
            "--run-worker",
            &std::process::id().to_string(),
            "run",
            "--suite",
        ])
        .arg(&case.suite)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let runtime = wait_for(|| {
        let runtime = case.runtime()?;
        runtime.join("generating").exists().then_some(runtime)
    });
    let (_, list) = json_output(case.cli().args(["runs", "list"]));
    let id = list["runs"][0]["run_id"].as_str().unwrap().to_owned();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(runtime.join("pid").exists());

    let (output, refusal) = case.run();
    assert_eq!(output.status.code(), Some(4), "{refusal}");
    assert_eq!(refusal["status"], "compromised");
    let (output, refusal) = json_output(case.cli().args(["resume", &id]));
    assert_eq!(output.status.code(), Some(4), "{refusal}");
    assert_eq!(refusal["status"], "compromised");
    let run = case.show(&id);
    assert_eq!(run["block_results"][0]["status"], "compromised");
    assert_eq!(run["failure"]["status"], "compromised");
    assert!(
        run["block_results"][0]["excluded_from_statistics"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(
        case.log(0)
            .lines()
            .filter(|line| line.starts_with("start "))
            .count(),
        2
    );
}

#[test]
fn changed_daemon_or_resource_pin_invalidates_the_block_and_refuses_resume() {
    for scenario in ["mutate", "mutate_v07"] {
        let case = Case::new(scenario, "ok", false);
        let (output, summary) = case.run();
        assert_eq!(output.status.code(), Some(6), "{summary}");
        let (_, list) = json_output(case.cli().args(["runs", "list"]));
        let id = list["runs"][0]["run_id"].as_str().unwrap();
        let run = case.show(id);
        assert_eq!(run["status"], "invalidated");
        let (output, refusal) = json_output(case.cli().args(["resume", id]));
        assert_eq!(output.status.code(), Some(6), "{refusal}");
        assert_eq!(refusal["status"], "incompatible_resume");
    }
}

#[test]
fn checked_in_suite_resolves_paths_and_schedules_two_rounds() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../suites/engine-klein-builds.toml");
    let (output, value) = json_output(
        Command::new(BENCH)
            .arg("validate")
            .arg("--suite")
            .arg(suite),
    );
    assert!(output.status.success(), "{value}");
    assert_eq!(value["schedule"].as_array().unwrap().len(), 4);
}

#[test]
fn qwen_turbo_completes_abba_with_reports_comparison_and_export() {
    // The second build omits its optional pixels entry, handle marker and two stages.
    let case = Case::qwen("qwen_ok", "qwen_missing_observations");
    let thresholds = fixture_thresholds(&case);
    fs::write(
        &thresholds,
        "thresholds_revision = 1
[budgets.first_job]
mlx_peak_bytes = 0.99
[budgets.follow_up_job]
mlx_peak_bytes = 0.99
",
    )
    .unwrap();
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}, {}", case.log(0));
    let id = run_id(&summary);
    let run = case.show(id);
    assert_eq!(run["run_revision"], 7);
    let schema = include_str!("../../../schemas/benchmark/v7/run.schema.json");
    jsonschema::draft202012::new(&serde_json::from_str(schema).unwrap())
        .unwrap()
        .validate(&run)
        .unwrap();
    let blocks = run["schedule"].as_array().unwrap();
    let order: Vec<_> = blocks
        .iter()
        .map(|b| b["instance_id"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["baseline", "candidate", "candidate", "baseline"]);
    let trials = run["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 24);
    for block in trials.as_chunks::<6>().0 {
        for (index, trial) in block.iter().enumerate() {
            let phase = match index {
                0 => "process_cold",
                1 => "first_job",
                _ => "follow_up_job",
            };
            assert_eq!(trial["kind"], phase);
            assert_eq!(trial["engine_phase"], phase);
            assert_eq!(trial["status"], "ok");
            assert_eq!(trial["setting_mismatches"], serde_json::json!([]));
            if index != 0 {
                assert!(trial["requested_settings"].get("guidance").is_none());
                assert_eq!(trial["effective_settings"]["reported"]["guidance"], 0.0);
                assert_eq!(trial["effective_settings"]["precision"], "bf16");
                let rows = trial["metrics"]["engine"].as_array().unwrap();
                assert!(
                    !rows
                        .iter()
                        .any(|row| row["metric"] == "mlx_model_load_peak_bytes")
                );
                let active = rows
                    .iter()
                    .find(|row| row["metric"] == "mlx_active_bytes")
                    .unwrap();
                assert_eq!(active["observation"]["value"], 0.0);
                let stage = rows
                    .iter()
                    .find(|row| row["metric"] == "stage_duration_ns" && row["stage"] == "run")
                    .unwrap();
                assert_eq!(stage["engine_source"], "resut_daemon");
                assert_eq!(stage["unit"], "nanoseconds");
                assert_eq!(
                    rows.iter()
                        .any(|row| row["metric"] == "stage_duration_ns"
                            && row["stage"] == "model_load"),
                    index == 1
                );
            }
        }
    }

    let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
    assert!(output.status.success(), "{report}");
    assert_eq!(report["counts"]["excluded_trials"], 0);
    for (phase, trial_index, cache_bytes) in [
        ("first_job", 1, 361_308_752.0),
        ("follow_up_job", 2, 347_882_640.0),
    ] {
        let row = |instance, metric| {
            report["summaries"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| {
                    row["instance_id"] == instance
                        && row["phase"] == phase
                        && row["metric"] == metric
                })
                .unwrap()
        };
        assert_eq!(
            row("baseline", "mlx_active_bytes")["distribution"]["median"],
            0.0
        );
        let cached = row("baseline", "mlx_cached_bytes");
        assert_eq!(cached["distribution"]["median"], cache_bytes);
        assert_eq!(cached["measurement"]["metric"], "mlx_cached_bytes");
        assert_eq!(cached["measurement"]["scope"], "end_of_job");
        let recorded = trials[trial_index]["metrics"]["engine"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["metric"] == "mlx_cache_bytes")
            .unwrap();
        assert_eq!(recorded["observation"]["value"], cache_bytes);
        assert_eq!(recorded["scope"], "end_of_job");
        assert!(row("candidate", "mlx_cached_bytes")["distribution"]["median"].is_null());
        for metric in [
            "text_encoding",
            "first_denoising_step",
            "later_denoising_step_mean",
            "decoding",
            "engine_run_time",
        ] {
            assert!(row("baseline", metric)["distribution"]["median"].is_number());
        }
        for metric in ["text_encoding", "later_denoising_step_mean"] {
            assert!(row("candidate", metric)["distribution"]["median"].is_null());
        }
    }
    let encoding = report["summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["instance_id"] == "baseline"
                && row["phase"] == "first_job"
                && row["metric"] == "text_encoding"
        })
        .unwrap();
    assert_eq!(encoding["distribution"]["median"], 1489366042.0);
    let later = report["summaries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["instance_id"] == "baseline"
                && row["phase"] == "first_job"
                && row["metric"] == "later_denoising_step_mean"
        })
        .unwrap();
    assert_eq!(later["distribution"]["median"], 1162214655.0);
    let html = case
        .cli()
        .args(["report", id, "--format", "html"])
        .output()
        .unwrap();
    assert!(html.status.success());
    let html = String::from_utf8(html.stdout).unwrap();
    for label in [
        "first_job",
        "follow_up_job",
        "later_denoising_step_mean",
        "Each total includes weight reads",
        "cannot isolate them",
    ] {
        assert!(html.contains(label), "{label}");
    }
    assert_eq!(html.matches("data:image/png;base64,").count(), 20);
    assert!(!html.contains("mlx_model_load_peak_bytes"));

    let (output, comparison) = compare_with_thresholds(&case, id, &thresholds);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(comparison["comparison_revision"], 3);
    assert_eq!(comparison["images"][0]["matching_png"], true);
    assert_eq!(
        comparison["baseline"]["engine"]["optimizations"],
        serde_json::json!({})
    );
    assert!(comparison.get("process_memory_note").is_none());
    assert_eq!(comparison["verdict"], "within_budget");
    let rows = comparison["metrics"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["phase"], "first_job");
    assert_eq!(rows[0]["baseline_n"], 2);
    assert_eq!(rows[1]["phase"], "follow_up_job");
    assert_eq!(rows[1]["baseline_n"], 8);
    assert_eq!(rows[1]["ratio_interval"], serde_json::json!([1.0, 1.0]));

    let bundle = case.temp.path().join("qwen-bundle");
    let (output, result) = json_output(
        case.cli()
            .args([
                "export",
                id,
                "--format",
                "evidence-bundle",
                "--trial",
                "2",
                "--output",
            ])
            .arg(&bundle),
    );
    assert!(output.status.success(), "{result}");
    let manifest: Value =
        serde_json::from_slice(&fs::read(bundle.join("bundle.json")).unwrap()).unwrap();
    let rows = manifest["measurements"].as_array().unwrap();
    assert!(rows.iter().any(|row| row["metric"] == "stage_duration_ns"
        && row["stage"] == "run"
        && row["source"] == "resut_daemon"));
    assert!(
        rows.iter()
            .any(|row| row["metric"] == "model_cache_hit" && row["unit"] == "count")
    );
    assert!(
        rows.iter().any(|row| row["metric"] == "mlx_cached_bytes"
            && row["observation"]["value"] == 361_308_752.0)
    );
    let (output, result) = json_output(case.cli().arg("verify-bundle").arg(&bundle));
    assert!(output.status.success(), "{result}");

    // Replay a stored observation under its legacy name alongside the new name.
    let db = rusqlite::Connection::open(case.temp.path().join("bench-data/store/index.sqlite3"))
        .unwrap();
    assert_eq!(
        db.execute(
            "UPDATE trials SET record = replace(record, 'mlx_cache_bytes', 'mlx_cached_bytes')
             WHERE run_id = ?1 AND trial_id = 2",
            [id],
        )
        .unwrap(),
        1
    );
    let (output, replay) = json_output(case.cli().args(["report", id, "--format", "json"]));
    assert!(output.status.success(), "{replay}");
    assert_eq!(replay["summaries"], report["summaries"]);
}

#[test]
fn qwen_turbo_refuses_nonconforming_suites_before_provider_discovery() {
    let case = Case::qwen("qwen_ok", "qwen_ok");
    let valid = fs::read_to_string(&case.suite).unwrap();
    for (from, to, detail) in [
        ("steps = 8", "steps = 8\nguidance = 0.0", "omitted guidance"),
        ("steps = 8", "steps = 9", "8 steps"),
        ("steps = 8", "steps = 40", "8 steps"),
        ("bf16", "u8", "BF16"),
        ("reference", "optimized", "profile reference"),
        (
            "qwen_image_euler",
            "provider_default",
            "scheduler qwen_image_euler",
        ),
        ("2.1-Turbo", "2.1-Turboo", "require"),
        ("2.1-Turbo", "2.1", "require"),
        (
            "fc13ba1986fcb905854dc8de2f52eee395f49b5b",
            "wrong",
            "revision",
        ),
        ("resut-engine", "mflux", "Engine-only"),
        ("resut-engine", "diffusers", "Engine-only"),
        (
            "on_recovery_failure = \"refuse\"",
            "on_recovery_failure = \"record\"\nstudy_sample_interval_ms = 250",
            "Engine-only",
        ),
    ] {
        fs::write(&case.suite, valid.replacen(from, to, 1)).unwrap();
        let (output, error) = case.run();
        assert_eq!(output.status.code(), Some(2), "{error}");
        assert!(
            error["detail"].as_str().unwrap().contains(detail),
            "{error}"
        );
    }
    assert!(case.log(0).is_empty() && case.log(1).is_empty());
    let free_case = valid
        .replace("width = 640", "width = 256")
        .replace("height = 640", "height = 1280")
        .replace("[42]", "[9223372036854775807, 23]")
        .replace(
            "A blue ceramic mug on a wooden table in morning light.",
            "A different prompt.",
        );
    fs::write(&case.suite, free_case).unwrap();
    let (output, result) = json_output(case.cli().args(["validate", "--suite"]).arg(&case.suite));
    assert!(output.status.success(), "{result}");

    let klein = Case::new("v05", "v05", false);
    let source = fs::read_to_string(&klein.suite)
        .unwrap()
        .replace("guidance = 1.0\n", "");
    fs::write(&klein.suite, source).unwrap();
    let (output, result) = klein.run();
    assert_eq!(output.status.code(), Some(2), "{result}");
    assert!(
        result["detail"]
            .as_str()
            .unwrap()
            .contains("requires guidance")
    );
}

#[test]
fn qwen_turbo_refuses_incompatible_versions_before_daemon_start() {
    for (scenario, detail) in [
        (
            "qwen_old",
            "Qwen-Image-2.1-Turbo requires Engine 0.5.x through 0.7.x",
        ),
        ("qwen_future", "0.1.x through 0.7.x"),
        ("wide_minor", "0.1.x through 0.7.x"),
        ("wide_minor_v06", "0.1.x through 0.7.x"),
        ("new_major", "0.1.x through 0.7.x"),
    ] {
        let case = Case::qwen(scenario, "qwen_ok");
        let (output, failure) = case.run();
        assert_eq!(output.status.code(), Some(3), "{scenario}: {failure}");
        assert_eq!(failure["status"], "incompatible_version");
        assert!(
            failure["detail"].as_str().unwrap().contains(detail),
            "{scenario}: {failure}"
        );
        assert!(case.log(0).contains("--version "));
        assert!(!case.log(0).contains("start "));
        assert!(!case.log(1).contains("start "));
    }
}

#[test]
fn qwen_turbo_accepts_engine_06_patch_versions() {
    let case = Case::qwen("qwen_ok", "qwen_v06");
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let (output, comparison) = compare_engine(&case, run_id(&summary), &["--descriptive"]);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(comparison["candidate"]["engine"]["version"], "0.6.9");
    assert!(comparison.get("process_memory_note").is_none());
}

#[test]
fn qwen_turbo_checks_live_geometry_before_measuring() {
    for (width, height, detail) in [
        (641, 640, "width"),
        (224, 640, "width"),
        (640, 2592, "height"),
        (2400, 2400, "image area"),
    ] {
        let case = Case::qwen("qwen_ok", "qwen_ok");
        let text = fs::read_to_string(&case.suite)
            .unwrap()
            .replace("width = 640", &format!("width = {width}"))
            .replace("height = 640", &format!("height = {height}"));
        fs::write(&case.suite, text).unwrap();
        let (output, failure) = case.run();
        assert_eq!(output.status.code(), Some(3), "{failure}");
        assert!(
            failure["failure"]["detail"]
                .as_str()
                .unwrap()
                .contains(detail),
            "{failure}"
        );
        for index in 0..2 {
            let log = case.log(index);
            assert_eq!(
                log.lines()
                    .filter(|line| line.starts_with("start "))
                    .count(),
                1
            );
            assert!(!log.contains("generate "));
        }
    }
}

#[test]
fn qwen_turbo_refuses_contradictory_handle_state_and_effective_settings() {
    for (scenario, phase, status, detail, mismatch) in [
        (
            "qwen_wrong_first_hit",
            "first_job",
            "malformed_output",
            "model_cache_hit",
            None,
        ),
        (
            "qwen_wrong_follow_up_hit",
            "follow_up_job",
            "malformed_output",
            "model_cache_hit",
            None,
        ),
        (
            "qwen_preexisting_handle",
            "first_job",
            "unsupported",
            "model handle state",
            None,
        ),
        (
            "qwen_lost_handle",
            "follow_up_job",
            "unsupported",
            "model handle state",
            None,
        ),
        (
            "qwen_nonzero_guidance",
            "first_job",
            "settings_mismatch",
            "settings differ",
            Some("guidance"),
        ),
        (
            "qwen_mixed_weights",
            "first_job",
            "settings_mismatch",
            "settings differ",
            Some("precision"),
        ),
        (
            "qwen_unknown_component",
            "first_job",
            "settings_mismatch",
            "settings differ",
            Some("precision"),
        ),
        (
            "qwen_missing_component",
            "first_job",
            "settings_mismatch",
            "settings differ",
            Some("precision"),
        ),
    ] {
        let case = Case::qwen(scenario, "qwen_ok");
        let (output, summary) = case.run();
        assert!(!output.status.success(), "{summary}");
        let record = case.show(run_id(&summary));
        let trial = record["trials"].as_array().unwrap().last().unwrap();
        assert_eq!(trial["engine_phase"], phase, "{scenario}");
        assert_eq!(trial["status"], status, "{scenario}: {trial}");
        assert!(
            trial["failure"]["detail"]
                .as_str()
                .unwrap()
                .contains(detail),
            "{scenario}"
        );
        if let Some(key) = mismatch {
            assert_eq!(trial["setting_mismatches"][0]["key"], key);
        }
    }
}

#[test]
fn qwen_turbo_zero_baseline_has_no_ratio_or_metric_verdict() {
    let case = Case::qwen("qwen_zero_peak", "qwen_ok");
    let thresholds = fixture_thresholds(&case);
    fs::write(
        &thresholds,
        "thresholds_revision = 1
[budgets.first_job]
mlx_peak_bytes = 0.5
[budgets.follow_up_job]
mlx_peak_bytes = 0.5
",
    )
    .unwrap();
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}");
    let (output, comparison) = compare_with_thresholds(&case, run_id(&summary), &thresholds);
    assert_eq!(output.status.code(), Some(10), "{comparison}");
    assert_eq!(comparison["verdict"], "inconclusive");
    for row in comparison["metrics"].as_array().unwrap() {
        assert_eq!(row["denominator"], 0.0);
        assert!(row["ratio_interval"].is_null());
        assert!(row["relative_delta"].is_null());
        assert!(row["verdict"].is_null());
    }
}

#[test]
fn qwen_stage_budgets_are_descriptive_only() {
    let case = Case::qwen("qwen_ok", "qwen_ok");
    let thresholds = fixture_thresholds(&case);
    fs::write(
        &thresholds,
        "thresholds_revision = 1\n[budgets.first_job]\ntext_encoding = 0.1\n",
    )
    .unwrap();
    let (output, error) = run_with_thresholds(&case, &thresholds);
    assert!(!output.status.success(), "{error}");
    assert_eq!(error["status"], "invalid_thresholds");
    assert!(case.log(0).is_empty());
}

fn compare_engine(case: &Case, id: &str, options: &[&str]) -> (Output, Value) {
    json_output(
        case.cli()
            .args([
                "compare",
                "--run",
                id,
                "--baseline-instance",
                "baseline",
                "--candidate-instance",
                "candidate",
            ])
            .args(options),
    )
}

#[test]
fn resident_engine_comparison_covers_both_generation_phases_and_legacy_replay() {
    for candidate in ["v05_variable_image", "v05"] {
        let case = Case::new("v04", candidate, false);
        let thresholds = fixture_thresholds(&case);
        fs::write(&thresholds, "thresholds_revision = 1\n[budgets.model_cold]\nmlx_peak_bytes = 0.05\n[budgets.warm]\nmlx_peak_bytes = 0.05\n").unwrap();
        let (output, summary) = run_with_thresholds(&case, &thresholds);
        assert!(output.status.success(), "{summary}, {}", case.log(0));
        let id = run_id(&summary);
        let differing = candidate == "v05_variable_image";
        let (output, mut comparison) = compare_with_thresholds(&case, id, &thresholds);
        assert!(output.status.success(), "{comparison}");
        assert_eq!(comparison["comparison_revision"], 3);
        assert_eq!(comparison["verdict"], "within_budget");
        assert_eq!(
            comparison["baseline"]["engine"],
            serde_json::json!({
                "version": "0.4.0", "optimizations": {},
            })
        );
        let optimizations = if differing {
            serde_json::json!({"fixture_optimization": true})
        } else {
            serde_json::json!({})
        };
        assert_eq!(
            comparison["candidate"]["engine"],
            serde_json::json!({
                "version": "0.5.0", "optimizations": optimizations,
            })
        );
        let image = &comparison["images"][0];
        assert_eq!(image["baseline"]["one_png_hash"], true);
        assert_eq!(image["candidate"]["one_png_hash"], !differing);
        assert_eq!(image["matching_png"], !differing);
        assert_eq!(image.get("difference").is_some(), differing);
        if differing {
            // Only model-cold emits the alternate PNG. Both phases contribute.
            assert_eq!(
                image["candidate"]["png_hashes"].as_array().unwrap().len(),
                2
            );
            assert!(
                image["difference"]["max_absolute_channel_difference"]
                    .as_u64()
                    .unwrap()
                    > 0
            );
        }

        let (output, descriptive) = compare_engine(&case, id, &["--descriptive"]);
        assert!(output.status.success(), "{descriptive}");
        assert!(descriptive.get("verdict").is_none());
        assert!(descriptive.get("process_memory_note").is_none());
        assert_eq!(descriptive["images"], comparison["images"]);
        let rows = descriptive["metrics"].as_array().unwrap();
        assert_eq!(rows.len(), 8);
        for phase in ["model_cold", "warm"] {
            for metric in [
                "wall_time",
                "mlx_peak_bytes",
                "daemon_rss",
                "daemon_physical_footprint",
            ] {
                let row = rows
                    .iter()
                    .find(|row| row["phase"] == phase && row["metric"] == metric)
                    .unwrap();
                assert_eq!(row["baseline_n"], 2);
                assert_eq!(row["candidate_n"], 2);
                assert!(row["ratio_interval"].is_array(), "{row}");
            }
        }

        if differing {
            // These resident records use the same trial layout in revision 5.
            let db =
                rusqlite::Connection::open(case.temp.path().join("bench-data/store/index.sqlite3"))
                    .unwrap();
            assert_eq!(db.execute(
                "UPDATE runs SET metadata = json_set(metadata, '$.run_revision', 5) WHERE id = ?1",
                [id],
            ).unwrap(), 1);
            let (output, older) = compare_with_thresholds(&case, id, &thresholds);
            assert!(output.status.success(), "{older}");
            comparison["comparison_revision"] = serde_json::json!(1);
            for field in ["images", "image_review"] {
                comparison.as_object_mut().unwrap().remove(field);
            }
            for side in ["baseline", "candidate"] {
                comparison[side].as_object_mut().unwrap().remove("engine");
                comparison[side]
                    .as_object_mut()
                    .unwrap()
                    .remove("other_cpu");
            }
            assert_eq!(older, comparison);
            let (output, refusal) = compare_engine(&case, id, &["--descriptive"]);
            assert_eq!(output.status.code(), Some(1));
            assert_eq!(refusal["status"], "invalid_comparison");
            assert!(
                refusal["detail"]
                    .as_str()
                    .unwrap()
                    .contains("run revision 6 or later")
            );
        }
    }
}

#[test]
fn flux3_compares_versions_images_and_job_phases() {
    let case = Case::flux3("flux3_baseline", "flux3_candidate");
    let thresholds = fixture_thresholds(&case);
    fs::write(&thresholds, "thresholds_revision = 1\n[budgets.first_job]\nmlx_peak_bytes = 0.1\n[budgets.follow_up_job]\nmlx_peak_bytes = 0.1\n").unwrap();
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}, {}", case.log(0));
    let id = run_id(&summary);
    let run = case.show(id);
    assert_eq!(run["run_revision"], 7);
    let order: Vec<_> = run["schedule"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["instance_id"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["baseline", "candidate", "candidate", "baseline"]);
    let trials = run["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 12);
    for trial in trials
        .iter()
        .filter(|trial| trial["engine_phase"] != "process_cold")
    {
        assert_eq!(trial["status"], "ok");
        assert_eq!(trial["effective_settings"]["precision"], "bf16");
        assert!(trial["effective_settings"].get("guidance").is_none());
        let metrics = trial["metrics"]["engine"].as_array().unwrap();
        let value = |name| {
            metrics.iter().find(|row| row["metric"] == name).unwrap()["observation"]["value"]
                .clone()
        };
        assert_eq!(value("mlx_active_bytes").as_f64(), Some(0.0));
        assert_eq!(
            value("model_cache_hit").as_u64(),
            Some(u64::from(trial["engine_phase"] == "follow_up_job"))
        );
    }
    let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
    assert!(output.status.success(), "{report}");
    assert!(
        report["comparability"]
            .to_string()
            .contains("mean of steps 2 through 16")
    );
    assert!(
        report["comparability"]
            .to_string()
            .contains("maps file pages")
    );
    let summaries = report["summaries"].as_array().unwrap();
    let later: Vec<_> = summaries
        .iter()
        .filter(|row| row["metric"] == "later_denoising_step_mean")
        .collect();
    assert_eq!(later.len(), 4);
    for row in later {
        assert_eq!(row["measurement"]["stage"], "denoising_step_02..16");
        assert_eq!(row["distribution"]["median"].as_f64(), Some(90.0));
    }

    let (output, comparison) =
        compare_engine(&case, id, &["--thresholds", thresholds.to_str().unwrap()]);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(comparison["comparison_revision"], 3);
    assert_eq!(comparison["verdict"], "within_budget");
    assert_eq!(
        comparison["baseline"]["engine"],
        serde_json::json!({"version": "0.4.0", "optimizations": {}})
    );
    assert_eq!(
        comparison["candidate"]["engine"],
        serde_json::json!({
            "version": "0.5.0", "optimizations": {"accelerated_fp32_products": true},
        })
    );
    assert_eq!(comparison["metrics"].as_array().unwrap().len(), 2);
    for row in comparison["metrics"].as_array().unwrap() {
        assert_eq!(row["baseline_n"], 2);
        assert_eq!(row["candidate_n"], 2);
    }

    let images = &comparison["images"][0];
    assert_eq!(images["case"]["seed"], 42);
    assert_eq!(images["baseline"]["one_png_hash"], true);
    assert_eq!(images["candidate"]["one_png_hash"], true);
    assert_eq!(images["matching_png"], false);
    let diff = &images["difference"];
    assert_eq!(diff["max_absolute_channel_difference"], 3);
    assert_eq!(
        diff["mean_absolute_channel_difference"].as_f64(),
        Some(4.0 / 3.0)
    );
    let psnr = diff["psnr_db"].as_f64().unwrap();
    assert!((psnr - 42.901).abs() < 0.002, "{psnr}");
    assert!(
        comparison["image_review"]
            .as_str()
            .unwrap()
            .contains("must inspect")
    );

    let bundle = case.temp.path().join("flux3-bundle");
    let (output, result) = json_output(
        case.cli()
            .args([
                "export",
                id,
                "--format",
                "evidence-bundle",
                "--trial",
                "2",
                "--output",
            ])
            .arg(&bundle),
    );
    assert!(output.status.success(), "{result}");
    let manifest: Value =
        serde_json::from_slice(&fs::read(bundle.join("bundle.json")).unwrap()).unwrap();
    assert!(
        manifest["measurements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["metric"] == "stage_duration_ns" && row["stage"] == "denoising_step_16")
    );
    let (output, result) = json_output(case.cli().arg("verify-bundle").arg(&bundle));
    assert!(output.status.success(), "{result}");

    let (output, descriptive) = compare_engine(&case, id, &["--descriptive"]);
    assert!(output.status.success(), "{descriptive}");
    assert!(descriptive.get("verdict").is_none());
    assert!(descriptive.get("commitment").is_none());
    assert_eq!(descriptive["images"], comparison["images"]);
    let memory: Vec<_> = descriptive["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            matches!(
                row["metric"].as_str(),
                Some("daemon_rss" | "daemon_physical_footprint")
            )
        })
        .collect();
    assert_eq!(memory.len(), 4);
    for row in memory {
        assert!(
            row["reason"]
                .as_str()
                .unwrap()
                .contains("Use the MLX allocator peak")
        );
        assert!(row["baseline_median"].is_number() && row["candidate_median"].is_number());
        assert!(row["relative_delta"].is_null() && row["ratio_interval"].is_null());
    }
}

#[test]
fn flux3_compares_identical_images_without_thresholds() {
    let case = Case::flux3("flux3_baseline", "flux3_identical");
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let id = run_id(&summary);
    let (output, comparison) = compare_engine(&case, id, &["--descriptive"]);
    assert!(output.status.success(), "{comparison}");
    assert_eq!(comparison["images"][0]["matching_png"], true);
    assert!(comparison["images"][0].get("difference").is_none());
    let thresholds = fixture_thresholds(&case);
    let (output, error) =
        compare_engine(&case, id, &["--thresholds", thresholds.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(error["status"], "thresholds_not_recorded");
}

#[test]
fn flux3_engine_06_memory_comparison_depends_on_baseline_weight_loading() {
    for (baseline, mixed) in [("flux3_baseline", true), ("flux3_candidate", false)] {
        let case = Case::flux3(baseline, "flux3_v06");
        let (output, summary) = case.run();
        assert!(output.status.success(), "{summary}");
        let id = run_id(&summary);
        let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
        assert!(output.status.success(), "{report}");
        assert_eq!(
            report["comparability"]
                .to_string()
                .contains("maps file pages"),
            mixed
        );
        let (output, comparison) = compare_engine(&case, id, &["--descriptive"]);
        assert!(output.status.success(), "{comparison}");
        assert_eq!(comparison["candidate"]["engine"]["version"], "0.6.0");
        assert_eq!(comparison.get("process_memory_note").is_some(), mixed);
        for row in comparison["metrics"].as_array().unwrap() {
            match row["metric"].as_str().unwrap() {
                "daemon_rss" | "daemon_physical_footprint" if mixed => {
                    assert!(row["ratio_interval"].is_null(), "{row}");
                }
                "mlx_peak_bytes" => {
                    assert_eq!(row["ratio_interval"], serde_json::json!([1.0, 1.0]))
                }
                _ => {}
            }
        }
    }
}

#[test]
fn flux3_compare_lists_all_hashes_when_one_side_varies() {
    let case = Case::flux3("flux3_baseline", "flux3_variable");
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let (output, comparison) = compare_engine(&case, run_id(&summary), &["--descriptive"]);
    assert!(output.status.success(), "{comparison}");
    let images = &comparison["images"][0];
    assert_eq!(images["baseline"]["one_png_hash"], true);
    assert_eq!(images["candidate"]["one_png_hash"], false);
    assert_eq!(
        images["candidate"]["png_hashes"].as_array().unwrap().len(),
        2
    );
    assert_eq!(images["matching_png"], false);
    let diff = &images["difference"];
    assert_eq!(diff["baseline_sha256"], images["baseline"]["png_hashes"][0]);
    assert_ne!(diff["baseline_sha256"], diff["candidate_sha256"]);
    assert_eq!(diff["max_absolute_channel_difference"], 3);
}

#[test]
fn flux3_compare_refuses_inconsistent_effective_optimizations() {
    let case = Case::flux3("flux3_baseline", "flux3_inconsistent");
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let (output, error) = compare_engine(&case, run_id(&summary), &["--descriptive"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(error["status"], "inconsistent_optimizations");
    assert!(error["detail"].as_str().unwrap().contains("candidate"));
}

#[test]
fn flux3_rejects_unverified_versions_and_nonconforming_suites() {
    let old = Case::flux3("flux3_old", "flux3_candidate");
    let (output, error) = old.run();
    assert_eq!(output.status.code(), Some(3), "{error}");
    assert_eq!(error["status"], "incompatible_version");
    assert!(
        error["detail"]
            .as_str()
            .unwrap()
            .contains("flux-3-image-klein requires Engine 0.4.x through 0.7.x")
    );
    assert!(!old.log(0).contains("start ") && !old.log(1).contains("start "));

    let case = Case::flux3("flux3_baseline", "flux3_candidate");
    let valid = fs::read_to_string(&case.suite).unwrap();
    for (from, to, detail) in [
        (
            "steps = 16",
            "steps = 16\nguidance = 0.0",
            "omitted guidance",
        ),
        ("steps = 16", "steps = 15", "16 steps"),
        ("bf16", "u8", "BF16"),
        ("reference", "optimized", "profile reference"),
        (
            "flux3_flow_map",
            "provider_default",
            "scheduler flux3_flow_map",
        ),
        ("flux-3-image-klein", "flux-3-image-kleinn", "revision"),
        (
            "3b767ff9b5261d71645e2ec49d87d298d955238d",
            "wrong",
            "revision",
        ),
        ("resut-engine", "mflux", "Engine-only"),
        ("resut-engine", "diffusers", "Engine-only"),
        (
            "on_recovery_failure = \"refuse\"",
            "on_recovery_failure = \"record\"\nstudy_sample_interval_ms = 250",
            "Engine-only",
        ),
    ] {
        fs::write(&case.suite, valid.replacen(from, to, 1)).unwrap();
        let (output, error) = case.run();
        assert_eq!(output.status.code(), Some(2), "{error}");
        assert!(
            error["detail"].as_str().unwrap().contains(detail),
            "{error}"
        );
    }
    assert!(case.log(0).is_empty() && case.log(1).is_empty());
}

#[test]
fn flux3_checks_geometry_and_preserves_unexpected_precision_components() {
    let case = Case::flux3("flux3_baseline", "flux3_candidate");
    let suite = fs::read_to_string(&case.suite).unwrap();
    fs::write(&case.suite, suite.replace("width = 512", "width = 513")).unwrap();
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(3), "{summary}");
    assert!(!case.log(0).contains("generate "));

    let case = Case::flux3("flux3_wrong_weights", "flux3_candidate");
    let (output, summary) = case.run();
    assert_eq!(output.status.code(), Some(1), "{summary}");
    let run = case.show(run_id(&summary));
    let failed = run["trials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|trial| trial["status"] == "settings_mismatch")
        .unwrap();
    assert_eq!(
        failed["effective_settings"]["precision"][3]["weights"],
        "bf16"
    );
}

#[test]
fn other_cpu_exclusions_follow_trials_through_reports_comparison_and_export() {
    let case = Case::new("v04", "v05_variable_image", false);
    let suite = fs::read_to_string(&case.suite).unwrap();
    fs::write(
        &case.suite,
        suite.replace(
            "[host_policy]",
            "[host_policy]\nmaximum_other_cpu_percent = 25.0",
        ),
    )
    .unwrap();
    let thresholds = fixture_thresholds(&case);
    fs::write(
        &thresholds,
        "thresholds_revision = 1\n[budgets.warm]\nmlx_peak_bytes = 0.05\n",
    )
    .unwrap();
    let (output, summary) = run_with_thresholds(&case, &thresholds);
    assert!(output.status.success(), "{summary}");
    let id = run_id(&summary);
    let run = case.show(id);
    assert_eq!(run["host_policy"]["maximum_other_cpu_percent"], 25.0);
    assert_eq!(run["finished_blocks"], 4);

    let db = rusqlite::Connection::open(case.temp.path().join("bench-data/store/index.sqlite3"))
        .unwrap();
    let trials = run["trials"].as_array().unwrap();
    let sample = |trial: &Value, value: Option<f64>| {
        let observation = value.map_or_else(
            || serde_json::json!({"status":"unavailable", "value":null, "reason":"injected CPU read failure"}),
            |value| serde_json::json!({"status":"measured", "value":value}),
        );
        assert_eq!(db.execute(
            "UPDATE trials SET record = json_set(record, '$.metrics.other_cpu_percent.observation', json(?1))
             WHERE run_id = ?2 AND trial_id = ?3",
            rusqlite::params![observation.to_string(), id, trial["trial_id"].as_u64().unwrap()],
        ).unwrap(), 1);
    };
    for trial in trials {
        assert_eq!(trial["metrics"]["other_cpu_percent"]["unit"], "percent");
        sample(trial, Some(25.0));
    }
    let report = || {
        let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
        assert!(output.status.success(), "{report}");
        assert_eq!(report["report_revision"], 2);
        report
    };
    let other_cpu = |doc: &Value, instance: &str, phase: &str| {
        doc["other_cpu"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["instance_id"] == instance && row["phase"] == phase)
            .unwrap()
            .clone()
    };
    let quiet = report();
    assert_eq!(quiet["counts"]["excluded_trials"], 0);
    assert_eq!(
        other_cpu(&quiet, "candidate", "warm")["highest_measured_percent"],
        25.0
    );
    let (output, comparable) = compare_with_thresholds(&case, id, &thresholds);
    assert!(output.status.success(), "{comparable}");
    assert_eq!(comparable["metrics"][0]["candidate_n"], 2);

    let disturbed = trials
        .iter()
        .find(|trial| trial["instance_id"] == "candidate" && trial["engine_phase"] == "warm")
        .unwrap();
    sample(disturbed, Some(140.0));
    let interrupted = report();
    assert_eq!(interrupted["counts"]["excluded_trials"], 1);
    assert_eq!(interrupted["counts"]["excluded_block_attempts"], 0);
    let warm_cpu = other_cpu(&interrupted, "candidate", "warm");
    assert_eq!(warm_cpu["above_limit"], 1);
    assert_eq!(warm_cpu["unavailable"], 0);
    assert_eq!(warm_cpu["highest_measured_percent"], 140.0);
    let html = case
        .cli()
        .args(["report", id, "--format", "html"])
        .output()
        .unwrap();
    assert!(html.status.success());
    let html = String::from_utf8(html.stdout).unwrap();
    assert!(html.contains("140.00") && html.contains("other CPU load exceeded the trial limit"));

    let (output, result) = compare_engine(&case, id, &["--descriptive"]);
    assert!(output.status.success(), "{result}");
    let warm = result["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["phase"] == "warm" && row["metric"] == "wall_time")
        .unwrap();
    assert_eq!(warm["candidate_n"], 1);
    assert!(warm["relative_delta"].is_null() && warm["ratio_interval"].is_null());
    assert!(warm["reason"].as_str().unwrap().contains("fewer than two"));
    assert_eq!(
        other_cpu(&result["candidate"], "candidate", "warm"),
        warm_cpu
    );

    for trial in trials
        .iter()
        .filter(|trial| trial["instance_id"] == "candidate")
    {
        sample(trial, Some(140.0));
    }
    sample(disturbed, None);
    let all_disturbed = report();
    let warm_cpu = other_cpu(&all_disturbed, "candidate", "warm");
    assert_eq!(warm_cpu["above_limit"], 1);
    assert_eq!(warm_cpu["unavailable"], 1);
    assert_eq!(warm_cpu["highest_measured_percent"], 140.0);
    assert_eq!(all_disturbed["counts"]["excluded_block_attempts"], 0);
    assert!(
        all_disturbed["comparability"]
            .to_string()
            .contains("out of position balance")
    );
    let (output, comparison) = compare_with_thresholds(&case, id, &thresholds);
    assert_eq!(output.status.code(), Some(10), "{comparison}");
    assert_eq!(comparison["verdict"], "inconclusive");
    assert_eq!(comparison["metrics"][0]["candidate_n"], 0);
    assert!(comparison["metrics"][0]["relative_delta"].is_null());
    assert_eq!(
        comparison["images"][0]["candidate"]["png_hashes"],
        serde_json::json!([])
    );

    let export = |selection: &[&str], destination: &str| {
        json_output(
            case.cli()
                .args(["export", id, "--format", "evidence-bundle"])
                .args(selection)
                .arg("--output")
                .arg(case.temp.path().join(destination)),
        )
    };
    let (output, exported) = export(&["--all-eligible"], "eligible");
    assert!(output.status.success(), "{exported}");
    let exported_ids: Vec<_> = exported["bundles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bundle| &bundle["trial_id"])
        .collect();
    let clean_ids: Vec<_> = trials
        .iter()
        .filter(|trial| trial["instance_id"] == "baseline" && trial["output"].is_object())
        .map(|trial| &trial["trial_id"])
        .collect();
    assert_eq!(exported_ids, clean_ids);
    for (trial, reason, destination) in [
        (
            disturbed,
            "other CPU load measurement unavailable",
            "unavailable",
        ),
        (
            trials
                .iter()
                .find(|trial| {
                    trial["instance_id"] == "candidate" && trial["engine_phase"] == "model_cold"
                })
                .unwrap(),
            "other CPU load exceeded the trial limit",
            "busy",
        ),
    ] {
        let (output, refusal) = export(&["--trial", &trial["trial_id"].to_string()], destination);
        assert_eq!(output.status.code(), Some(3), "{refusal}");
        assert_eq!(refusal["detail"], reason);
        assert!(!case.temp.path().join(destination).exists());
    }
}

#[test]
fn unset_other_cpu_limit_records_without_excluding_trials() {
    let case = Case::new("v04", "v05", false);
    let (output, summary) = case.run();
    assert!(output.status.success(), "{summary}");
    let id = run_id(&summary);
    let run = case.show(id);
    assert!(
        run["host_policy"]
            .get("maximum_other_cpu_percent")
            .is_none()
    );
    let db = rusqlite::Connection::open(case.temp.path().join("bench-data/store/index.sqlite3"))
        .unwrap();
    assert_eq!(db.execute(
        "UPDATE trials SET record = json_set(record, '$.metrics.other_cpu_percent.observation', json(?1))
         WHERE run_id = ?2",
        [r#"{"status":"measured","value":900}"#, id],
    ).unwrap(), 12);
    let (output, comparison) = compare_engine(&case, id, &["--descriptive"]);
    assert!(output.status.success(), "{comparison}");
    for side in ["baseline", "candidate"] {
        for phase in comparison[side]["other_cpu"].as_array().unwrap() {
            assert_eq!(phase["above_limit"], 0);
            assert_eq!(phase["unavailable"], 0);
            assert_eq!(phase["highest_measured_percent"], 900.0);
        }
    }
    assert!(
        comparison["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|metric| metric["baseline_n"] == 2 && metric["candidate_n"] == 2)
    );
}

#[test]
fn swift_resources_and_cross_version_comparisons() {
    let case = Case::new("v05", "v07", false);
    let (output, first) = case.run();
    assert!(output.status.success(), "{first}");
    let id = run_id(&first);
    let before = case.show(id);
    let kernel = case
        .temp
        .path()
        .join("engines/candidate/Resut_ResutMetal.bundle/Resources/payload");
    fs::write(&kernel, "changed kernel").unwrap();
    let (output, second) = case.run();
    assert!(output.status.success(), "{second}");
    let other = run_id(&second);
    let after = case.show(other);
    assert_ne!(
        before["providers"][1]["build_id"],
        after["providers"][1]["build_id"]
    );
    assert_eq!(
        before["providers"][1]["daemon_sha256"],
        after["providers"][1]["daemon_sha256"]
    );
    for (output, comparison) in [
        compare_engine(&case, id, &["--descriptive"]),
        json_output(case.cli().args([
            "compare",
            "--baseline",
            id,
            "--candidate",
            other,
            "--baseline-instance",
            "baseline",
            "--candidate-instance",
            "candidate",
            "--descriptive",
        ])),
    ] {
        assert!(output.status.success(), "{comparison}");
        assert_eq!(comparison["candidate"]["engine"]["version"], "0.7.1");
        assert!(
            comparison["process_memory_note"]
                .as_str()
                .unwrap()
                .contains("MPSGraph")
        );
        for row in comparison["metrics"].as_array().unwrap() {
            if row["metric"] == "wall_time" {
                assert!(row["relative_delta"].is_number(), "{row}");
            } else {
                assert!(
                    row["relative_delta"].is_null() && row["ratio_interval"].is_null(),
                    "{row}"
                );
                assert!(row["reason"].as_str().unwrap().contains("MPSGraph"));
            }
        }
    }
    fs::remove_file(kernel).unwrap();
    let (output, error) = case.run();
    assert!(
        !output.status.success()
            && error["detail"]
                .as_str()
                .unwrap()
                .contains("empty Engine bundle"),
        "{error}"
    );
}

#[test]
fn swift_staged_jobs_keep_limits_and_withhold_allocator_verdicts() {
    for case in [
        Case::flux3("flux3_v06", "flux3_v07"),
        Case::qwen("qwen_ok", "qwen_v07"),
    ] {
        let thresholds = fixture_thresholds(&case);
        fs::write(&thresholds, "thresholds_revision = 1\n[budgets.first_job]\nmlx_peak_bytes = 0.05\n[budgets.follow_up_job]\nmlx_peak_bytes = 0.05\n").unwrap();
        let (output, summary) = run_with_thresholds(&case, &thresholds);
        assert!(output.status.success(), "{summary}");
        let id = run_id(&summary);
        let (output, report) = json_output(case.cli().args(["report", id, "--format", "json"]));
        assert!(output.status.success(), "{report}");
        assert!(
            report["comparability"]
                .to_string()
                .contains("Arithmetic may differ")
        );
        assert!(report.to_string().contains("apple_metal_mpsgraph"));
        let (output, comparison) = compare_with_thresholds(&case, id, &thresholds);
        assert_eq!(output.status.code(), Some(10), "{comparison}");
        assert_eq!(
            comparison["candidate"]["engine"]["optimizations"]["accelerated_fp32_products"],
            true
        );
        let rows = comparison["metrics"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(row["relative_budget"], 0.05);
            assert_eq!(row["verdict"], "inconclusive");
            assert!(row["ratio_interval"].is_null());
        }
    }
}
