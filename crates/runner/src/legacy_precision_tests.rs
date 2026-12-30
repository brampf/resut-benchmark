use super::*;
use crate::{
    measurement::TrialMetrics,
    record::{EnginePhase, TrialRecord},
    reporting::{Selection, compare, report},
};
use resut_bench_adapters::{GenerationMeasurements, TrialMemory};
use serde_json::json;
use std::process::Command;

const RUN_FIXTURE: &str = include_str!("../../../schemas/benchmark/v2/fixtures/run.json");
const BUILDS: &str = include_str!("../../../suites/engine-klein-builds.toml");
const PRACTICAL: &str = include_str!("../../../suites/klein-4b-practical.toml");
const TRADE_OFF: &str = "Cross-precision trade-off · descriptive results only";
const MFLUX_THRESHOLDS: &str = "engine-mflux-klein-u8-pairings.toml";

fn save_legacy_run(root: &Path, source: String, thresholds: &Path) -> String {
    let source = source
        .replace("warmups = 1", "warmups = 0")
        .replace("repetitions = 5", "repetitions = 1")
        .replace("../../logs/gpu.lock", "unexpected-gpu.lock");
    let loaded = LoadedSuite::parse(source.into_bytes(), None).unwrap();
    let suite = &loaded.suite;
    let (threshold_file, _) = ThresholdFile::read(thresholds).unwrap();
    let commitment = threshold_file.commit().unwrap();
    let mut store = Store::writer(root).unwrap();
    let mut run: RunRecord = serde_json::from_str(RUN_FIXTURE).unwrap();
    run.run_id = store.new_id().unwrap();
    run.created_at_unix_ms = commitment.recorded_at_unix_ms + 1;
    run.status = RunStatus::InProgress;
    run.suite = artifact(&loaded.bytes);
    run.suite_source = root.join("unused/suites/legacy.toml");
    run.comparison_category = suite.comparison_category;
    run.host_policy = suite.host_policy.clone();
    run.schedule = suite.schedule();
    run.trials.clear();
    run.block_results.clear();
    for (provider, instance) in run.providers.iter_mut().zip(&suite.providers) {
        provider.instance_id.clone_from(&instance.id);
        provider.adapter = instance.adapter;
        provider.mode = instance.mode();
        provider.scenario_sha256 = None;
    }
    store
        .create(&run, &loaded.bytes, Some(&commitment))
        .unwrap();

    // Publish synthetic records through the store API without instantiating adapters.
    for (index, plan) in run.schedule.iter().enumerate() {
        let instance = suite
            .providers
            .iter()
            .find(|p| p.id == plan.instance_id)
            .unwrap();
        let provider = run
            .providers
            .iter()
            .find(|p| p.instance_id == plan.instance_id)
            .unwrap();
        let engine = instance.adapter == AdapterKind::ResutEngine;
        let mut block = begin_attempt(&mut store, &run, index, provider.mode).unwrap();
        let memory = || MemoryCounters {
            rss_bytes: Ok(50),
            footprint_bytes: Ok(if engine { 100 } else { 200 }),
        };
        if engine {
            block.lifetime_memory = Some(ProcessMemory::high_water(memory()));
        }
        for (slot_index, slot) in plan.trials.iter().enumerate() {
            let engine_phase = match (engine, &slot.kind) {
                (true, TrialKind::ProcessCold) => Some(EnginePhase::ProcessCold),
                (true, TrialKind::ModelCold) => Some(EnginePhase::ModelCold),
                (true, _) => Some(EnginePhase::Warm),
                (false, _) => None,
            };
            let mut settings = instance.request(&suite.workload, slot);
            if let Some(precision) = &instance.settings.precision {
                settings.insert("precision".into(), json!(precision));
                settings.insert("profile".into(), json!("optimized"));
            }
            let started = run.created_at_unix_ms + u64::from(slot.trial_id);
            let mut metrics = TrialMetrics::new(
                Some(GenerationMeasurements {
                    wall_time: Duration::from_millis(match engine_phase {
                        Some(EnginePhase::ModelCold) => 400,
                        Some(_) => 100,
                        None => 200,
                    }),
                    other_cpu_percent: Ok(0.0),
                    memory: TrialMemory::HighWater(memory()),
                }),
                provider.mode,
                suite.sample_interval_ms,
            );
            metrics.other_cpu_percent = None;
            let mut trial = TrialRecord {
                trial_id: slot.trial_id,
                instance_id: provider.instance_id.clone(),
                provider_build_id: provider.build_id.clone(),
                provider_job_id: None,
                round: plan.round,
                position: plan.position,
                block_attempt: block.attempt,
                block_trial_index: slot_index,
                kind: slot.kind,
                engine_phase,
                warmup_excluded: false,
                started_at_unix_ms: started,
                metrics,
                host_compromised: false,
                finished_at_unix_ms: started + 1,
                status: Status::Ok,
                failure: None,
                effective_settings: Some(settings.clone()),
                requested_settings: settings,
                setting_mismatches: Vec::new(),
                output: None,
                stderr: None,
                provenance: TrialProvenance {
                    suite_sha256: loaded.digest.clone(),
                    provider: provider.clone(),
                    output_source: None,
                },
            };
            store
                .commit_trial(&run, &block, &mut trial, None, &[])
                .unwrap();
            block.started_trials += 1;
        }
        let status = if index + 1 == run.schedule.len() {
            RunStatus::Complete
        } else {
            RunStatus::InProgress
        };
        store
            .finish_block(&run, &mut block, status, BlockStatus::Complete, None, &[])
            .unwrap();
    }
    run.run_id
}

#[test]
fn stored_precision_pairs_keep_their_reports_and_comparisons() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let thresholds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../suites/thresholds");
    let mixed_budget = thresholds.join("engine-klein.toml");
    let practical_budget = thresholds.join(MFLUX_THRESHOLDS);
    let practical_suite = PRACTICAL
        .split_once("[[providers]]\nid = \"diffusers\"")
        .unwrap()
        .0;
    let practical = save_legacy_run(
        root,
        practical_suite
            .replace("rounds = 3", "rounds = 2")
            .replace("precision = \"bf16\"", "precision = \"u8\"")
            .replace("profile = \"reference\"", "profile = \"optimized\"")
            .replace(
                "/resutd\"\n",
                "/resutd\"\nmodel_store = \"unavailable-store\"\n",
            ),
        &practical_budget,
    );
    let builds = super::suite_fixture::without_other_cpu_limit(BUILDS);
    let mixed = save_legacy_run(
        root,
        format!("{builds}\nprecision = \"u8\"\nmodel_store = \"unavailable-store\"\n"),
        &mixed_budget,
    );

    let reader = Store::reader(root).unwrap().unwrap();
    let compare_pair = |run: &str, baseline: &str, candidate: &str, path: &Path| {
        json!(
            compare(
                &reader,
                Selection::Within {
                    run: run.into(),
                    baseline: baseline.into(),
                    candidate: candidate.into(),
                },
                Some(path)
            )
            .unwrap()
        )
    };
    let trade_off = compare_pair(&mixed, "baseline", "candidate", &mixed_budget);
    assert_eq!(trade_off["comparison_label"], TRADE_OFF);
    assert_eq!(trade_off["baseline"]["workload"]["precision"], "bf16");
    assert_eq!(trade_off["candidate"]["workload"]["precision"], "u8");
    assert!(trade_off.get("verdict").is_none());
    let rows = trade_off["metrics"].as_array().unwrap();
    assert!(
        rows.iter()
            .any(|row| row["ratio_interval"] == json!([1.0, 1.0]))
    );
    assert!(rows.iter().all(|row| row.get("verdict").is_none()));

    let mut json_report = Vec::new();
    report(&reader, &mixed, false, &mut json_report).unwrap();
    let text: Value = serde_json::from_slice(&json_report).unwrap();
    assert!(
        text["comparability"]
            .as_array()
            .unwrap()
            .contains(&json!(TRADE_OFF))
    );
    assert!(text.get("verdict").is_none());
    let mut html = Vec::new();
    report(&reader, &mixed, true, &mut html).unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains(&format!("<li>{TRADE_OFF}</li>")));
    assert!(!html.to_ascii_lowercase().contains("verdict"));

    let paired = compare_pair(&practical, "engine", "mflux", &practical_budget);
    assert_eq!(
        paired["commitment"]["file"]["sha256"],
        "aaf612bf6ca70a046d58b88734ff130ffadb11987e956ca72261130939308125"
    );
    assert_eq!(paired["verdict"], "regressed");
    let rows = paired["metrics"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (phase, metric, baseline_phase, candidate_phase, ratio, verdict) in [
        (
            "practical_generation",
            "wall_time",
            Some("warm"),
            Some("per_invocation"),
            2.0,
            "regressed",
        ),
        (
            "practical_model_cold",
            "wall_time",
            Some("model_cold"),
            Some("per_invocation"),
            0.5,
            "improved",
        ),
        (
            "practical_block",
            "peak_physical_footprint",
            None,
            None,
            2.0,
            "regressed",
        ),
    ] {
        let row = rows.iter().find(|row| row["phase"] == phase).unwrap();
        assert_eq!(row["metric"], metric);
        assert_eq!(row["baseline_phase"].as_str(), baseline_phase);
        assert_eq!(row["candidate_phase"].as_str(), candidate_phase);
        assert_eq!(row["ratio_interval"], json!([ratio, ratio]));
        assert_eq!(row["verdict"], verdict);
    }
    json_report.clear();
    report(&reader, &practical, false, &mut json_report).unwrap();
    let text: Value = serde_json::from_slice(&json_report).unwrap();
    assert!(text.get("g2_comparison").is_none());

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "execute::legacy_precision_tests::resume_refuses_stored_u8",
        ])
        .env("RESUT_BENCH_DATA_ROOT", root)
        .env("RESUT_BENCH_TEST_LEGACY_RUN", practical)
        .env_remove("RESUT_BENCH_REAL")
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
}

#[test]
#[ignore = "spawned by the stored precision regression with a temporary run store"]
fn resume_refuses_stored_u8() {
    let id = std::env::var("RESUT_BENCH_TEST_LEGACY_RUN").unwrap();
    let error = resume(&id, None, &|| false).err().unwrap();
    assert_eq!(error.status, "invalid_suite");
    assert_eq!(
        error.detail,
        "new trials require precision = \"bf16\"; found \"u8\""
    );
    assert!(
        !data_root()
            .unwrap()
            .join("unused/suites/unexpected-gpu.lock")
            .exists()
    );
}
