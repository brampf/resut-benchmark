use super::*;
use crate::{host::HostSnapshot, suite::hash};
use resut_bench_adapters::{KLEIN_MODEL, KLEIN_REVISION, KleinPins};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

const EXTERNAL: &str = include_str!("../../../suites/klein-4b-external.toml");
const PRACTICAL: &str = include_str!("../../../suites/klein-4b-practical.toml");
const PNG: &[u8] = include_bytes!("../../../tests/fixtures/klein/solid-512.png");
const MFLUX: &str = include_str!("../../../tests/fixtures/klein/mflux.metadata.json");
const DIFFUSERS: &[u8] = include_bytes!("../../../tests/fixtures/klein/diffusers.result.json");

struct QuietHost;

impl HostProbe for QuietHost {
    fn memory_sample(&mut self, start: std::time::Instant) -> host::MemorySample {
        let policy = crate::suite::HostPolicy {
            active_competing_process_names: vec!["WallpaperAerialsExtension".into()],
            ..Default::default()
        };
        host::MemorySample::from_snapshot(self.snapshot(&policy, &[]), start)
    }

    fn snapshot(
        &mut self,
        policy: &crate::suite::HostPolicy,
        owned: &[resut_bench_adapters::OwnedProcess],
    ) -> HostSnapshot {
        assert!(
            policy
                .active_competing_process_names
                .iter()
                .any(|name| name == "WallpaperAerialsExtension")
        );
        assert!(owned.is_empty());
        use crate::{
            host::{Level, snapshot},
            measurement::{Source, Unit},
        };
        HostSnapshot {
            observed_at_unix_ms: now().unwrap(),
            free_memory: snapshot(Ok(55), Unit::Percent, Source::MemorystatusGetLevel),
            pressure: snapshot(
                Ok(Level::Normal),
                Unit::Level,
                Source::MemorystatusPressureSysctl,
            ),
            swap_used: snapshot(Ok(0), Unit::Bytes, Source::SwapUsageSysctl),
            thermal: snapshot(
                Ok(Level::Normal),
                Unit::Level,
                Source::IopmThermalWarningLevel,
            ),
            active_competitors: None,
            power_assertions: None,
            competitors: snapshot(
                Ok(Vec::new()),
                Unit::ProcessList,
                Source::LibprocProcessNames,
            ),
        }
    }
}

fn shell(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn stage_engine_fixture(engine: &Instance, index: usize, scenario: &str) {
    use std::io::Write;

    let current = std::env::current_exe().unwrap();
    fs::create_dir_all(engine.executable.parent().unwrap()).unwrap();
    shell(
        &engine.executable,
        &format!(
            "#!/bin/sh\nexport FIXTURE_EXE=\"$0\" FIXTURE_ACTION=\"$1\" FIXTURE_SUB=\"$2\" FIXTURE_VALUE=\"$3\" FIXTURE_OPTION=\"$4\" FIXTURE_INDEX={index} FIXTURE_SCENARIO={scenario}\nexec '{}' --ignored --exact engine_stand_in::fixture_cli --nocapture 3>&1 >/dev/null\n",
            current.display(),
        ),
    );
    let daemon = engine.settings.daemon.as_ref().unwrap();
    fs::copy(current, daemon).unwrap();
    if index != 0 {
        writeln!(
            fs::OpenOptions::new().append(true).open(daemon).unwrap(),
            "{index}"
        )
        .unwrap();
    }
}

fn fixture_suite(root: &Path, three: bool) -> (PathBuf, LoadedSuite) {
    fixture_suite_for(root, three, ExternalModel::Klein)
}

fn fixture_suite_for(root: &Path, three: bool, model: ExternalModel) -> (PathBuf, LoadedSuite) {
    let source = match model {
        ExternalModel::Klein if three => PRACTICAL,
        ExternalModel::Klein => EXTERNAL,
        ExternalModel::ZImage => include_str!("../../../suites/m7/01-z-image-provider-order.toml"),
    };
    let source = if model == ExternalModel::ZImage {
        // Keep only the external stand-ins for this adapter fixture.
        let start = source.find("[[providers]]").unwrap();
        let second = start + 1 + source[start + 1..].find("[[providers]]").unwrap();
        (source[..start].to_owned() + &source[second..])
            .replace("rounds = 3", "rounds = 2")
            .replace("recovery_timeout_ms = 180000", "recovery_timeout_ms = 20")
            .replace("../../../logs/gpu.lock", "gpu.lock")
            .replace("../../build/venvs", "venvs")
            .replace("../../adapters/python/z_image.py", "entry.py")
            .replace("../../build/z-image-snapshot", "snapshot")
    } else {
        source.to_owned()
    };
    let source = source
        .replace("../../logs/gpu.lock", "gpu.lock")
        .replace("keep_awake = true", "keep_awake = false")
        .replace("../build/venvs", "venvs")
        .replace("../adapters/python/klein.py", "entry.py")
        .replace("../build/klein-snapshot", "snapshot")
        .replace("../build/engines/baseline", "engine")
        .replace(
            "/resutd\"\n",
            "/resutd\"\nmodel_store = \"fixture-store\"\n",
        )
        .replace("repetitions = 5", "repetitions = 1");
    let (suite_path, mut loaded) = load_fixture_suite(root, source);
    stage_external_fixtures(root, &mut loaded, model);
    if three {
        stage_engine_fixture(&loaded.suite.providers[0], 0, "engine_precision");
    }
    (suite_path, loaded)
}

fn load_fixture_suite(root: &Path, source: String) -> (PathBuf, LoadedSuite) {
    let suite_path = root.join("suite.toml");
    fs::write(&suite_path, source).unwrap();
    let loaded = LoadedSuite::read(&suite_path, None).unwrap();
    (suite_path, loaded)
}

fn stage_external_fixtures(root: &Path, loaded: &mut LoadedSuite, model: ExternalModel) {
    use resut_bench_adapters::{Z_IMAGE_MODEL, Z_IMAGE_REVISION};
    let (publisher, revision, base, cli, mflux, diffusers) = match model {
        ExternalModel::Klein => (
            KLEIN_MODEL,
            KLEIN_REVISION,
            "flux2-klein-4b",
            "mflux-generate-flux2",
            MFLUX,
            DIFFUSERS,
        ),
        ExternalModel::ZImage => (
            Z_IMAGE_MODEL,
            Z_IMAGE_REVISION,
            "z-image-turbo",
            "mflux-generate-z-image-turbo",
            include_str!("../../../tests/fixtures/z-image/mflux.metadata.json"),
            include_bytes!("../../../tests/fixtures/z-image/diffusers.result.json").as_slice(),
        ),
    };
    let snapshot = root.join("snapshot").join(revision);
    fs::create_dir_all(&snapshot).unwrap();
    fs::write(snapshot.join("model_index.json"), b"test\n").unwrap();
    fs::write(snapshot.join("weights"), b"fixture weights").unwrap();
    fs::write(root.join("entry.py"), b"# stand-in entry point\n").unwrap();
    fs::write(root.join("image.png"), PNG).unwrap();
    fs::write(
        root.join("mflux.json"),
        mflux.replace("SNAPSHOT", snapshot.to_str().unwrap()),
    )
    .unwrap();
    fs::write(root.join("diffusers.json"), diffusers).unwrap();

    let inventory = json!({
        "repository": publisher, "revision": revision, "files": [
            {"file":"model_index.json", "bytes":5, "digest":"9daeafb9864cf43055ae93beb0afd6c7d144bfa4"},
            {"file":"weights", "bytes":15, "digest":hash(b"fixture weights")}
        ]
    });
    let inventory = Box::leak(inventory.to_string().into_boxed_str());
    for instance in &mut loaded.suite.providers {
        let Some(kind) = instance.adapter.klein() else {
            continue;
        };
        let paths = instance.klein_paths();
        let package = kind.package();
        let version = kind.version();
        let freeze = format!("{package}=={version}\n");
        fs::create_dir_all(paths.python.parent().unwrap()).unwrap();
        fs::write(root.join(format!("{package}.freeze")), &freeze).unwrap();
        if let Some(cli) = &paths.mflux_cli {
            shell(cli, "#!/bin/sh\nexit 99\n");
        }
        let root = root.display();
        let expected = if package == "mflux" {
            format!("test \"$3\" = '{root}/venvs/mflux/bin/{cli}' || exit 4")
        } else {
            format!("test \"$3\" = '{root}/entry.py' && test \"$4\" = generate || exit 4")
        };
        let steps = match (model, package) {
            (ExternalModel::ZImage, "mflux") => 8,
            (ExternalModel::ZImage, _) => 9,
            _ => 4,
        };
        let guidance = if model == ExternalModel::ZImage {
            "0.0"
        } else {
            "1.0"
        };
        shell(
            &paths.python,
            &format!(
                r#"#!/bin/sh
set -eu
test "$HF_HUB_OFFLINE$HF_HUB_DISABLE_TELEMETRY$HF_HUB_DISABLE_IMPLICIT_TOKEN$TRANSFORMERS_OFFLINE" = 1111
if command -v resut; then exit 6; fi
test "$1" = -I && test "$2" = -B
if test "$4" = inventory
then
  exec /bin/cat '{root}/{package}.freeze'
fi
{expected}
shift 3
if test "$1" = generate; then shift; fi
out= snapshot= required=
while test "$#" -gt 0
do
  case "$1" in
    --model|--snapshot) snapshot=$2 ;;
    --base-model) test "$2" = {base} ;;
    --metadata) shift; continue ;;
    --output) out=$2 ;;
    --width|--height) test "$2" = 512 ;;
    --steps) test "$2" = {steps} ;;
    --seed) test "$2" = 42 ;;
    --guidance) test "$2" = {guidance} ;;
    --prompt) test "$2" = 'A blue ceramic mug on a wooden table in morning light.' ;;
    *) exit 5 ;;
  esac
  required="$required $1"
  shift 2
done
test "$snapshot" = '{root}/snapshot/{revision}'
test -n "$out"
for flag in --prompt --seed --steps --height --width --output; do
  case " $required " in *" $flag "*) ;; *) exit 5 ;; esac
done
printf '%s\n' "$out" >> '{root}/generated'
/bin/cp '{root}/image.png' "$out"
echo 'diagnostic text only' >&2
if test -f '{root}/mutate-freeze'; then echo 'extra==1' >> '{root}/{package}.freeze'; fi
if test '{package}' = mflux
then
  /bin/cp '{root}/mflux.json' "${{out%.png}}.metadata.json"
  echo 'MFLUX progress on stdout'
else
  /bin/cat '{root}/diffusers.json'
fi
"#
            ),
        );
        let mut pins = instance.klein_pins(kind, model);
        pins.python = hash_file(&paths.python).unwrap();
        pins.entry_point = hash_file(&paths.entry_point).unwrap();
        pins.mflux_cli = paths.mflux_cli.as_ref().map(|p| hash_file(p).unwrap());
        pins.inventory = inventory;
        pins.freeze = hash(freeze.as_bytes());
        instance.settings.test_pins = Some(pins);
    }
}

fn start(root: &Path, three: bool) -> (Store, Result<RunSummary>) {
    let (path, loaded) = fixture_suite(root, three);
    let mut store = Store::writer(&root.join("data")).unwrap();
    let result = start_run(
        &mut store,
        loaded,
        &path,
        None,
        &mut QuietHost,
        &MacAssertions,
        &|| false,
    );
    (store, result)
}

fn verify_run(root: &Path, three: bool, expected: &[&str]) {
    let (store, result) = start(root, three);
    let summary = result.unwrap();
    let record = store.show(&summary.run_id).unwrap();
    assert_eq!(record.status, RunStatus::Complete, "{:?}", record.failure);
    let order: Vec<_> = record
        .schedule
        .iter()
        .map(|block| block.instance_id.as_str())
        .collect();
    assert_eq!(order, expected);
    assert_eq!(record.finished_blocks, expected.len());
    let trials: Vec<_> = record
        .trials
        .iter()
        .filter(|trial| trial.provenance.provider.adapter.klein().is_some())
        .collect();
    assert_eq!(trials.len(), if three { 12 } else { 8 });
    for trial in trials {
        assert_eq!(trial.status, Status::Ok);
        assert!(trial.setting_mismatches.is_empty());
        let output = trial.output.as_ref().unwrap();
        assert_eq!(
            output.sha256,
            "441db58ffce4f5f9c5a57eb3502852be0c10014503b727c7ed5ab111373599ce"
        );
        assert_eq!(store.read_object(output).unwrap(), PNG);
        let metrics = json!(trial.metrics);
        assert_eq!(metrics["memory"]["rss"]["source"], "wait4_ru_maxrss");
        assert_eq!(
            metrics["memory"]["physical_footprint"]["source"],
            "proc_pid_rusage_lifetime_max_phys_footprint"
        );
        let effective = trial.effective_settings.as_ref().unwrap();
        if trial.provenance.provider.adapter == AdapterKind::Mflux {
            assert_eq!(effective["scheduler"], "provider_default");
            assert!(effective["reported"]["timesteps"].is_null());
        } else {
            assert_eq!(effective["reported"]["rng"], "torch.Generator(cpu)");
            assert_eq!(effective["reported"]["timesteps"][1], 958.0853881835938);
        }
    }
    let mut report = Vec::new();
    crate::reporting::report(&store, &record.run_id, false, &mut report).unwrap();
    let report: Value = serde_json::from_slice(&report).unwrap();
    assert!(
        report["comparability"]
            .to_string()
            .contains("RNG and scheduler equivalence not established")
    );
    assert_eq!(report["g2_comparison"].as_array().unwrap().len(), 6);
    let mut report = Vec::new();
    crate::reporting::report(&store, &record.run_id, true, &mut report).unwrap();
    let report = String::from_utf8(report).unwrap();
    assert!(report.contains("G2 Klein observations") && report.contains("data:image/png;base64,"));
}

fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("m6-")
        .tempdir_in(
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .parent()
                .unwrap(),
        )
        .unwrap()
}

#[test]
fn external_stand_ins_run_abba_and_publish_verified_evidence() {
    verify_run(
        test_dir().path(),
        false,
        &["mflux", "diffusers", "diffusers", "mflux"],
    );
}

#[test]
fn engine_and_external_stand_ins_run_recorded_latin_square() {
    let root = test_dir();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "execute::klein_tests::three_provider_fixture",
            "--nocapture",
        ])
        .env("FIXTURE_ROOT", root.path())
        .env("HF_HUB_CACHE", root.path().join("fixture-hub"))
        .env("TMPDIR", root.path())
        .env("RESUT_BENCH_REAL", "1")
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
#[ignore = "spawned by the Latin-square test with controlled paths"]
fn three_provider_fixture() {
    let root = PathBuf::from(std::env::var_os("FIXTURE_ROOT").unwrap());
    verify_run(
        &root,
        true,
        &[
            "engine",
            "mflux",
            "diffusers",
            "mflux",
            "diffusers",
            "engine",
            "diffusers",
            "engine",
            "mflux",
        ],
    );
}

#[test]
fn preflight_refuses_missing_and_changed_pins_and_version_before_generation() {
    for case in [
        "python",
        "entry point",
        "CLI entry point",
        "snapshot",
        "Git blob",
        "weight",
        "freeze",
        "version",
    ] {
        let root = test_dir();
        let root = root.path();
        let (path, loaded) = fixture_suite(root, false);
        let paths = loaded.suite.providers[0].klein_paths();
        let expected = match case {
            "python" => {
                fs::remove_file(paths.python).unwrap();
                "venv Python interpreter"
            }
            "entry point" => {
                fs::write(paths.entry_point, b"changed").unwrap();
                "benchmark Python entry point"
            }
            "CLI entry point" => {
                fs::write(paths.mflux_cli.unwrap(), b"changed").unwrap();
                "MFLUX CLI entry point"
            }
            "snapshot" => {
                fs::rename(&paths.snapshot, paths.snapshot.with_file_name("missing")).unwrap();
                "provider snapshot"
            }
            "Git blob" => {
                fs::write(paths.snapshot.join("model_index.json"), b"best\n").unwrap();
                "content digest"
            }
            "weight" => {
                fs::write(paths.snapshot.join("weights"), b"spoofed weights").unwrap();
                "content digest"
            }
            "freeze" => {
                fs::write(root.join("mflux.freeze"), b"extra==1\nmflux==0.24.0\n").unwrap();
                "venv freeze"
            }
            "version" => {
                fs::write(root.join("mflux.freeze"), b"mflux==0.25.0\n").unwrap();
                "provider version"
            }
            _ => unreachable!(),
        };
        let mut store = Store::writer(&root.join("data")).unwrap();
        let error = start_run(
            &mut store,
            loaded,
            &path,
            None,
            &mut QuietHost,
            &MacAssertions,
            &|| false,
        )
        .err()
        .unwrap();
        assert_eq!(error.status, "incompatible_version", "{case}: {error}");
        assert!(error.detail.contains(expected), "{case}: {error}");
        assert!(
            error
                .detail
                .contains("docs/comparisons.md#recreate-the-g2-klein-environments")
        );
        assert!(store.list().unwrap().is_empty());
        assert!(!root.join("generated").exists());
    }
}

#[test]
fn freeze_change_at_teardown_invalidates_the_block() {
    let root = test_dir();
    fs::write(root.path().join("mutate-freeze"), b"").unwrap();
    let (store, result) = start(root.path(), false);
    assert!(result.err().unwrap().detail.contains("venv freeze"));
    let records = store.list().unwrap();
    assert_eq!(records.len(), 1);
    let record = store.show(records[0]["run_id"].as_str().unwrap()).unwrap();
    assert_eq!(record.status, RunStatus::Invalidated);
    assert!(record.block_results[0].excluded_from_statistics);
    assert_eq!(record.trials.len(), 2);
}

#[test]
fn malformed_png_and_multiple_result_documents_cannot_enter_the_store() {
    for corrupt_png in [true, false] {
        let root = test_dir();
        let (path, loaded) = fixture_suite(root.path(), false);
        if corrupt_png {
            let mut damaged = PNG.to_vec();
            // The declared dimensions and IEND stay intact while IDAT is damaged.
            damaged[41] ^= 0xff;
            fs::write(root.path().join("image.png"), damaged).unwrap();
        } else {
            fs::write(
                root.path().join("diffusers.json"),
                [DIFFUSERS, DIFFUSERS].concat(),
            )
            .unwrap();
        }
        let mut store = Store::writer(&root.path().join("data")).unwrap();
        let result = start_run(
            &mut store,
            loaded,
            &path,
            None,
            &mut QuietHost,
            &MacAssertions,
            &|| false,
        )
        .unwrap();
        assert_eq!(result.status, RunStatus::Failed);
        let record = store.show(&result.run_id).unwrap();
        let trial = record.trials.last().unwrap();
        assert_eq!(trial.status, Status::MalformedOutput);
        assert!(trial.output.is_none());
    }
}

#[test]
fn numerical_equivalence_is_refused_for_both_suites() {
    for suite in [EXTERNAL, PRACTICAL] {
        let suite = suite.replace("practical_performance", "numerical_equivalence");
        let error = LoadedSuite::parse(suite.into_bytes(), None).err().unwrap();
        assert_eq!(error.status, "unsupported");
        assert!(
            error
                .detail
                .contains("RNG and scheduler equivalence are not established")
        );
    }
}

#[test]
fn z_image_launches_both_pinned_interfaces_and_refuses_changed_pins() {
    for changed in [None, Some("launcher"), Some("entry"), Some("snapshot")] {
        let root = test_dir();
        let (path, loaded) = fixture_suite_for(root.path(), false, ExternalModel::ZImage);
        let mflux = loaded.suite.providers[0].klein_paths();
        let diffusers = loaded.suite.providers[1].klein_paths();
        if let Some(changed) = changed {
            let path = match changed {
                "launcher" => mflux.mflux_cli.unwrap(),
                "entry" => diffusers.entry_point,
                "snapshot" => mflux.snapshot.join("model_index.json"),
                _ => unreachable!(),
            };
            fs::write(path, b"best\n").unwrap();
        }
        let mut store = Store::writer(&root.path().join("data")).unwrap();
        let result = start_run(
            &mut store,
            loaded,
            &path,
            None,
            &mut QuietHost,
            &MacAssertions,
            &|| false,
        );
        if changed.is_some() {
            assert_eq!(result.err().unwrap().status, "incompatible_version");
            assert!(!root.path().join("generated").exists());
            continue;
        }
        let summary = result.unwrap();
        assert_eq!(summary.status, RunStatus::Complete, "{:?}", summary.failure);
        let record = store.show(&summary.run_id).unwrap();
        assert_eq!(record.trials.len(), 4);
        for trial in record.trials {
            let effective = trial.effective_settings.unwrap();
            if trial.provenance.provider.adapter == AdapterKind::Mflux {
                assert_eq!(effective["steps"], 8);
                assert!(effective["guidance"].is_null());
            } else {
                assert_eq!(effective["steps"], 9);
                assert_eq!(effective["guidance"], 0.0);
                assert_eq!(effective["reported"]["result_revision"], 2);
            }
            assert!(matches!(
                trial.provenance.output_source,
                Some(crate::record::OutputSource::ZImageDecodedPng)
            ));
        }
    }
}

#[test]
fn z_image_production_pins_match_the_committed_handoff() {
    use resut_bench_adapters::KleinKind;
    let pins = KleinPins::published(KleinKind::Mflux, ExternalModel::ZImage);
    assert_eq!(
        pins.entry_point,
        hash(include_bytes!("../../../adapters/python/z_image.py"))
    );
    assert_eq!(
        pins.mflux_cli.as_deref(),
        Some("a78e4e3215643eeeb37c640e89fa3229faeb9d8f623a4626bf7caf1195e803ea")
    );
    let inventory: Value = serde_json::from_str(pins.inventory).unwrap();
    assert_eq!(
        inventory["revision"],
        resut_bench_adapters::Z_IMAGE_REVISION
    );
    assert_eq!(inventory["files"].as_array().unwrap().len(), 19);
}

#[test]
fn engine_study_switches_models_within_one_owned_daemon_epoch() {
    run_engine_fixture("execute::klein_tests::engine_study_fixture");
}

fn run_engine_fixture(test: &str) {
    let root = test_dir();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", test, "--nocapture"])
        .env("FIXTURE_ROOT", root.path())
        .env("HF_HUB_CACHE", root.path().join("fixture-hub"))
        .env("TMPDIR", root.path())
        .env("RESUT_BENCH_REAL", "1")
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{output:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "spawned by the Engine study test with temporary roots"]
fn engine_study_fixture() {
    let root = PathBuf::from(std::env::var_os("FIXTURE_ROOT").unwrap());
    let path = root.join("suite.toml");
    let source = include_str!("../../../suites/m7/05-engine-model-switch-epochs.toml")
        .replace("../../../logs/gpu.lock", "fixture.lock")
        .replace(
            "/resutd\"\n",
            "/resutd\"\nmodel_store = \"fixture-store\"\n",
        )
        .replace("../../build/engines/baseline", "engine")
        .replace("keep_awake = true", "keep_awake = false")
        .replace("rounds = 6", "rounds = 1")
        .replace("recovery_timeout_ms = 180000", "recovery_timeout_ms = 20");
    fs::write(&path, source).unwrap();
    let loaded = LoadedSuite::read(&path, None).unwrap();
    stage_engine_fixture(&loaded.suite.providers[0], 0, "study_switch");
    let mut store = Store::writer(&root.join("data")).unwrap();
    let summary = start_run(
        &mut store,
        loaded,
        &path,
        None,
        &mut QuietHost,
        &MacAssertions,
        &|| false,
    )
    .unwrap();
    assert_eq!(summary.status, RunStatus::Complete, "{:?}", summary.failure);
    let run = store.show(&summary.run_id).unwrap();
    let phases: Vec<_> = run
        .trials
        .iter()
        .map(|trial| json!(trial.engine_phase))
        .collect();
    assert_eq!(
        phases,
        [
            "process_cold",
            "model_cold",
            "model_cold",
            "warm",
            "model_reload"
        ]
    );
    let requests: Vec<_> = run
        .trials
        .iter()
        .skip(1)
        .map(|trial| &trial.requested_settings["model"])
        .collect();
    assert_eq!(
        requests,
        [
            resut_bench_adapters::Z_IMAGE_MODEL,
            KLEIN_MODEL,
            resut_bench_adapters::Z_IMAGE_MODEL,
            KLEIN_MODEL
        ]
    );
    let log = fs::read_to_string(root.join("log-0")).unwrap();
    let epochs: BTreeSet<_> = log
        .lines()
        .filter_map(|line| line.strip_prefix("generate "))
        .collect();
    assert_eq!(epochs.len(), 1);
    assert_eq!(
        log.lines()
            .filter(|line| line.starts_with("start "))
            .count(),
        2
    );
    assert_eq!(
        log.lines().filter(|line| line.starts_with("stop ")).count(),
        2
    );
}

#[test]
fn z_image_compare_accepts_benchmarks_and_refuses_studies() {
    run_engine_fixture("execute::klein_tests::z_image_compare_fixture");
}

#[test]
#[ignore = "spawned by the Z-Image comparison test with temporary roots"]
fn z_image_compare_fixture() {
    use crate::{
        reporting::{Selection, compare},
        thresholds::ThresholdFile,
    };

    let root = PathBuf::from(std::env::var_os("FIXTURE_ROOT").unwrap());
    let path = root.join("suite.toml");
    let thresholds = root.join("thresholds.toml");
    let proposed = include_str!("../../../suites/thresholds/engine-z-image.toml");
    fs::write(&thresholds, proposed).unwrap();
    ThresholdFile::read(&thresholds).unwrap();
    // The stand-in reports a fixed allocator peak. This verdict does not
    // depend on the host's clock or process counters.
    fs::write(
        &thresholds,
        "thresholds_revision = 1\n[budgets.model_cold]\nmlx_peak_bytes = 0.05\n[budgets.warm]\nmlx_peak_bytes = 0.05\n",
    ).unwrap();
    let commitment = ThresholdFile::read(&thresholds)
        .unwrap()
        .0
        .commit()
        .unwrap();
    let source = super::suite_fixture::without_other_cpu_limit(include_str!(
        "../../../suites/engine-z-image-builds.toml"
    ))
    .replace("../../logs/gpu.lock", "fixture.lock")
    .replace(
        "/resutd\"\n",
        "/resutd\"\nmodel_store = \"fixture-store\"\n",
    )
    .replace("../build/engines/", "engines/")
    .replace("repetitions = 5", "repetitions = 1");
    fs::write(&path, &source).unwrap();
    let loaded = LoadedSuite::read(&path, None).unwrap();
    for (index, (engine, scenario)) in loaded
        .suite
        .providers
        .iter()
        .zip(["study_switch_v05", "study_switch_v06"])
        .enumerate()
    {
        stage_engine_fixture(engine, index, scenario);
    }

    let mut store = Store::writer(&root.join("data")).unwrap();
    let mut run = |loaded, thresholds| {
        let summary = start_run(
            &mut store,
            loaded,
            &path,
            thresholds,
            &mut QuietHost,
            &super::host_tests::FakeAssertions::new(vec![Some(true); 9]),
            &|| false,
        )
        .unwrap();
        assert_eq!(summary.status, RunStatus::Complete, "{:?}", summary.failure);
        summary.run_id
    };
    let benchmark = run(loaded, Some(&commitment));
    for (index, evaluations) in [9, 8].into_iter().enumerate() {
        let log = fs::read_to_string(root.join(format!("log-{index}"))).unwrap();
        let progress: Vec<Value> = log
            .lines()
            .filter_map(|line| line.strip_prefix("denoise "))
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        // Each instance runs two blocks with a cold generation, a warmup
        // and a measured warm generation in each block.
        assert_eq!(progress.len(), 6 * evaluations);
        for job in progress.chunks_exact(evaluations) {
            for (step, event) in job.iter().enumerate() {
                assert_eq!(event["event"]["progress"]["completed"], step + 1);
                assert_eq!(event["event"]["progress"]["total"], evaluations);
            }
        }
    }
    fs::write(
        &path,
        source.replace(
            "on_recovery_failure = \"refuse\"",
            "on_recovery_failure = \"record\"\nstudy_sample_interval_ms = 1000",
        ),
    )
    .unwrap();
    let study = run(LoadedSuite::read(&path, None).unwrap(), None);

    let within = |id: &str| Selection::Within {
        run: id.into(),
        baseline: "baseline".into(),
        candidate: "candidate".into(),
    };
    let comparison = compare(&store, within(&benchmark), Some(&thresholds)).unwrap();
    let record = json!(store.show(&benchmark).unwrap());
    for trial in record["trials"].as_array().unwrap() {
        if matches!(trial["engine_phase"].as_str(), Some("model_cold" | "warm")) {
            assert_eq!(trial["status"], "ok");
            assert_eq!(trial["effective_settings"]["steps"], 9);
            assert!(
                trial["metrics"]["engine"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|row| row["metric"] != "stage_duration_ns")
            );
        }
    }
    assert_eq!(
        comparison.verdict,
        Some(resut_bench_reporting::Verdict::WithinBudget)
    );
    let document = json!(comparison);
    for (side, version) in [("baseline", "0.5.0"), ("candidate", "0.6.0")] {
        assert_eq!(document[side]["engine"]["version"], version);
        assert_eq!(document[side]["workload"]["steps"], 9);
    }
    assert_eq!(
        document["baseline"]["workload"]["model"],
        resut_bench_adapters::Z_IMAGE_MODEL
    );
    let metrics = document["metrics"].as_array().unwrap();
    assert_eq!(metrics.len(), 2);
    for metric in metrics {
        assert_eq!(metric["metric"], "mlx_peak_bytes");
        assert_eq!(metric["baseline_n"], 2);
        assert_eq!(metric["candidate_n"], 2);
        assert_eq!(metric["ratio_interval"], json!([1.0, 1.0]));
    }
    assert_eq!(document["images"][0]["matching_png"], true);
    let descriptive = json!(compare(&store, within(&benchmark), None).unwrap());
    let metrics = descriptive["metrics"].as_array().unwrap();
    assert_eq!(metrics.len(), 8);
    for row in metrics {
        assert!(matches!(
            row["metric"].as_str().unwrap(),
            "wall_time" | "mlx_peak_bytes" | "daemon_rss" | "daemon_physical_footprint"
        ));
        if row["metric"] == "wall_time" {
            assert_eq!(row["baseline_n"], 2);
            assert_eq!(row["candidate_n"], 2);
            assert!(row["ratio_interval"].is_array());
        }
    }
    for selection in [
        within(&study),
        Selection::Cross {
            baseline_run: benchmark,
            candidate_run: study,
            baseline: None,
            candidate: None,
            allow_incompatible: true,
        },
    ] {
        let error = compare(&store, selection, Some(&thresholds)).err().unwrap();
        assert_eq!(error.status, "invalid_comparison");
        assert_eq!(error.detail, STUDY_LABEL);
    }
}
