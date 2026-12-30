#[path = "support/suite.rs"]
mod suite_fixture;

use std::{fs, path::Path, process::Command};

const ENGINE: &str = include_str!("../../../suites/engine-klein-builds.toml");
const EXTERNAL: &str = include_str!("../../../suites/klein-4b-external.toml");

#[test]
fn validate_and_run_refuse_legacy_precision_before_provider_access() {
    let (mflux, _) = EXTERNAL
        .split_once("[[providers]]\nid = \"diffusers\"")
        .unwrap();
    let engine_source = suite_fixture::without_other_cpu_limit(ENGINE);
    let engine = engine_source.replace(
        "/resutd\"\n",
        "/resutd\"\nmodel_store = \"unused-fixture-path\"\n",
    );
    let cases = [
        engine
            .replace("precision = \"bf16\"", "precision = \"u8\"")
            .replace("profile = \"reference\"", "profile = \"optimized\""),
        mflux.replace("precision = \"bf16\"", "precision = \"u8\""),
        format!("{engine_source}\nmodel_store = \"unused-fixture-path\"\nprecision = \"u8\"\n"),
    ];
    let temp = tempfile::tempdir().unwrap();
    let suite = temp.path().join("suite.toml");
    let data = temp.path().join("data");
    for source in cases {
        fs::write(&suite, source).unwrap();
        for command in ["validate", "run"] {
            let output = Command::new(env!("CARGO_BIN_EXE_resut-bench"))
                .env("RESUT_BENCH_DATA_ROOT", &data)
                .env_remove("RESUT_BENCH_REAL")
                .args([command, "--suite"])
                .arg(&suite)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(2));
            let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(response["status"], "invalid_suite");
            let detail = response["detail"].as_str().unwrap();
            assert!(detail.contains("new trials require precision"), "{detail}");
            assert!(detail.contains("bf16") && detail.contains("u8"), "{detail}");
            assert!(!data.exists());
        }
    }
}

#[test]
fn checked_in_suites_validate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../suites");
    for directory in [root.clone(), root.join("m7")] {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "toml") {
                continue;
            }
            let output = Command::new(env!("CARGO_BIN_EXE_resut-bench"))
                .args(["validate", "--suite"])
                .arg(&path)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{path:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn checked_in_suites_use_the_calibrated_cpu_policy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../suites");
    let mut counts = (0, 0);
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "toml") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap();
        let limit = if name.starts_with("engine-") {
            counts.0 += 1;
            Some(250)
        } else if name.starts_with("klein-4b-") {
            counts.1 += 1;
            None
        } else {
            continue;
        };
        let suite: toml::Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let actual = suite["host_policy"].get("maximum_other_cpu_percent");
        assert_eq!(actual, limit.map(toml::Value::Integer).as_ref(), "{name}");
    }
    assert_eq!(counts, (5, 2));
}
