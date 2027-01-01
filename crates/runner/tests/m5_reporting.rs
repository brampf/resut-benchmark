use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, UNIX_EPOCH},
};

const BENCH: &str = env!("CARGO_BIN_EXE_resut-bench");
const SUITE: &str = include_str!("../../../schemas/benchmark/v1/fixtures/suite.toml");
const THRESHOLDS: &str = r#"
thresholds_revision = 1
[budgets.per_invocation]
wall_time = 0.05
process_rss = 0.05
"#;
const PROMPT: &str = "A fern </pre><img src=\"https://example.invalid/leak\">";

struct MockRuns {
    temp: tempfile::TempDir,
    suite: PathBuf,
    thresholds: PathBuf,
}

impl MockRuns {
    fn new() -> Self {
        let target = Path::new(BENCH).parent().unwrap();
        let temp = tempfile::Builder::new()
            .prefix("m5-")
            .tempdir_in(target)
            .unwrap();
        let root = temp.path();
        let baseline = root.join("baseline.json");
        let candidate = root.join("candidate.json");
        fs::write(
            &baseline,
            json!({"build_id":"mock-A", "memory_growth_kib":1000}).to_string(),
        )
        .unwrap();
        fs::write(
            &candidate,
            json!({"build_id":"mock-B", "memory_growth_kib":1000,
            "speed_factor": 1.0 / 1.2, "memory_factor": 0.8})
            .to_string(),
        )
        .unwrap();
        let suite = root.join("suite.toml");
        let mock = target.join("mock-provider");
        assert!(
            mock.is_file(),
            "build both workspace binaries before running this test: {mock:?}"
        );
        fs::write(
            &suite,
            SUITE
                .replace("/example/mock-provider", mock.to_str().unwrap())
                .replace("/example/baseline.json", baseline.to_str().unwrap())
                .replace("/example/candidate.json", candidate.to_str().unwrap())
                .replace("mode = \"resident\"", "mode = \"per_invocation\"")
                .replace("repetitions = 1", "repetitions = 2")
                .replace("512", "16")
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
                    "\"A fern beside a tide pool\"",
                    &serde_json::to_string(PROMPT).unwrap(),
                ),
        )
        .unwrap();
        let thresholds = root.join("thresholds.toml");
        fs::write(&thresholds, THRESHOLDS).unwrap();
        Self {
            temp,
            suite,
            thresholds,
        }
    }

    fn cli(&self) -> Command {
        let mut cmd = Command::new(BENCH);
        cmd.env("RESUT_BENCH_DATA_ROOT", self.temp.path().join("data"))
            .env_remove("RESUT_BENCH_REAL")
            .env_remove("RESUT_BENCH_OBJECT_LIMIT_BYTES");
        cmd
    }

    fn index(&self) -> PathBuf {
        self.temp.path().join("data/store/index.sqlite3")
    }

    fn run(&self, suite: &Path) -> String {
        let summary = document(
            self.cli()
                .arg("run")
                .arg("--suite")
                .arg(suite)
                .arg("--thresholds")
                .arg(&self.thresholds)
                .output()
                .unwrap(),
            0,
        );
        assert_eq!(summary["status"], "complete");
        summary["run_id"].as_str().unwrap().into()
    }

    fn within(&self, id: &str, thresholds: &Path) -> Output {
        self.cli()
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
            .arg(thresholds)
            .output()
            .unwrap()
    }

    fn across(&self, baseline: &str, candidate: &str, allow: bool) -> Output {
        let mut command = self.cli();
        command
            .args([
                "compare",
                "--baseline",
                baseline,
                "--candidate",
                candidate,
                "--thresholds",
            ])
            .arg(&self.thresholds);
        if allow {
            command.arg("--allow-incompatible");
        }
        command.output().unwrap()
    }

    fn update_metadata(&self, id: &str, edit: impl FnOnce(&mut Value)) {
        let db = Connection::open(self.index()).unwrap();
        let raw: String = db
            .query_row("SELECT metadata FROM runs WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .unwrap();
        let mut metadata: Value = serde_json::from_str(&raw).unwrap();
        edit(&mut metadata);
        db.execute(
            "UPDATE runs SET metadata = ?1 WHERE id = ?2",
            params![metadata.to_string(), id],
        )
        .unwrap();
    }

    // Only tests modify this disposable store. Normalize measured values from
    // external mock runs so the bootstrap goldens are independent of host jitter.
    fn normalize(&self, id: &str, a: &[u64], b: &[u64], memory_b: u64) {
        let db = Connection::open(self.index()).unwrap();
        let mut statement = db
            .prepare("SELECT trial_id, record FROM trials WHERE run_id = ?1 ORDER BY trial_id")
            .unwrap();
        let rows: Vec<(u32, String)> = statement
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let mut counts = [0; 2];
        for (trial_id, raw) in rows {
            let mut trial: Value = serde_json::from_str(&raw).unwrap();
            if trial["kind"] != "measured" {
                continue;
            }
            let candidate = trial["instance_id"] == "candidate";
            let side = usize::from(candidate);
            let wall = if candidate { b } else { a };
            let observation = wall.get(counts[side]).map_or_else(
                || json!({"status":"unavailable", "value":null, "reason":"fixture clock withheld"}),
                |value| json!({"status":"measured", "value":value}),
            );
            counts[side] += 1;
            trial["metrics"]["wall_time"]["observation"] = observation;
            trial["metrics"]["memory"]["rss"]["observation"] =
                json!({"status":"measured", "value": if candidate {memory_b} else {1_000}});
            db.execute(
                "UPDATE trials SET record = ?1 WHERE run_id = ?2 AND trial_id = ?3",
                params![trial.to_string(), id, trial_id],
            )
            .unwrap();
        }
        assert_eq!(
            counts,
            [4, 4],
            "fixture should retain the two measured slots per block"
        );
    }
}

fn document(output: Output, exit: i32) -> Value {
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn metric<'a>(comparison: &'a Value, name: &str) -> &'a Value {
    comparison["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["metric"] == name)
        .unwrap()
}

#[test]
fn golden_verdicts_and_exit_statuses_on_deterministic_mock_measurements() {
    let mock = MockRuns::new();
    let id = mock.run(&mock.suite);
    let unchanged = [1000; 4];
    mock.normalize(&id, &unchanged, &[1200; 4], 800);
    let regression = document(mock.within(&id, &mock.thresholds), 9);
    assert_eq!(regression["verdict"], "regressed");
    assert_eq!(regression["kind"], "within_run");
    assert_eq!(
        regression["candidate"]["identity"]["recorded"]["build_id"],
        "mock-B"
    );
    assert_eq!(regression["bootstrap"]["seed"], 20261207);
    assert_eq!(regression["bootstrap"]["resamples"], 10_000);
    assert_eq!(regression["bootstrap"]["confidence"], 0.95);
    let threshold_hash = "bca001c0223c5f856468acda1b33e4383a9fed7cf021431222ed10a5cc88baa0";
    assert_eq!(regression["thresholds"]["sha256"], threshold_hash);
    assert_eq!(regression["commitment"]["file"]["sha256"], threshold_hash);
    assert!(
        regression["commitment"]["recorded_at_unix_ms"]
            .as_u64()
            .unwrap()
            <= regression["candidate_first_measured_at_unix_ms"]
                .as_u64()
                .unwrap()
    );

    let wall = metric(&regression, "wall_time");
    assert_eq!(wall["baseline_median"], 1000.0);
    assert_eq!(wall["candidate_median"], 1200.0);
    assert_eq!(wall["relative_delta"], 0.2);
    assert_eq!(wall["denominator"], 1000.0);
    assert_eq!(wall["ratio_interval"], json!([1.2, 1.2]));
    assert_eq!(wall["verdict"], "regressed");
    let rss = metric(&regression, "process_rss");
    assert_eq!(rss["candidate_median"], 800.0);
    assert_eq!(rss["relative_delta"], -0.2);
    assert_eq!(rss["ratio_interval"], json!([0.8, 0.8]));
    assert_eq!(rss["verdict"], "improved");
    assert_eq!(document(mock.within(&id, &mock.thresholds), 9), regression);

    mock.normalize(&id, &unchanged, &unchanged, 800);
    assert_eq!(
        document(mock.within(&id, &mock.thresholds), 8)["verdict"],
        "improved"
    );

    mock.normalize(&id, &unchanged, &unchanged, 1000);
    assert_eq!(
        document(mock.within(&id, &mock.thresholds), 0)["verdict"],
        "within_budget"
    );

    mock.normalize(&id, &[90, 100, 110], &[60, 110, 150], 1000);
    let noisy = document(mock.within(&id, &mock.thresholds), 10);
    let wall = metric(&noisy, "wall_time");
    assert_eq!(
        (wall["baseline_n"].as_u64(), wall["candidate_n"].as_u64()),
        (Some(3), Some(3))
    );
    assert_eq!(wall["ratio_interval"], json!([60.0 / 110.0, 150.0 / 90.0]));
    assert_eq!(wall["verdict"], "inconclusive");
}

#[test]
fn threshold_file_must_exist_with_matching_bytes_before_candidate_measurement() {
    let mock = MockRuns::new();
    let alternative = mock.temp.path().join("other.toml");
    fs::write(&alternative, format!("{THRESHOLDS}\n# changed bytes\n")).unwrap();
    let id = mock.run(&mock.suite);
    mock.normalize(&id, &[1000; 4], &[1000; 4], 1000);
    let original = document(mock.within(&id, &mock.thresholds), 0);
    let first = original["candidate_first_measured_at_unix_ms"]
        .as_u64()
        .unwrap();
    let copy = mock.temp.path().join("fresh-checkout.toml");
    fs::copy(&mock.thresholds, &copy).unwrap();
    let newer = first + 60_000;
    fs::File::open(&copy)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(newer))
        .unwrap();
    let copied = document(mock.within(&id, &copy), 0);
    assert_eq!(copied["thresholds"]["modified_at_unix_ms"], newer);
    assert_eq!(copied["commitment"], original["commitment"]);
    assert_eq!(copied["metrics"], original["metrics"]);
    assert_eq!(copied["verdict"], "within_budget");

    assert_eq!(
        document(mock.within(&id, &alternative), 1)["status"],
        "thresholds_digest_mismatch"
    );

    // A copy must still be rejected if the commitment itself is late.
    let db = Connection::open(mock.index()).unwrap();
    for path in [
        "$.recorded_at_unix_ms",
        "$.file.created_at_unix_ms",
        "$.file.modified_at_unix_ms",
        "$.file.metadata_changed_at_unix_ms",
    ] {
        let changed: String = db
            .query_row(
                "SELECT json_set(?1, ?2, ?3)",
                params![original["commitment"].to_string(), path, newer],
                |row| row.get(0),
            )
            .unwrap();
        db.execute(
            "UPDATE threshold_commitments SET record = ?1 WHERE run_id = ?2",
            params![changed, id],
        )
        .unwrap();
        assert_eq!(
            document(mock.within(&id, &mock.thresholds), 1)["status"],
            "late_thresholds",
            "{path}"
        );
    }

    let unrecorded = document(
        mock.cli()
            .arg("run")
            .arg("--suite")
            .arg(&mock.suite)
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(
        document(
            mock.within(unrecorded["run_id"].as_str().unwrap(), &alternative),
            1
        )["status"],
        "thresholds_not_recorded"
    );

    let invalid = mock.temp.path().join("invalid.toml");
    fs::write(&invalid, THRESHOLDS.replace("0.05", "nan")).unwrap();
    let result = document(
        mock.cli()
            .arg("run")
            .arg("--suite")
            .arg(&mock.suite)
            .arg("--thresholds")
            .arg(&invalid)
            .output()
            .unwrap(),
        1,
    );
    assert_eq!(result["status"], "invalid_thresholds");
}

#[test]
fn cross_run_requires_matching_suite_workload_policy_category_and_host() {
    let mock = MockRuns::new();
    let baseline = mock.run(&mock.suite);
    let candidate = mock.run(&mock.suite);
    let same = [1000; 4];
    mock.normalize(&baseline, &same, &same, 1000);
    mock.normalize(&candidate, &same, &same, 1000);
    let matched = document(mock.across(&baseline, &candidate, false), 0);
    assert_eq!(matched["kind"], "cross_run");
    assert_eq!(matched["comparability_override"], false);
    assert_eq!(matched["compatibility_issues"], json!([]));

    mock.update_metadata(&candidate, |metadata| {
        metadata["environment"]["os_build"] = json!("fixture-os")
    });
    let rejected = document(mock.across(&baseline, &candidate, false), 1);
    assert_eq!(rejected["status"], "incompatible_comparison");
    assert_eq!(rejected["detail"], "OS version differs");
    let allowed = document(mock.across(&baseline, &candidate, true), 0);
    assert_eq!(allowed["comparability_override"], true);
    assert_eq!(
        allowed["compatibility_issues"],
        json!(["OS version differs"])
    );

    let changed = mock.temp.path().join("changed-suite.toml");
    fs::write(
        &changed,
        fs::read_to_string(&mock.suite)
            .unwrap()
            .replace(
                "comparison_category = \"regression\"",
                "comparison_category = \"controlled_performance\"",
            )
            .replace(
                "maximum_swap_increase_bytes = 9223372036854775807",
                "maximum_swap_increase_bytes = 9223372036854775806",
            )
            .replace("fixture-v1", "fixture-v2"),
    )
    .unwrap();
    let changed_id = mock.run(&changed);
    mock.normalize(&changed_id, &same, &same, 1000);
    let rejected = document(mock.across(&baseline, &changed_id, false), 1);
    assert_eq!(rejected["status"], "incompatible_comparison");
    let allowed = document(mock.across(&baseline, &changed_id, true), 0);
    assert_eq!(allowed["comparability_override"], true);
    assert_eq!(
        allowed["compatibility_issues"],
        json!([
            "suite digest differs",
            "workload differs",
            "comparison category differs",
            "host policy differs"
        ])
    );
}

#[test]
fn legacy_refuse_teardown_excludes_the_whole_block_without_rewriting_or_repeating_it() {
    let mock = MockRuns::new();
    let id = mock.run(&mock.suite);
    mock.normalize(&id, &[100; 4], &[200; 4], 1000);
    let db = Connection::open(mock.index()).unwrap();
    // Older writers kept the final block complete with both exclusion flags false.
    assert_eq!(db.execute(
        "UPDATE blocks SET record = json_set(record, '$.host_after[0].violations', json('[\"memory_pressure\"]'))
         WHERE run_id = ?1 AND block_index = 3",
        [&id],
    ).unwrap(), 1);
    let report = || {
        document(
            mock.cli()
                .args(["report", &id, "--format", "json"])
                .output()
                .unwrap(),
            0,
        )
    };
    let before = report();
    assert_eq!(before["counts"]["excluded_block_attempts"], 1);
    assert_eq!(before["counts"]["excluded_trials"], 6); // Four warmups and two measurements.
    assert_eq!(
        before["run"]["block_results"][3]["excluded_from_statistics"],
        true
    );
    let trials = &before["cases"][0]["instances"]["baseline"];
    assert_eq!(
        trials[5]["exclusions"],
        json!(["compromised host state", "excluded block attempt"])
    );
    let comparison = document(mock.within(&id, &mock.thresholds), 10);
    assert!(
        comparison["baseline"]["comparability"]
            .as_array()
            .unwrap()
            .contains(&json!("compromised host state · 3"))
    );
    let wall = metric(&comparison, "wall_time");
    assert_eq!(wall["baseline_n"], 2);
    assert_eq!(wall["candidate_n"], 4);
    assert_eq!(wall["verdict"], "inconclusive");
    assert!(wall["relative_delta"].is_null() && wall["ratio_interval"].is_null());
    assert!(
        wall["reason"]
            .as_str()
            .unwrap()
            .contains("incomplete block balance")
    );
    let clean = mock.run(&mock.suite);
    let cross = document(mock.across(&clean, &id, false), 10);
    assert_eq!(cross["verdict"], "inconclusive");
    assert!(metric(&cross, "wall_time")["relative_delta"].is_null());
    let resumed = document(mock.cli().args(["resume", &id]).output().unwrap(), 0);
    assert_eq!(resumed["status"], "complete");
    assert_eq!(report(), before);
    let stored: bool = db.query_row(
        "SELECT json_extract(record, '$.excluded_from_statistics') FROM blocks WHERE run_id = ?1 AND block_index = 3",
        [&id], |row| row.get(0),
    ).unwrap();
    assert!(!stored);
}

#[test]
fn reports_keep_failures_exclusions_missing_metrics_and_category_conflicts() {
    let mock = MockRuns::new();
    let id = mock.run(&mock.suite);
    mock.normalize(&id, &[90, 100, 110], &[60, 110, 150], 1000);
    mock.update_metadata(&id, |metadata| {
        metadata["comparison_category"] = json!("practical_performance")
    });
    let db = Connection::open(mock.index()).unwrap();
    db.execute(
        "UPDATE blocks SET record = json_set(record, '$.status', 'compromised', '$.excluded_from_statistics', json('true')) WHERE run_id = ?1 AND block_index = 0",
        [&id],
    ).unwrap();
    db.execute(
        "UPDATE trials SET record = json_set(record, '$.status', 'missing_output', '$.output', NULL, '$.effective_settings', NULL, '$.failure', json(?2)) WHERE run_id = ?1 AND trial_id = 2",
        params![id, json!({"phase":"collect", "status":"missing_output", "detail":"fixture output missing"}).to_string()],
    ).unwrap();
    drop(db);
    let index = fs::read(mock.index()).unwrap();
    let report = document(
        mock.cli()
            .args(["report", &id, "--format", "json"])
            .output()
            .unwrap(),
        0,
    );
    assert_eq!(report["p95_min_samples"], 100);
    assert_eq!(report["counts"]["recorded_trials"], 12);
    assert_eq!(report["counts"]["failed_trials"], 1);
    assert_eq!(report["counts"]["excluded_block_attempts"], 1);
    assert_eq!(report["counts"]["excluded_trials"], 6);
    assert_eq!(
        report["cases"][0]["case"],
        json!({"prompt": PROMPT, "seed": 42})
    );
    let html = mock
        .cli()
        .args(["report", &id, "--format", "html"])
        .output()
        .unwrap();
    assert!(html.status.success(), "{html:?}");
    let html = String::from_utf8(html.stdout).unwrap();
    for label in [
        "Mixed categories",
        "compromised block",
        "failed trial",
        "fixture output missing",
        "fixture clock withheld",
        "Schedule order",
        "Block attempts and host checks",
        "Effective settings",
        "&lt;img src=&quot;https://example.invalid/leak&quot;&gt;",
    ] {
        assert!(html.contains(label), "missing {label}");
    }
    assert!(
        !html.contains("<img"),
        "mock text artifacts and user strings must not become images"
    );
    let comparison = document(mock.within(&id, &mock.thresholds), 1);
    assert_eq!(comparison["status"], "incompatible_comparison");
    assert!(
        comparison["detail"]
            .as_str()
            .unwrap()
            .contains("unbalanced")
    );
    assert_eq!(fs::read(mock.index()).unwrap(), index);
}
