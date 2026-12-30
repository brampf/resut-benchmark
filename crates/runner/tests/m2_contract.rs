use resut_bench::{record::RunRecord, suite::Suite};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::{fs::PermissionsExt, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

const BENCH: &str = env!("CARGO_BIN_EXE_resut-bench");
const SUITE: &str = include_str!("../../../schemas/benchmark/v1/fixtures/suite.toml");
const SUITE_SHA: &str = "1646a89b88cc743ad95eb206d78d25f3a315e14704bc8daeb64bfc0a461e19b1";
const RUN: &str = include_str!("../../../schemas/benchmark/v2/fixtures/run.json");
const SUITE_SCHEMA: &str = include_str!("../../../schemas/benchmark/v1/suite.schema.json");
const RUN_SCHEMA: &str = include_str!("../../../schemas/benchmark/v2/run.schema.json");
const CURRENT_RUN_SCHEMA: &str = include_str!("../../../schemas/benchmark/v7/run.schema.json");

struct Case {
    dir: tempfile::TempDir,
}

impl Case {
    fn new() -> Self {
        let target = Path::new(BENCH).parent().unwrap();
        Self {
            dir: tempfile::Builder::new()
                .prefix("m2-")
                .tempdir_in(target)
                .unwrap(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn cmd(&self) -> Command {
        self.cmd_at(Path::new(BENCH))
    }

    fn cmd_at(&self, bench: &Path) -> Command {
        let mut cmd = Command::new(bench);
        cmd.env("RESUT_BENCH_DATA_ROOT", self.path("data"))
            .env_remove("RESUT_BENCH_OBJECT_LIMIT_BYTES");
        cmd
    }

    fn write(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        fs::write(&path, data).unwrap();
        path
    }

    fn runnable(&self, a: Value, b: Value, executable: &Path) -> (PathBuf, String) {
        let a = self.write("baseline.json", a.to_string());
        let b = self.write("candidate.json", b.to_string());
        let suite = SUITE
            .replace("/example/mock-provider", executable.to_str().unwrap())
            .replace("/example/baseline.json", a.to_str().unwrap())
            .replace("/example/candidate.json", b.to_str().unwrap());
        (self.write("suite.toml", &suite), suite)
    }

    fn mock() -> PathBuf {
        let path = Path::new(BENCH).with_file_name("mock-provider");
        assert!(
            path.is_file(),
            "build both workspace binaries before running this test alone: {path:?}"
        );
        path
    }

    fn list(&self) -> Value {
        document(self.cmd().args(["runs", "list"]).output().unwrap(), 0)
    }

    fn show(&self, id: &str) -> Value {
        document(self.cmd().args(["runs", "show", id]).output().unwrap(), 0)
    }

    fn object(&self, sha: &str) -> PathBuf {
        self.path("data/store/objects").join(sha)
    }

    fn only_run(&self) -> (String, Value) {
        let list = self.list();
        let runs = list["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 1);
        let id = string(&runs[0], "run_id").to_owned();
        let run = self.show(&id);
        (id, run)
    }
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap()
}

fn document(output: Output, code: i32) -> Value {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    serde_json::from_slice(&output.stdout).expect("one structured JSON document")
}

fn validator(schema: &str) -> jsonschema::Validator {
    jsonschema::validator_for(&serde_json::from_str(schema).unwrap()).unwrap()
}

#[test]
fn published_schemas_match_types_and_validate_fixtures() {
    assert_eq!(
        serde_json::from_str::<Value>(SUITE_SCHEMA).unwrap(),
        json!(schemars::schema_for!(Suite))
    );
    assert_eq!(
        serde_json::from_str::<Value>(CURRENT_RUN_SCHEMA).unwrap(),
        json!(schemars::schema_for!(RunRecord))
    );
    let suite = json!(toml::from_str::<toml::Value>(SUITE).unwrap());
    validator(SUITE_SCHEMA).validate(&suite).unwrap();
    let configured = include_str!("../../../schemas/benchmark/v1/fixtures/m3-host-suite.toml");
    let configured = json!(toml::from_str::<toml::Value>(configured).unwrap());
    validator(SUITE_SCHEMA).validate(&configured).unwrap();

    let run: Value = serde_json::from_str(RUN).unwrap();
    validator(RUN_SCHEMA).validate(&run).unwrap();
    let _: RunRecord = serde_json::from_value(run).unwrap();

    let mut invalid = suite;
    invalid["providers"][0]["settings"]["extra"] = json!(true);
    assert!(!validator(SUITE_SCHEMA).is_valid(&invalid));
}

#[test]
fn validates_other_cpu_limit_range() {
    let case = Case::new();
    for (limit, code) in [
        ("0", 0),
        ("25.5", 0),
        ("10000", 0),
        ("-1", 2),
        ("10001", 2),
        ("nan", 2),
        ("inf", 2),
    ] {
        let source = SUITE.replace(
            "[host_policy]",
            &format!("[host_policy]\nmaximum_other_cpu_percent = {limit}"),
        );
        let path = case.write("cpu-limit.toml", &source);
        document(
            case.cmd()
                .args(["validate", "--suite"])
                .arg(path)
                .output()
                .unwrap(),
            code,
        );
    }
}

#[test]
fn validates_exact_bytes_and_closed_toml() {
    let case = Case::new();
    let validate = |name, text: &str, sha: Option<&str>, code| {
        let path = case.write(name, text);
        let mut cmd = case.cmd();
        cmd.args(["validate", "--suite"]).arg(path);
        if let Some(sha) = sha {
            cmd.args(["--sha256", sha]);
        }
        document(cmd.output().unwrap(), code)
    };
    let valid = validate("valid.toml", SUITE, Some(SUITE_SHA), 0);
    assert_eq!(valid["suite_sha256"], SUITE_SHA);
    let unknown = SUITE.replace(
        "mode = \"resident\"",
        "mode = \"resident\"\nunexpected = true",
    );
    let wrong = SUITE.replace("width = 512", "width = \"512\"");
    let duplicate = SUITE.replace("id = \"candidate\"", "id = \"baseline\"");
    let unsupported = SUITE.replace("suite_revision = 1", "suite_revision = 2");
    let bad_rounds = SUITE.replace("rounds = 2", "rounds = 3");
    for (name, invalid) in [
        ("unknown", unknown),
        ("wrong", wrong),
        ("duplicate", duplicate),
        ("rounds", bad_rounds),
    ] {
        assert_eq!(validate(name, &invalid, None, 2)["status"], "invalid_suite");
    }
    assert_eq!(
        validate("revision", &unsupported, None, 2)["status"],
        "unsupported_suite_revision"
    );
    assert_eq!(
        validate("digest", &format!("{SUITE}\n"), Some(SUITE_SHA), 1)["status"],
        "digest_mismatch"
    );
    assert!(!case.path("data").exists());
}

#[test]
fn cyclic_schedule_balances_two_and_three_instances_and_reproduces_seeds() {
    let case = Case::new();
    let three = format!(
        "{}\n[[providers]]\nid = \"third\"\nadapter = \"mock\"\nexecutable = \"/example/mock-provider\"\n",
        SUITE.replace("rounds = 2\n", "")
    );
    for (source, expected) in [
        (
            SUITE,
            vec!["baseline", "candidate", "candidate", "baseline"],
        ),
        (
            &three,
            vec![
                "baseline",
                "candidate",
                "third",
                "candidate",
                "third",
                "baseline",
                "third",
                "baseline",
                "candidate",
            ],
        ),
    ] {
        let path = case.write("schedule.toml", source);
        let validate = || {
            document(
                case.cmd()
                    .args(["validate", "--suite"])
                    .arg(&path)
                    .output()
                    .unwrap(),
                0,
            )
        };
        let first = validate();
        assert_eq!(first, validate());
        let blocks = first["schedule"].as_array().unwrap();
        assert_eq!(
            blocks
                .iter()
                .map(|block| string(block, "instance_id"))
                .collect::<Vec<_>>(),
            expected
        );
        let n = if expected.len() == 4 { 2 } else { 3 };
        for position in 0..n {
            let ids: BTreeSet<_> = blocks
                .iter()
                .skip(position)
                .step_by(n)
                .map(|block| string(block, "instance_id"))
                .collect();
            assert_eq!(ids.len(), n);
        }
        for block in blocks {
            assert!(
                block["trials"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|trial| trial["seed"] == 42)
            );
        }
    }
    let defaults = SUITE
        .replace("warmups = 1\n", "")
        .replace("repetitions = 1\n", "");
    let path = case.write("defaults.toml", defaults);
    let result = document(
        case.cmd()
            .args(["validate", "--suite"])
            .arg(path)
            .output()
            .unwrap(),
        0,
    );
    let blocks = result["schedule"].as_array().unwrap();
    for block in blocks {
        let trials = block["trials"].as_array().unwrap();
        assert_eq!(
            trials
                .iter()
                .filter(|trial| trial["kind"] == "warmup")
                .count(),
            1
        );
        assert_eq!(
            trials
                .iter()
                .filter(|trial| trial["kind"] == "measured")
                .count(),
            5
        );
    }
}

#[test]
fn runs_from_read_only_install_and_keeps_build_identity_and_objects() {
    let case = Case::new();
    let install = case.path("install");
    fs::create_dir(&install).unwrap();
    let runner = install.join("resut-bench");
    let mock = install.join("mock-provider");
    fs::copy(BENCH, &runner).unwrap();
    fs::copy(Case::mock(), &mock).unwrap();
    for path in [&runner, &mock, &install] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
    }
    // Restore directory permissions on panic as well, so TempDir can clean up.
    struct ReadOnlyInstall(PathBuf);
    impl Drop for ReadOnlyInstall {
        fn drop(&mut self) {
            fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    let _reset = ReadOnlyInstall(install.clone());
    if unsafe { libc::geteuid() } != 0 {
        assert!(fs::write(install.join("must-not-exist"), b"").is_err());
    }
    let (suite, bytes) = case.runnable(
        json!({"build_id":"build-aaa", "stderr":"sample diagnostic"}),
        json!({"build_id":"build-bbb"}),
        &mock,
    );
    assert_eq!(
        document(
            case.cmd_at(&runner)
                .args(["probe", "--provider", "mock"])
                .output()
                .unwrap(),
            0
        )["status"],
        "ok"
    );
    let result = document(
        case.cmd_at(&runner)
            .args(["run", "--suite"])
            .arg(suite)
            .output()
            .unwrap(),
        0,
    );
    let id = string(&result, "run_id");
    let show = case.show(id);
    validator(CURRENT_RUN_SCHEMA).validate(&show).unwrap();
    assert_eq!(show["status"], "complete");
    assert_eq!(show["finished_blocks"], 4);
    assert_eq!(show["block_results"].as_array().unwrap().len(), 4);
    let suite_ref = &show["suite"];
    assert_eq!(
        fs::read(case.object(string(suite_ref, "sha256"))).unwrap(),
        bytes.as_bytes()
    );
    let trials = show["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 10);
    assert_eq!(case.list()["runs"][0]["trial_count"], 10);
    assert_eq!(
        trials
            .iter()
            .filter(|trial| trial["kind"] == "cold")
            .count(),
        2
    );
    assert_eq!(
        trials
            .iter()
            .filter(|trial| trial["warmup_excluded"] == true)
            .count(),
        4
    );
    assert_eq!(
        trials
            .iter()
            .filter(|trial| trial["kind"] == "measured")
            .count(),
        4
    );
    for trial in trials {
        let id = string(trial, "instance_id");
        let expected = if id == "baseline" {
            "build-aaa"
        } else {
            "build-bbb"
        };
        assert_eq!(trial["provider_build_id"], expected);
        assert_eq!(trial["provenance"]["provider"]["build_id"], expected);
        assert_eq!(trial["provenance"]["suite_sha256"], suite_ref["sha256"]);
        assert_eq!(trial["requested_settings"], trial["effective_settings"]);
        assert!(trial["provider_job_id"].is_null());
        let output = case.object(string(&trial["output"], "sha256"));
        assert_eq!(fs::read(output).unwrap(), b"resut benchmark mock\n");
    }
    let stderr = case.object(string(&trials[0]["stderr"], "sha256"));
    assert!(
        fs::read_to_string(stderr)
            .unwrap()
            .contains("sample diagnostic")
    );
    assert_eq!(install.read_dir().unwrap().count(), 2);
    assert_eq!(case.path("data/scratch").read_dir().unwrap().count(), 0);

    fs::write(case.object(string(suite_ref, "sha256")), b"tampered suite").unwrap();
    assert_eq!(
        document(case.cmd().args(["runs", "show", id]).output().unwrap(), 1)["status"],
        "integrity_failed"
    );
}

#[test]
fn records_all_effective_settings_mismatches() {
    let case = Case::new();
    let (suite, _) = case.runnable(
        json!({"build_id":"different", "effective_overrides":{"width":128, "scheduler":"alternate", "rng":"synthetic"}}),
        json!({}), &Case::mock(),
    );
    let result = document(
        case.cmd()
            .args(["run", "--suite"])
            .arg(suite)
            .output()
            .unwrap(),
        1,
    );
    assert_eq!(result["status"], "failed");
    assert_eq!(result["failure"]["status"], "settings_mismatch");
    let (_, show) = case.only_run();
    let trial = &show["trials"][0];
    assert_eq!(trial["effective_settings"]["width"], 128);
    assert_eq!(trial["requested_settings"]["width"], 512);
    assert_eq!(
        trial["setting_mismatches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|mismatch| string(mismatch, "key"))
            .collect::<Vec<_>>(),
        ["rng", "scheduler", "width"]
    );
    validator(CURRENT_RUN_SCHEMA).validate(&show).unwrap();
}

#[test]
fn sigkill_drains_owned_tree_and_resume_preserves_finished_trials() {
    let case = Case::new();
    let ready = case.path("tree.json");
    let (suite, text) = case.runnable(
        json!({"build_id":"first"}),
        json!({"build_id":"second", "fault":{"phase":"generate","kind":"hang"}, "tree":true,
            "ready_file":ready, "hang_seed":43, "hang_once_marker":case.path("hung-once")}),
        &Case::mock(),
    );
    let text = text.replace("seeds = [42]", "seeds = [42, 43]").replace(
        "[workload]",
        "[deadlines_ms]\ngenerate = 10000\n\n[workload]",
    );
    fs::write(&suite, &text).unwrap();
    let mut runner = OwnedChild(
        case.cmd()
            .args(["run", "--suite"])
            .arg(&suite)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    eventually(|| {
        assert!(
            runner.0.try_wait().unwrap().is_none(),
            "runner exited before provider hang"
        );
        ready.is_file()
    });
    let pids: [libc::pid_t; 3] = serde_json::from_slice(&fs::read(ready).unwrap()).unwrap();
    assert!(pids.into_iter().all(exists));
    let (id, before) = case.only_run();
    assert_eq!(before["status"], "in_progress");
    assert_eq!(before["finished_blocks"], 1);
    let before_trials = before["trials"].as_array().unwrap();
    assert_eq!(before_trials.len(), 6);
    let active = &before["block_results"][1];
    assert_eq!(active["status"], "in_progress");
    assert_eq!(active["started_trials"], 3);
    assert_eq!(active["trial_count"], 5);
    let second = document(
        case.cmd()
            .args(["run", "--suite"])
            .arg(&suite)
            .output()
            .unwrap(),
        5,
    );
    assert_eq!(second["status"], "busy");
    assert_eq!(case.list()["runs"].as_array().unwrap().len(), 1);
    kill_and_wait_for_provider_cleanup(&case, &mut runner, pids);
    let stopped = case.show(&id);
    assert_eq!(stopped["block_results"][1]["status"], "interrupted");
    assert_eq!(stopped["trials"], before["trials"]);
    fs::remove_file(suite).unwrap();
    let resumed = document(case.cmd().args(["resume", &id]).output().unwrap(), 0);
    assert_eq!(resumed["status"], "complete");
    let after = case.show(&id);
    assert_eq!(after["schedule"], before["schedule"]);
    assert_eq!(after["block_results"][0], before["block_results"][0]);
    let interrupted = &after["block_results"][1];
    assert_eq!(interrupted["block_index"], 1);
    assert_eq!(interrupted["attempt"], 1);
    assert_eq!(interrupted["status"], "interrupted");
    assert_eq!(interrupted["excluded_from_statistics"], true);
    assert_eq!(interrupted["started_trials"], active["started_trials"]);
    assert_eq!(interrupted["first_trial_id"], active["first_trial_id"]);

    let completed = &after["block_results"][2];
    assert_eq!(completed["block_index"], 1);
    assert_eq!(completed["attempt"], 2);
    assert_eq!(completed["status"], "complete");
    assert_eq!(completed["excluded_from_statistics"], false);
    assert_eq!(completed["trial_count"], 5);
    assert_eq!(completed["started_trials"], 5);

    let trials = after["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 20);
    assert_eq!(&trials[..before_trials.len()], before_trials);
    let retry = &trials[before_trials.len()..before_trials.len() + 5];
    assert_eq!(
        retry
            .iter()
            .map(|trial| string(trial, "kind"))
            .collect::<Vec<_>>(),
        ["cold", "warmup", "warmup", "measured", "measured"],
    );
    let first = completed["first_trial_id"].as_u64().unwrap();
    assert_eq!(first, 19, "fresh IDs follow all originally planned IDs");
    for (index, trial) in retry.iter().enumerate() {
        assert_eq!(trial["block_attempt"], completed["attempt"]);
        assert_eq!(trial["block_trial_index"], index);
        assert_eq!(trial["trial_id"], first + index as u64);
        assert_eq!(trial["status"], "ok");
        assert_eq!(trial["warmup_excluded"], matches!(index, 1 | 2));
    }
    let ids: BTreeSet<_> = trials
        .iter()
        .map(|trial| trial["trial_id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), trials.len());
    assert!((7..=9).all(|abandoned| !ids.contains(&abandoned)));
    validator(CURRENT_RUN_SCHEMA).validate(&after).unwrap();
    assert_eq!(case.path("data/scratch").read_dir().unwrap().count(), 0);
    assert_eq!(
        document(case.cmd().args(["resume", &id]).output().unwrap(), 0)["status"],
        "complete"
    );
    assert_eq!(case.show(&id), after);
}

#[test]
fn per_invocation_resume_skips_committed_trials_in_the_same_attempt() {
    let case = Case::new();
    let ready = case.path("tree.json");
    let (suite, text) = case.runnable(
        json!({"fault":{"phase":"generate","kind":"hang"}, "tree":true,
            "ready_file":ready, "hang_seed":43, "hang_once_marker":case.path("hung-once")}),
        json!({}),
        &Case::mock(),
    );
    let text = text
        .replace("seeds = [42]", "seeds = [42, 43]")
        .replace("warmups = 1", "warmups = 0")
        .replace(
            "[workload]",
            "[deadlines_ms]\ngenerate = 10000\n\n[workload]",
        );
    fs::write(&suite, text).unwrap();
    let mut runner = OwnedChild(
        case.cmd()
            .args(["run", "--suite"])
            .arg(&suite)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    eventually(|| {
        assert!(runner.0.try_wait().unwrap().is_none());
        ready.is_file()
    });
    let pids = serde_json::from_slice(&fs::read(ready).unwrap()).unwrap();
    let (id, before) = case.only_run();
    assert_eq!(before["trials"].as_array().unwrap().len(), 1);
    kill_and_wait_for_provider_cleanup(&case, &mut runner, pids);
    assert_eq!(
        document(case.cmd().args(["resume", &id]).output().unwrap(), 0)["status"],
        "complete"
    );
    let after = case.show(&id);
    assert_eq!(after["trials"][0], before["trials"][0]);
    assert_eq!(after["trials"][1]["trial_id"], 2);
    assert_eq!(after["trials"][1]["block_attempt"], 1);
    assert_eq!(after["block_results"].as_array().unwrap().len(), 4);
    assert_eq!(after["block_results"][0]["attempt"], 1);
    assert_eq!(after["block_results"][0]["status"], "complete");
    assert_eq!(after["block_results"][0]["excluded_from_statistics"], false);
}

fn kill_and_wait_for_provider_cleanup(
    case: &Case,
    runner: &mut OwnedChild,
    pids: [libc::pid_t; 3],
) {
    runner.0.kill().unwrap();
    assert_eq!(runner.0.wait().unwrap().signal(), Some(libc::SIGKILL));

    // The worker still owns the provider and lock after the CLI dies.
    // Wait for that lock so no new provider runs before termination is verified.
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(case.path("data/runner.lock"))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::WouldBlock) => {
                assert!(
                    Instant::now() < deadline,
                    "cleanup worker did not release its lock"
                );
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("checking cleanup lock: {error}"),
        }
    }
    assert!(
        pids.into_iter().all(|pid| !exists(pid)),
        "provider survived lock release"
    );
    drop(lock);
}

#[test]
fn refuses_resume_after_suite_provider_or_environment_changes() {
    let case = Case::new();
    let mock = case.path("mock-copy");
    fs::copy(Case::mock(), &mock).unwrap();
    let (suite, bytes) = case.runnable(json!({}), json!({}), &mock);
    // Keep an incomplete record without altering provider settings.
    let output = case
        .cmd()
        .args(["run", "--suite"])
        .arg(&suite)
        .env("RESUT_BENCH_OBJECT_LIMIT_BYTES", bytes.len().to_string())
        .output()
        .unwrap();
    assert_eq!(document(output, 1)["status"], "disk_full");
    let (id, before) = case.only_run();
    let original_binary = fs::read(&mock).unwrap();
    fs::write(&suite, format!("{bytes}\n")).unwrap();
    let changed = document(
        case.cmd()
            .args(["resume", &id, "--suite"])
            .arg(&suite)
            .output()
            .unwrap(),
        6,
    );
    assert_eq!(changed["status"], "incompatible_resume");
    assert!(string(&changed, "detail").contains("suite SHA-256"));
    let changed = document(case.cmd().args(["resume", &id]).output().unwrap(), 6);
    assert!(string(&changed, "detail").contains("suite SHA-256"));

    fs::write(&suite, bytes).unwrap();

    fs::write(&mock, b"changed provider: must never be launched").unwrap();
    let changed = document(case.cmd().args(["resume", &id]).output().unwrap(), 6);
    assert!(string(&changed, "detail").contains("executable or scenario digest"));
    assert_eq!(before, case.show(&id));
    fs::write(&mock, original_binary).unwrap();

    let db = Connection::open(case.path("data/store/index.sqlite3")).unwrap();
    db.execute("UPDATE runs SET metadata = json_set(metadata, '$.environment.os_build', 'different') WHERE id = ?1", [&id]).unwrap();
    let changed = document(case.cmd().args(["resume", &id]).output().unwrap(), 6);
    assert!(string(&changed, "detail").contains("environment identity"));
    assert_eq!(case.show(&id)["trials"], before["trials"]);
}

#[test]
fn quota_refuses_partial_trial_and_recovery_only_removes_unreferenced_objects() {
    let case = Case::new();
    let (suite, bytes) = case.runnable(
        json!({"stderr":"diagnostics push the trial past its quota"}),
        json!({}),
        &Case::mock(),
    );
    let cap = bytes.len() + b"resut benchmark mock\n".len();
    let out = case
        .cmd()
        .args(["run", "--suite"])
        .arg(&suite)
        .env("RESUT_BENCH_OBJECT_LIMIT_BYTES", cap.to_string())
        .output()
        .unwrap();
    assert_eq!(document(out, 1)["status"], "disk_full");
    let (id, before) = case.only_run();
    assert_eq!(before["trials"], json!([]));
    let objects = case.path("data/store/objects");
    assert_eq!(
        objects.read_dir().unwrap().count(),
        2,
        "one orphan output was renamed before stderr refused"
    );
    let export = case.path("data/exports/do-not-remove.json");
    fs::create_dir_all(export.parent().unwrap()).unwrap();
    fs::write(&export, b"user export").unwrap();
    let orphan = objects.join("0".repeat(64));
    fs::write(&orphan, b"unreferenced").unwrap();
    assert_eq!(
        document(case.cmd().args(["resume", &id]).output().unwrap(), 0)["status"],
        "complete"
    );
    assert!(!orphan.exists());
    assert_eq!(fs::read(export).unwrap(), b"user export");
    let show = case.show(&id);
    assert_eq!(show["suite"], before["suite"]);
    assert_eq!(show["trials"].as_array().unwrap().len(), 10);
}

#[test]
fn unknown_store_revisions_are_inspected_read_only() {
    for revision in [0, 1, 2, 99] {
        let case = Case::new();
        let index = case.path("data/store/index.sqlite3");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        let db = Connection::open(&index).unwrap();
        db.execute("CREATE TABLE unrelated (value TEXT)", [])
            .unwrap();
        db.execute("INSERT INTO unrelated VALUES (?1)", params!["untouched"])
            .unwrap();
        db.pragma_update(None, "user_version", revision).unwrap();
        drop(db);
        let bytes = fs::read(&index).unwrap();
        let suite = case.write("suite.toml", SUITE);
        for output in [
            case.cmd().args(["runs", "list"]).output().unwrap(),
            case.cmd().args(["runs", "show", "any"]).output().unwrap(),
            case.cmd()
                .args(["run", "--suite"])
                .arg(&suite)
                .output()
                .unwrap(),
            case.cmd().args(["resume", "any"]).output().unwrap(),
        ] {
            assert_eq!(document(output, 1)["status"], "unsupported_store_revision");
        }
        assert_eq!(fs::read(index).unwrap(), bytes);
        assert!(!case.path("data/runner.lock").exists());
        assert!(!case.path("data/scratch").exists());
    }
}

fn exists(pid: libc::pid_t) -> bool {
    assert!(pid > 1);
    // SAFETY: signal zero checks existence and sends no signal.
    unsafe {
        libc::kill(pid, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    }
}

fn eventually(mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(8);
    while !ready() {
        assert!(Instant::now() < until, "timed out waiting for subprocess");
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
