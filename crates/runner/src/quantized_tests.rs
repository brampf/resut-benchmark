use super::*;
use crate::{
    execute::host_tests::FakeAssertions,
    reporting::{Selection, compare, report},
    thresholds::ThresholdFile,
};

const KLEIN_U8: &str = include_str!("../../../suites/engine-mflux-klein-u8.toml");
const Z_IMAGE_U8: &str = include_str!("../../../suites/engine-mflux-z-image-u8.toml");
const KLEIN_TRADE_OFF: &str = include_str!("../../../suites/engine-klein-precision-trade-off.toml");
const Z_IMAGE_TRADE_OFF: &str =
    include_str!("../../../suites/engine-z-image-precision-trade-off.toml");
const ALLOCATOR_BUDGET: &str = "thresholds_revision = 1\n[budgets.warm]\nmlx_peak_bytes = 0.05\n";

#[test]
fn quantized_suites_keep_model_pins_profiles_and_u3() {
    for source in [KLEIN_U8, Z_IMAGE_U8, KLEIN_TRADE_OFF, Z_IMAGE_TRADE_OFF] {
        let suite = LoadedSuite::parse(source.as_bytes().into(), None)
            .unwrap()
            .suite;
        let requests = |index| suite.engine_settings(&suite.providers[index]);
        let precision = if source.contains("precision = \"bf16\"") {
            "bf16"
        } else {
            "u8"
        };
        assert_eq!(requests(0)[0]["precision"], precision);
        assert_eq!(requests(1)[0]["precision"], "u8");
        let schedule = suite.schedule();
        assert_eq!(
            schedule
                .iter()
                .map(|block| block.instance_id.as_str())
                .collect::<Vec<_>>(),
            ["baseline", "candidate", "candidate", "baseline"]
        );
        for invalid in [
            source.replace("seeds = [42]", "seeds = [43]"),
            source.replace("width = 512", "width = 1024"),
            source.replace("ceramic mug", "glass"),
        ] {
            assert!(LoadedSuite::parse(invalid.into_bytes(), None).is_err());
        }
    }
    for source in [
        KLEIN_U8.replace("model_store = \"../build/model-stores/engine-u8\"\n", ""),
        KLEIN_TRADE_OFF.replace("model_store = \"../build/model-stores/engine-u8\"\n", ""),
        KLEIN_U8.replace(KLEIN_REVISION, &"1".repeat(40)),
        KLEIN_U8.replace("profile = \"optimized\"", "profile = \"reference\""),
        KLEIN_U8
            .replace("adapter = \"mflux\"", "adapter = \"diffusers\"")
            .replace("python = \"../build/venvs/mflux/bin/python\"\n", ""),
        KLEIN_TRADE_OFF.replacen(
            "daemon = \"../build/engines/current/resutd\"",
            "daemon = \"../build/engines/current/resutd\"\nmodel_store = \"../build/model-stores/engine-u8\"",
            1,
        ),
        Z_IMAGE_U8.replace(
            "minimum_free_memory_percent = 55",
            "minimum_free_memory_percent = 54",
        ),
        Z_IMAGE_TRADE_OFF.replace("recovery_timeout_ms = 30000", "recovery_timeout_ms = 30001"),
    ] {
        assert!(LoadedSuite::parse(source.into_bytes(), None).is_err());
    }
}

fn local_suite(source: &str) -> String {
    source
        .replace("../../logs/gpu.lock", "gpu.lock")
        .replace("../build/engines/", "engines/")
        .replace("../build/model-stores/engine-u8", "fixture-store-u8")
        .replace("../build/venvs/", "venvs/")
        .replace("../adapters/python/klein.py", "entry.py")
        .replace("../adapters/python/z_image.py", "entry.py")
        .replace("../build/klein-snapshot", "snapshot")
        .replace("../build/z-image-snapshot", "snapshot")
        .replace("repetitions = 5", "repetitions = 1")
}

fn run(
    root: &Path,
    path: &Path,
    loaded: LoadedSuite,
    thresholds: Option<&Path>,
) -> (Store, RunSummary) {
    let mut store = Store::writer(&root.join("data")).unwrap();
    let commitment = thresholds.map(|file| ThresholdFile::read(file).unwrap().0.commit().unwrap());
    let summary = start_run(
        &mut store,
        loaded,
        path,
        commitment.as_ref(),
        &mut QuietHost,
        &FakeAssertions::new(vec![Some(true); 9]),
        &|| false,
    )
    .unwrap();
    (store, summary)
}

fn within(id: &str) -> Selection {
    Selection::Within {
        run: id.into(),
        baseline: "baseline".into(),
        candidate: "candidate".into(),
    }
}

fn mflux_metadata(root: &Path, quantize: Option<Value>, precision: &str) {
    let path = root.join("mflux.json");
    let mut metadata: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    metadata["precision"] = json!(precision);
    if let Some(quantize) = quantize {
        metadata["quantize"] = quantize;
    } else {
        metadata.as_object_mut().unwrap().remove("quantize");
    }
    fs::write(path, serde_json::to_vec(&metadata).unwrap()).unwrap();
}

#[test]
fn quantized_pairs_compare_and_replay() {
    run_engine_fixture("execute::klein_tests::quantized_tests::quantized_pairs_fixture");
}

#[test]
#[ignore = "spawned by the quantized pair test with temporary roots"]
fn quantized_pairs_fixture() {
    let root = PathBuf::from(std::env::var_os("FIXTURE_ROOT").unwrap());
    let thresholds = root.join("thresholds.toml");
    for (model, pair, trade_off, budget) in [
        (
            ExternalModel::Klein,
            KLEIN_U8,
            KLEIN_TRADE_OFF,
            include_str!("../../../suites/thresholds/engine-mflux-klein-u8-pairings.toml"),
        ),
        (
            ExternalModel::ZImage,
            Z_IMAGE_U8,
            Z_IMAGE_TRADE_OFF,
            include_str!("../../../suites/thresholds/engine-mflux-z-image-u8-pairings.toml"),
        ),
    ] {
        fs::write(&thresholds, budget).unwrap();
        let (path, mut loaded) = load_fixture_suite(&root, local_suite(pair));
        stage_external_fixtures(&root, &mut loaded, model);
        stage_engine_fixture(&loaded.suite.providers[0], 0, "q8_good");
        mflux_metadata(&root, Some(json!(8)), "mlx.core.bfloat16");
        let (store, paired) = run(&root, &path, loaded, Some(&thresholds));
        assert_eq!(paired.status, RunStatus::Complete, "{:?}", paired.failure);
        let record = store.show(&paired.run_id).unwrap();
        for trial in record
            .trials
            .iter()
            .filter(|trial| trial.kind == TrialKind::Measured)
        {
            let effective = trial.effective_settings.as_ref().unwrap();
            assert_eq!(effective["precision"], "u8");
            if trial.instance_id == "baseline" {
                assert_eq!(effective["reported"]["optimizations"]["affine_q8"], true);
            } else {
                assert_eq!(effective["reported"]["quantize"], 8);
                assert_eq!(
                    effective["steps"],
                    if model == ExternalModel::Klein { 4 } else { 8 }
                );
            }
        }
        set_footprint_fixture(&root, &store, &record, Some(100));
        let comparison = json!(compare(&store, within(&paired.run_id), &thresholds).unwrap());
        let row = |phase: &str| {
            comparison["metrics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["phase"] == phase)
                .unwrap()
        };
        for (pairing, engine_phase, coverage) in [
            ("practical_generation", "warm", "resident weights"),
            (
                "practical_model_cold",
                "model_cold",
                "first load of preconverted",
            ),
        ] {
            let metric = row(pairing);
            assert_eq!(metric["baseline_phase"], engine_phase);
            assert_eq!(metric["candidate_phase"], "per_invocation");
            assert_eq!(metric["baseline_n"], 2);
            assert_eq!(metric["candidate_n"], 2);
            assert!(!metric["ratio_interval"].is_null());
            assert!(
                metric["baseline_coverage"]
                    .as_str()
                    .unwrap()
                    .contains(coverage)
            );
            assert!(
                metric["candidate_coverage"]
                    .as_str()
                    .unwrap()
                    .contains("quantization")
            );
        }
        assert!(
            comparison["candidate"]["comparability"]
                .to_string()
                .contains("broader component coverage")
        );
        let footprint = row("practical_block");
        assert_eq!(footprint["metric"], "peak_physical_footprint");
        assert_eq!(footprint["baseline_median"], 100.0);
        assert_eq!(footprint["candidate_median"], 150.0);
        assert_eq!(footprint["ratio_interval"], json!([1.5, 1.5]));
        assert_eq!(footprint["verdict"], "regressed");
        for side in ["baseline_measurement", "candidate_measurement"] {
            assert_eq!(
                footprint[side]["source"],
                "proc_pid_rusage_lifetime_max_phys_footprint"
            );
            assert_eq!(footprint[side]["method"]["kind"], "high_water");
        }
        let reverse = json!(
            compare(
                &store,
                Selection::Within {
                    run: paired.run_id.clone(),
                    baseline: "candidate".into(),
                    candidate: "baseline".into(),
                },
                &thresholds
            )
            .unwrap()
        );
        let reverse_footprint = reverse["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["phase"] == "practical_block")
            .unwrap();
        assert_eq!(reverse_footprint["verdict"], "improved");

        set_footprint_fixture(&root, &store, &record, None);
        let fallback = json!(compare(&store, within(&paired.run_id), &thresholds).unwrap());
        let footprint = fallback["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["phase"] == "practical_block")
            .unwrap();
        assert_eq!(
            footprint["baseline_measurement"]["method"]["kind"],
            "sampled_peak"
        );
        assert_eq!(
            footprint["baseline_measurement"]["source"],
            "proc_pid_rusage_phys_footprint"
        );
        assert_eq!(
            footprint["candidate_measurement"]["method"]["kind"],
            "high_water"
        );
        assert_eq!(footprint["ratio_interval"], json!([2.5, 2.5]));
        assert_eq!(footprint["verdict"], "inconclusive");
        assert!(
            footprint["comparison_note"]
                .as_str()
                .unwrap()
                .contains("Engine daemon sampled peaks and MFLUX process lifetime maxima")
        );
        drop(store);

        fs::write(&thresholds, ALLOCATOR_BUDGET).unwrap();
        let (path, loaded) = load_fixture_suite(&root, local_suite(trade_off));
        assert_eq!(
            loaded.suite.providers[0].executable,
            loaded.suite.providers[1].executable
        );
        assert!(!loaded.suite.aa_control);
        stage_engine_fixture(&loaded.suite.providers[0], 0, "q8_cache");
        let (store, mixed) = run(&root, &path, loaded, Some(&thresholds));
        assert_eq!(mixed.status, RunStatus::Complete, "{:?}", mixed.failure);
        let mixed_record = store.show(&mixed.run_id).unwrap();
        assert_eq!(
            mixed_record.providers[0].engine_model_source,
            Some(resut_bench_adapters::EngineModelSource::HuggingFaceCache)
        );
        assert_eq!(
            mixed_record.providers[1].engine_model_source,
            Some(resut_bench_adapters::EngineModelSource::EngineStore)
        );
        assert_eq!(
            mixed_record.providers[0].daemon_sha256,
            mixed_record.providers[1].daemon_sha256
        );
        let baseline = mixed_record
            .trials
            .iter()
            .find(|trial| trial.instance_id == "baseline" && trial.kind == TrialKind::Measured)
            .unwrap();
        assert_eq!(
            baseline.effective_settings.as_ref().unwrap()["precision"],
            "bf16"
        );
        let first = json!(compare(&store, within(&mixed.run_id), &thresholds).unwrap());
        assert_eq!(first["baseline"]["workload"]["precision"], "bf16");
        assert_eq!(first["candidate"]["workload"]["precision"], "u8");
        assert_eq!(first["candidate"]["workload"]["profile"], "optimized");
        assert!(
            first["comparison_label"]
                .as_str()
                .unwrap()
                .contains("Cross-precision trade-off")
        );
        assert!(first.get("verdict").is_none());
        assert!(first["metrics"][0].get("verdict").is_none());
        assert!(first["metrics"][0].get("relative_budget").is_none());
        assert_eq!(first["metrics"][0]["ratio_interval"], json!([1.0, 1.0]));

        drop(store);
        let reader = Store::reader(&root.join("data")).unwrap().unwrap();
        assert_eq!(
            json!(reader.show(&mixed.run_id).unwrap()),
            json!(mixed_record)
        );
        assert_eq!(
            json!(compare(&reader, within(&mixed.run_id), &thresholds).unwrap()),
            first
        );
        for html in [false, true] {
            let mut output = Vec::new();
            report(&reader, &mixed.run_id, html, &mut output).unwrap();
            assert!(
                String::from_utf8(output)
                    .unwrap()
                    .contains("Cross-precision trade-off")
            );
        }
        drop(reader);

        let engine_builds = match model {
            ExternalModel::Klein => include_str!("../../../suites/engine-klein-builds.toml"),
            ExternalModel::ZImage => include_str!("../../../suites/engine-z-image-builds.toml"),
        };
        let same_u8 = local_suite(engine_builds)
            .replace("precision = \"bf16\"", "precision = \"u8\"")
            .replace("profile = \"reference\"", "profile = \"optimized\"")
            .replace(
                "/resutd\"\n",
                "/resutd\"\nmodel_store = \"fixture-store-u8\"\n",
            );
        let (path, loaded) = load_fixture_suite(&root, same_u8);
        for (index, instance) in loaded.suite.providers.iter().enumerate() {
            stage_engine_fixture(instance, index, "q8_good");
        }
        let (store, same) = run(&root, &path, loaded, Some(&thresholds));
        assert_eq!(same.status, RunStatus::Complete, "{:?}", same.failure);
        let comparison = compare(&store, within(&same.run_id), &thresholds).unwrap();
        assert_eq!(
            comparison.verdict,
            Some(resut_bench_reporting::Verdict::WithinBudget)
        );
        let across = compare(
            &store,
            Selection::Cross {
                baseline_run: mixed.run_id,
                candidate_run: same.run_id,
                baseline: None,
                candidate: None,
                allow_incompatible: true,
            },
            &thresholds,
        )
        .unwrap();
        assert!(across.verdict.is_none());
        assert_eq!(json!(across)["comparability_override"], true);
    }
}

// Set synthetic process counters on the completed stand-in record to exercise
// the comparison independently of which counters the sandbox can read.
fn set_footprint_fixture(
    root: &Path,
    store: &Store,
    run: &RunRecord,
    engine_lifetime: Option<u64>,
) {
    for mut block in run
        .block_results
        .iter()
        .filter(|block| run.schedule[block.block_index].instance_id == "baseline")
        .cloned()
    {
        block.lifetime_memory = engine_lifetime.map(|bytes| {
            ProcessMemory::high_water(MemoryCounters {
                rss_bytes: Err("unused fixture metric".into()),
                footprint_bytes: Ok(bytes),
            })
        });
        store.save_attempt(run, &block).unwrap();
    }
    let db = rusqlite::Connection::open(root.join("data/store/index.sqlite3")).unwrap();
    for trial in &run.trials {
        let warmup = trial.kind == TrialKind::Warmup;
        let (source, method, value) = if trial.instance_id == "baseline" {
            (
                "proc_pid_rusage_phys_footprint",
                json!({"kind": "sampled_peak", "sample_count": 3, "target_interval_ms": 10}),
                if warmup { 60 } else { 50 },
            )
        } else {
            (
                "proc_pid_rusage_lifetime_max_phys_footprint",
                json!({"kind": "high_water"}),
                if warmup { 150 } else { 130 },
            )
        };
        let metric = json!({
            "source": source, "method": method, "unit": "bytes", "scope": "process",
            "observation": {"status": "measured", "value": value}
        });
        db.execute(
            "UPDATE trials SET record = json_set(record, '$.metrics.memory.physical_footprint', json(?1))
             WHERE run_id = ?2 AND trial_id = ?3",
            rusqlite::params![metric.to_string(), run.run_id, trial.trial_id],
        ).unwrap();
    }
}

#[test]
fn quantized_providers_refuse_unverified_evidence() {
    run_engine_fixture("execute::klein_tests::quantized_tests::quantized_refusal_fixture");
}

#[test]
#[ignore = "spawned by the quantization refusal test with temporary roots"]
fn quantized_refusal_fixture() {
    let root = PathBuf::from(std::env::var_os("FIXTURE_ROOT").unwrap());
    let source = local_suite(KLEIN_U8).replace("rounds = 2", "rounds = 1");
    let (primary, providers) = source.split_once("[[providers]]").unwrap();
    let (engine, mflux) = providers.split_once("[[providers]]").unwrap();
    let only = |provider| format!("{primary}[[providers]]{provider}");

    for scenario in [
        "q8_wrong_weights",
        "q8_missing_denoiser",
        "q8_missing_optimization",
    ] {
        let (path, loaded) = load_fixture_suite(&root, only(engine));
        stage_engine_fixture(&loaded.suite.providers[0], 0, scenario);
        let (store, summary) = run(&root, &path, loaded, None);
        let record = store.show(&summary.run_id).unwrap();
        let failed = record.trials.last().unwrap();
        assert_eq!(failed.status, Status::SettingsMismatch);
        assert_eq!(failed.setting_mismatches[0].key, "precision");
        assert_eq!(failed.requested_settings["precision"], "u8");
        assert!(failed.effective_settings.as_ref().unwrap()["reported"].is_object());
        assert_eq!(failed.kind, TrialKind::ModelCold);
        assert_eq!(record.trials.len(), 2);
    }
    let (path, loaded) = load_fixture_suite(
        &root,
        only(engine).replace("fixture-store-u8", "fixture-store"),
    );
    stage_engine_fixture(&loaded.suite.providers[0], 0, "q8_good");
    let (store, summary) = run(&root, &path, loaded, None);
    assert_eq!(summary.status, RunStatus::Failed);
    assert_eq!(summary.failure.unwrap().status, Status::Unsupported);
    assert!(store.show(&summary.run_id).unwrap().trials.is_empty());
    drop(store);

    for (quantize, precision) in [
        (Some(json!(4)), "mlx.core.bfloat16"),
        (Some(Value::Null), "mlx.core.bfloat16"),
        (None, "mlx.core.bfloat16"),
        (Some(json!(8)), "mlx.core.float16"),
    ] {
        let (path, mut loaded) = load_fixture_suite(&root, only(mflux));
        stage_external_fixtures(&root, &mut loaded, ExternalModel::Klein);
        mflux_metadata(&root, quantize.clone(), precision);
        let (store, summary) = run(&root, &path, loaded, None);
        let run = store.show(&summary.run_id).unwrap();
        let failed = &run.trials[0];
        if let Some(quantize) = quantize {
            assert_eq!(failed.status, Status::SettingsMismatch);
            assert_eq!(failed.setting_mismatches[0].key, "precision");
            assert_eq!(
                failed.effective_settings.as_ref().unwrap()["reported"]["quantize"],
                quantize
            );
        } else {
            assert_eq!(failed.status, Status::MalformedOutput);
        }
        assert_eq!(failed.requested_settings["precision"], "u8");
        assert_eq!(run.trials.len(), 1);
    }
}
