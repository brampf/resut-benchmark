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
    assert!(!completed.excluded_from_statistics);
    assert!(completed.failure.is_none());
    assert_eq!(
        completed.host_after[0].violations,
        [Violation::MemoryPressure]
    );
    assert_eq!(run.trials.len(), 1);
    assert_eq!(run.trials[0].status, Status::Ok);
    assert!(!run.trials[0].host_compromised);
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
    assert!(!completed.excluded_from_statistics);
    assert!(completed.failure.is_none());
    assert_eq!(
        completed.host_after[0].violations,
        [Violation::MemoryPressure]
    );
    assert_eq!(run.trials.len(), 2);
    assert!(
        run.trials
            .iter()
            .all(|trial| trial.status == Status::Ok && !trial.host_compromised)
    );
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

struct FakeAssertions {
    held: std::cell::RefCell<BTreeSet<u32>>,
    released: std::cell::RefCell<Vec<u32>>,
    system: Vec<Option<bool>>,
    calls: std::cell::Cell<usize>,
    deny_idle: bool,
}

impl FakeAssertions {
    fn new(system: Vec<Option<bool>>) -> Self {
        Self {
            held: Default::default(),
            released: Default::default(),
            system,
            calls: Default::default(),
            deny_idle: false,
        }
    }

    fn assert_released(&self, expected: &[u32]) {
        assert!(self.held.borrow().is_empty());
        assert_eq!(&*self.released.borrow(), expected);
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
        assert!(self.held.borrow_mut().insert(id));
        Ok(id)
    }

    fn release(&self, id: u32) {
        assert!(self.held.borrow_mut().remove(&id));
        self.released.borrow_mut().push(id);
    }

    fn system_display(&self) -> io::Result<bool> {
        assert!(self.held.borrow().contains(&1));
        let index = self.calls.get();
        self.calls.set(index + 1);
        self.system[index].ok_or_else(|| io::Error::other("system display status unreadable"))
    }

    fn active(&self, id: u32) -> io::Result<bool> {
        Ok(self.held.borrow().contains(&id))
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
    assert_eq!(assertions.calls.get(), 5);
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
