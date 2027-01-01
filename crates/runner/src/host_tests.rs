use super::*;
use crate::{
    host::{Competitor, HostSnapshot, Level, Violation, snapshot},
    measurement::{Source, TrialMetrics, Unit},
    power::AssertionKind,
};
use resut_bench_adapters::OwnedProcess;
use serde_json::json;
use std::{collections::VecDeque, fs, io, time::Duration};

struct Script(VecDeque<HostSnapshot>);

impl HostProbe for Script {
    fn snapshot(
        &mut self,
        policy: &crate::suite::HostPolicy,
        owned: &[OwnedProcess],
    ) -> HostSnapshot {
        assert_eq!(policy.competing_process_names, ["mock-provider"]);
        assert!(owned.is_empty(), "clean teardown leaves no owned processes");
        self.0.pop_front().expect("unexpected host probe")
    }
}

fn state(violation: Option<Violation>) -> HostSnapshot {
    let bad = |kind| violation == Some(kind);
    HostSnapshot {
        observed_at_unix_ms: now().unwrap(),
        pressure: snapshot(
            Ok(if bad(Violation::MemoryPressure) {
                Level::Warning
            } else {
                Level::Normal
            }),
            Unit::Level,
            Source::MemorystatusPressureSysctl,
        ),
        free_memory: snapshot(
            Ok(if bad(Violation::FreeMemory) { 14 } else { 15 }),
            Unit::Percent,
            Source::MemorystatusGetLevel,
        ),
        swap_used: snapshot(
            Ok(if bad(Violation::SwapGrowth) {
                100 + 512 * 1024 * 1024 + 1
            } else {
                100
            }),
            Unit::Bytes,
            Source::SwapUsageSysctl,
        ),
        thermal: snapshot(
            Ok(if bad(Violation::ThermalWarning) {
                Level::Warning
            } else {
                Level::Normal
            }),
            Unit::Level,
            Source::IopmThermalWarningLevel,
        ),
        active_competitors: None,
        power_assertions: None,
        competitors: snapshot(
            Ok(if bad(Violation::CompetingProcesses) {
                vec![Competitor {
                    pid: 1234,
                    name: "mock-provider".into(),
                }]
            } else {
                Vec::new()
            }),
            Unit::ProcessList,
            Source::LibprocProcessNames,
        ),
    }
}

fn run_with(snapshots: Vec<HostSnapshot>, action: &str, window_ms: u32) -> RunRecord {
    run_with_power(snapshots, action, window_ms, false, &MacAssertions)
}

fn run_with_power(
    snapshots: Vec<HostSnapshot>,
    action: &str,
    window_ms: u32,
    keep_awake: bool,
    assertions: &dyn AssertionApi,
) -> RunRecord {
    let executable = std::env::current_exe().unwrap();
    let target = executable.parent().unwrap().parent().unwrap();
    let mock = target.join("mock-provider");
    let temp = tempfile::Builder::new()
        .prefix("m3-host-")
        .tempdir_in(target)
        .unwrap();
    let suite_path = temp.path().join("suite.toml");
    fs::write(
        &suite_path,
        format!(
            r#"
suite_revision = 1
comparison_category = "regression"
rounds = 2
warmups = 0
repetitions = 1
[workload]
model = "test"
model_revision = "v1"
prompts = ["host controls"]
seeds = [42]
width = 16
height = 16
steps = 1
scheduler = "mock"
precision = "mock"
[host_policy]
keep_awake = {keep_awake}
competing_process_names = ["mock-provider"]
on_recovery_failure = "{action}"
recovery_timeout_ms = {window_ms}
[[providers]]
id = "test"
adapter = "mock"
executable = {mock:?}
"#
        ),
    )
    .unwrap();
    let mut store = Store::writer(&temp.path().join("data")).unwrap();
    let mut probe = Script(snapshots.into());
    let summary = start_run(
        &mut store,
        LoadedSuite::read(&suite_path, None).unwrap(),
        &suite_path,
        None,
        &mut probe,
        assertions,
        &|| false,
    )
    .unwrap();
    assert!(
        probe.0.is_empty(),
        "expected all host snapshots to be recorded"
    );
    store.show(&summary.run_id).unwrap()
}

#[test]
fn each_host_violation_refuses_or_compromises_the_next_block() {
    for violation in [
        Violation::MemoryPressure,
        Violation::FreeMemory,
        Violation::SwapGrowth,
        Violation::ThermalWarning,
        Violation::CompetingProcesses,
    ] {
        let healthy = || state(None);
        let unhealthy = || state(Some(violation));
        let before_next = vec![healthy(), healthy(), healthy(), unhealthy()];
        let run = run_with(before_next.clone(), "refuse", 0);
        assert_eq!(run.status, RunStatus::HostRefused);
        assert_eq!(run.trials.len(), 1);
        assert!(!run.trials[0].host_compromised);
        let blocked = &run.block_results[1];
        assert_eq!(blocked.status, BlockStatus::HostRefused);
        assert_eq!(blocked.started_trials, 0);
        assert_eq!(blocked.host_before[0].violations, [violation]);
        assert!(blocked.host_after.is_empty());

        let mut compromised = before_next;
        compromised.push(healthy());
        let run = run_with(compromised, "compromised", 0);
        assert_eq!(run.status, RunStatus::Complete);
        assert_eq!(run.trials.len(), 2);
        assert!(!run.trials[0].host_compromised);
        assert!(run.trials[1].host_compromised);
        assert_eq!(run.block_results[1].status, BlockStatus::Compromised);
        assert!(run.block_results[1].excluded_from_statistics);
    }
}

#[test]
fn recovery_after_teardown_uses_the_run_baseline_and_allows_next_block() {
    let run = run_with(
        vec![
            state(None),
            state(None),
            state(Some(Violation::SwapGrowth)),
            state(None),
            state(None),
            state(None),
        ],
        "refuse",
        1_000,
    );
    let after = &run.block_results[0].host_after[0];
    assert!(
        after.initial.swap_used.value().unwrap() > run.host_baseline.swap_used.value().unwrap()
    );
    assert_eq!(
        after.final_snapshot.as_ref().unwrap().swap_used.value(),
        run.host_baseline.swap_used.value()
    );
    assert!(after.violations.is_empty());
    assert_eq!(run.status, RunStatus::Complete);
    assert_eq!(run.finished_blocks, 2);
    assert!(run.trials.iter().all(|trial| !trial.host_compromised));
}

#[test]
fn failed_teardown_under_refuse_preserves_completed_block_and_stops_before_next() {
    let run = run_with(
        vec![
            state(None),
            state(None),
            state(Some(Violation::MemoryPressure)),
        ],
        "refuse",
        0,
    );
    assert_eq!(run.status, RunStatus::HostRefused);
    assert!(run.failure.is_some());
    assert_eq!(run.finished_blocks, 1);
    assert_eq!(run.block_results.len(), 1, "next block has no attempt");
    let completed = &run.block_results[0];
    assert_eq!(completed.status, BlockStatus::Complete);
    assert!(completed.excluded_from_statistics);
    assert!(completed.failure.is_none());
    assert_eq!(
        completed.host_after[0].violations,
        [Violation::MemoryPressure]
    );
    assert_eq!(run.trials.len(), 1);
    assert_eq!(run.trials[0].status, Status::Ok);
    assert!(run.trials[0].host_compromised);
    assert!(run.trials[0].output.is_some());
}

#[test]
fn failed_final_teardown_screen_under_refuse_preserves_complete_run() {
    let run = run_with(
        vec![
            state(None),
            state(None),
            state(None),
            state(None),
            state(Some(Violation::MemoryPressure)),
        ],
        "refuse",
        0,
    );
    assert_eq!(run.status, RunStatus::Complete);
    assert!(run.failure.is_none());
    assert_eq!(run.finished_blocks, 2);
    assert_eq!(run.block_results.len(), 2);
    let completed = &run.block_results[1];
    assert_eq!(completed.status, BlockStatus::Complete);
    assert!(completed.excluded_from_statistics);
    assert!(completed.failure.is_none());
    assert_eq!(
        completed.host_after[0].violations,
        [Violation::MemoryPressure]
    );
    assert_eq!(run.trials.len(), 2);
    assert!(
        run.trials
            .iter()
            .all(|trial| trial.status == Status::Ok && trial.output.is_some())
    );
    assert!(!run.block_results[0].excluded_from_statistics);
    assert!(!run.trials[0].host_compromised);
    assert!(run.trials[1].host_compromised);
}

#[test]
fn failed_teardown_under_compromised_still_qualifies_committed_trials() {
    let run = run_with(
        vec![
            state(None),
            state(None),
            state(Some(Violation::MemoryPressure)),
            state(None),
            state(None),
        ],
        "compromised",
        0,
    );
    assert_eq!(run.status, RunStatus::Complete);
    assert_eq!(run.finished_blocks, 2);
    assert_eq!(run.trials.len(), 2);
    assert!(run.trials[0].host_compromised);
    assert!(!run.trials[1].host_compromised);
    assert_eq!(run.block_results[0].status, BlockStatus::Compromised);
    assert!(run.block_results[0].excluded_from_statistics);
    assert_eq!(
        run.block_results[0].host_after[0].violations,
        [Violation::MemoryPressure]
    );
}

#[test]
fn unavailable_host_and_memory_observations_keep_their_reason() {
    let mut withheld = state(None);
    withheld.swap_used = snapshot(
        Err(io::Error::from_raw_os_error(libc::EPERM)),
        Unit::Bytes,
        Source::SwapUsageSysctl,
    );
    let run = run_with(vec![withheld; 5], "refuse", 0);
    let doc = json!(run);
    for snapshot in [
        &doc["host_baseline"],
        &doc["block_results"][0]["host_after"][0]["initial"],
    ] {
        let swap = &snapshot["swap_used"]["observation"];
        assert_eq!(swap["status"], "unavailable");
        assert!(swap["value"].is_null());
        assert!(
            swap["reason"]
                .as_str()
                .unwrap()
                .contains("Operation not permitted")
        );
    }
    let metric = json!(TrialMetrics::new(
        Some(resut_bench_adapters::GenerationMeasurements {
            wall_time: Duration::from_millis(20),
            other_cpu_percent: Ok(0.0),
            memory: resut_bench_adapters::TrialMemory::HighWater(MemoryCounters {
                rss_bytes: Ok(17),
                footprint_bytes: Err("kernel withheld footprint".into()),
            }),
        }),
        Mode::PerInvocation,
        10
    ));
    assert_eq!(metric["memory"]["rss"]["observation"]["value"], 17);
    assert_eq!(
        metric["memory"]["physical_footprint"]["observation"],
        json!({
            "status": "unavailable", "value": null, "reason": "kernel withheld footprint"
        })
    );
}

pub(super) struct FakeAssertions {
    held: std::sync::Mutex<BTreeSet<u32>>,
    released: std::sync::Mutex<Vec<u32>>,
    system: Vec<Option<bool>>,
    calls: std::sync::atomic::AtomicUsize,
    deny_idle: bool,
}

impl FakeAssertions {
    pub(super) fn new(system: Vec<Option<bool>>) -> Self {
        Self {
            held: Default::default(),
            released: Default::default(),
            system,
            calls: Default::default(),
            deny_idle: false,
        }
    }

    fn assert_released(&self, expected: &[u32]) {
        assert!(self.held.lock().unwrap().is_empty());
        assert_eq!(&*self.released.lock().unwrap(), expected);
    }
}

impl AssertionApi for FakeAssertions {
    fn create(&self, kind: AssertionKind) -> io::Result<u32> {
        let id = match kind {
            AssertionKind::Display => 1,
            AssertionKind::IdleSystem if self.deny_idle => {
                return Err(io::Error::other("idle assertion denied"));
            }
            AssertionKind::IdleSystem => 2,
        };
        assert!(self.held.lock().unwrap().insert(id));
        Ok(id)
    }

    fn release(&self, id: u32) {
        assert!(self.held.lock().unwrap().remove(&id));
        self.released.lock().unwrap().push(id);
    }

    fn system_display(&self) -> io::Result<bool> {
        assert!(self.held.lock().unwrap().contains(&1));
        let index = self
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.system[index].ok_or_else(|| io::Error::other("system display status unreadable"))
    }

    fn active(&self, id: u32) -> io::Result<bool> {
        Ok(self.held.lock().unwrap().contains(&id))
    }
}

#[test]
fn keep_awake_assertions_are_held_through_every_boundary_and_released_after_success() {
    let assertions = FakeAssertions::new(vec![Some(true); 5]);
    let run = run_with_power(vec![state(None); 5], "refuse", 0, true, &assertions);
    assert_eq!(run.status, RunStatus::Complete);
    assert!(run.host_baseline.power_verified());
    let doc = json!(run);
    for snapshot in std::iter::once(&doc["host_baseline"]).chain(
        doc["block_results"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|block| {
                [
                    &block["host_before"][0]["initial"],
                    &block["host_after"][0]["initial"],
                ]
            }),
    ) {
        for field in ["system_display", "runner_display", "runner_idle_system"] {
            assert_eq!(
                snapshot["power_assertions"][field],
                json!({"status":"measured","value":true})
            );
        }
    }
    assert_eq!(
        assertions.calls.load(std::sync::atomic::Ordering::Relaxed),
        5
    );
    assertions.assert_released(&[1, 2]);
}

#[test]
fn keep_awake_refuses_and_releases_when_baseline_is_off_or_unreadable() {
    for value in [Some(false), None] {
        let assertions = FakeAssertions::new(vec![value]);
        let run = run_with_power(vec![state(None)], "refuse", 0, true, &assertions);
        assert_eq!(run.status, RunStatus::HostRefused);
        assert!(run.failure.as_ref().unwrap().detail.contains("baseline"));
        assert!(run.providers.is_empty() && run.trials.is_empty());
        let observation = &json!(run)["host_baseline"]["power_assertions"]["system_display"];
        let expected = match value {
            Some(false) => json!({"status":"measured","value":false}),
            None => {
                json!({"status":"unavailable","value":null,"reason":"system display status unreadable"})
            }
            _ => unreachable!(),
        };
        assert_eq!(observation, &expected);
        assertions.assert_released(&[1, 2]);
    }
}

#[test]
fn a_partial_acquisition_is_recorded_and_released_on_refusal() {
    let mut assertions = FakeAssertions::new(vec![Some(true)]);
    assertions.deny_idle = true;
    let run = run_with_power(vec![state(None)], "refuse", 0, true, &assertions);
    assert_eq!(run.status, RunStatus::HostRefused);
    assert_eq!(
        json!(run)["host_baseline"]["power_assertions"]["runner_idle_system"],
        json!({"status":"unavailable","value":null,"reason":"idle assertion denied"})
    );
    assertions.assert_released(&[1]);
}

#[test]
fn losing_the_display_assertion_refuses_block_admission() {
    let assertions = FakeAssertions::new(vec![Some(true), Some(false)]);
    let run = run_with_power(vec![state(None); 2], "refuse", 0, true, &assertions);
    assert_eq!(run.status, RunStatus::HostRefused);
    assert!(run.trials.is_empty());
    assert_eq!(
        run.block_results[0].host_before[0].violations,
        [Violation::PowerAssertions]
    );
    assertions.assert_released(&[1, 2]);
}

struct StudyHost {
    boundaries: usize,
    last_sample_ms: u128,
}

const SWAP_PEAK: u64 = 512 * 1024 * 1024 + 1;

impl HostProbe for StudyHost {
    fn snapshot(
        &mut self,
        _policy: &crate::suite::HostPolicy,
        owned: &[OwnedProcess],
    ) -> HostSnapshot {
        assert!(owned.is_empty());
        self.boundaries += 1;
        state((self.boundaries == 3).then_some(Violation::SwapGrowth))
    }

    fn memory_sample(&mut self, start: std::time::Instant) -> host::MemorySample {
        let elapsed_ms = start.elapsed().as_millis();
        let over_limit = self.boundaries == 3
            || self.boundaries == 2 && (elapsed_ms >= 100 || self.last_sample_ms >= 100);
        self.last_sample_ms = elapsed_ms;
        let mut sample = state(over_limit.then_some(Violation::SwapGrowth));
        if over_limit {
            sample.pressure = state(Some(Violation::MemoryPressure)).pressure;
            sample.free_memory = state(Some(Violation::FreeMemory)).free_memory;
        }
        host::MemorySample::from_snapshot(sample, start)
    }
}

#[test]
fn study_preserves_failed_recovery_continues_and_reports_only_host_evidence() {
    let binary = std::env::current_exe().unwrap();
    let target = binary.parent().unwrap().parent().unwrap();
    let mock = target.join("mock-provider");
    let temp = tempfile::tempdir_in(target).unwrap();
    let path = temp.path().join("suite.toml");
    let scenario = temp.path().join("scenario.json");
    fs::write(&scenario, r#"{"speed_factor":0.004}"#).unwrap();
    fs::write(
        &path,
        format!(
            r#"
suite_revision = 1
comparison_category = "regression"
rounds = 3
warmups = 0
repetitions = 1
cooperating_lock = "fixture.lock"
[workload]
model = "test"
model_revision = "v1"
prompts = ["host controls"]
seeds = [42]
width = 16
height = 16
steps = 1
scheduler = "mock"
precision = "mock"
[host_policy]
on_recovery_failure = "record"
recovery_timeout_ms = 25
study_sample_interval_ms = 250
maximum_other_cpu_percent = 0.0
[[providers]]
id = "test"
adapter = "mock"
executable = {mock:?}
[providers.settings]
scenario = {scenario:?}
"#
        ),
    )
    .unwrap();
    let mut store = Store::writer(&temp.path().join("data")).unwrap();
    let summary = start_run(
        &mut store,
        LoadedSuite::read(&path, None).unwrap(),
        &path,
        None,
        &mut StudyHost {
            boundaries: 0,
            last_sample_ms: 0,
        },
        &MacAssertions,
        &|| false,
    )
    .unwrap();
    assert_eq!(summary.status, RunStatus::Complete);
    assert_eq!(summary.study_label, Some(STUDY_LABEL));
    let run = store.show(&summary.run_id).unwrap();
    let schema = serde_json::from_str(include_str!(
        "../../../schemas/benchmark/v7/run.schema.json"
    ))
    .unwrap();
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(&json!(run))
        .unwrap();
    assert_eq!(run.study_label.as_deref(), Some(STUDY_LABEL));
    assert_eq!(run.finished_blocks, 3);
    assert_eq!(run.trials.len(), 3);
    for trial in &run.trials {
        assert!(trial.metrics.other_cpu_percent.is_some());
        assert!(trial.other_cpu_exclusion(&run).is_none());
    }
    assert!(
        run.block_results
            .iter()
            .all(|block| block.excluded_from_statistics)
    );
    let first = &run.block_results[0];
    assert!(first.host_samples.len() >= 3);
    assert_eq!(*first.host_samples[0].swap_used.value().unwrap(), 100);
    assert_eq!(
        *first.host_samples[1].swap_used.value().unwrap(),
        SWAP_PEAK + 100
    );
    assert!(first.host_samples[1].elapsed_ms >= 250);
    assert!(
        first
            .host_samples
            .windows(2)
            .all(|pair| pair[0].elapsed_ms <= pair[1].elapsed_ms)
    );
    assert!(
        first
            .host_samples
            .iter()
            .all(|sample| sample.observed_at_unix_ms > 0)
    );
    let recovery = first.recovery.as_ref().unwrap();
    assert_eq!(recovery.outcome, host::RecoveryOutcome::WindowExpired);
    assert_eq!(recovery.time_to_recovery_ms, None);
    assert!(recovery.elapsed_ms >= 25);
    assert!(recovery.samples.len() >= 3);
    assert_eq!(first.host_after[0].violations, [Violation::SwapGrowth]);

    let replay_policy = temp.path().join("policy.toml");
    fs::write(&replay_policy, format!(
        "maximum_swap_increase_bytes = {SWAP_PEAK}\nminimum_free_memory_percent = 14\nrecovery_timeout_ms = 25\n"
    )).unwrap();
    let policy = crate::study::RecoveryPolicy::read(&replay_policy).unwrap();
    let analysis =
        crate::study::analyze(&store, std::slice::from_ref(&run.run_id), Some(policy)).unwrap();
    let table = &analysis["tables"][0];
    assert_eq!(analysis["label"], STUDY_LABEL);
    assert_eq!(table["repeatability"]["pattern"], "mixed");
    assert_eq!(
        table["replay_repeatability"]["pattern"],
        "repeated_recovery"
    );
    let first = &table["blocks"][0];
    assert_eq!(first["peak_swap_growth_bytes"], SWAP_PEAK);
    assert_eq!(
        first["post_teardown_swap_delta_from_baseline_bytes"],
        SWAP_PEAK
    );
    assert_eq!(first["minimum_free_memory_percent"], 14);
    assert_eq!(first["maximum_pressure"], "warning");
    assert_eq!(first["recovered"], false);
    assert_eq!(first["replay"]["recovered"], true);
    assert_eq!(table["blocks"][1]["preceding_instance"], "test");
    assert!(table["blocks"][1]["time_to_recovery_ms"].as_u64().unwrap() < 25);

    let mut report = Vec::new();
    crate::reporting::report(&store, &run.run_id, false, &mut report).unwrap();
    let report: Value = serde_json::from_slice(&report).unwrap();
    assert!(report.get("summaries").is_none());
    assert_eq!(report["label"], STUDY_LABEL);
    let error = crate::reporting::compare(
        &store,
        crate::reporting::Selection::Within {
            run: run.run_id,
            baseline: "a".into(),
            candidate: "b".into(),
        },
        Some(&temp.path().join("absent.toml")),
    )
    .err()
    .unwrap();
    assert_eq!(error.status, "invalid_comparison");
    assert_eq!(error.detail, STUDY_LABEL);
}

#[test]
fn study_recovery_times_use_swap_and_free_memory_and_keep_the_polling_series() {
    struct Polls {
        state: HostSnapshot,
        polling: VecDeque<HostSnapshot>,
    }
    impl HostProbe for Polls {
        fn snapshot(
            &mut self,
            _policy: &crate::suite::HostPolicy,
            _owned: &[OwnedProcess],
        ) -> HostSnapshot {
            self.state = self
                .polling
                .pop_front()
                .unwrap_or_else(|| self.state.clone());
            self.state.clone()
        }
        fn memory_sample(&mut self, start: std::time::Instant) -> host::MemorySample {
            host::MemorySample::from_snapshot(self.state.clone(), start)
        }
    }

    let normal = state(None);
    let over = state(Some(Violation::SwapGrowth));
    let low = state(Some(Violation::FreeMemory));
    let policy = crate::suite::HostPolicy {
        on_recovery_failure: RecoveryFailure::Record,
        study_sample_interval_ms: Some(250),
        recovery_timeout_ms: 900,
        ..Default::default()
    };
    let mut immediate = Polls {
        state: normal.clone(),
        polling: VecDeque::new(),
    };
    let (_, recovery) = host::study_recovery(
        &mut immediate,
        &policy,
        &[],
        &normal,
        &|| false,
        std::time::Instant::now(),
    );
    assert_eq!(recovery.outcome, host::RecoveryOutcome::Recovered);
    assert_eq!(recovery.time_to_recovery_ms, Some(0));

    let mut slow = Polls {
        state: over,
        polling: [low, normal.clone()].into(),
    };
    let (screen, recovery) = host::study_recovery(
        &mut slow,
        &policy,
        &[],
        &normal,
        &|| false,
        std::time::Instant::now(),
    );
    assert_eq!(recovery.outcome, host::RecoveryOutcome::Recovered);
    assert!(recovery.time_to_recovery_ms.unwrap() >= 250);
    assert_eq!(recovery.samples.len(), 3);
    assert_eq!(recovery.samples[1].free_memory.value(), Some(&14));
    assert_eq!(recovery.samples[2].free_memory.value(), Some(&15));
    assert!(screen.violations.is_empty());
}
