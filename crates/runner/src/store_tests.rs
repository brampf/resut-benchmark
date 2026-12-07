use super::*;
use std::{
    os::unix::process::ExitStatusExt,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

const SUITE: &[u8] = include_bytes!("../../../schemas/benchmark/v1/fixtures/suite.toml");
const RUN: &str = include_str!("../../../schemas/benchmark/v2/fixtures/run.json");
const FIRST: &[u8] = b"resut benchmark mock\n";
const SECOND: &[u8] = b"unique object at the file-to-SQLite commit boundary";

fn fixture() -> (RunRecord, TrialRecord) {
    let mut run: RunRecord = serde_json::from_str(RUN).unwrap();
    let trial = run.trials.pop().unwrap();
    (run, trial)
}

#[test]
fn crash_after_object_rename_and_before_sqlite_commit_can_retry() {
    let executable = env::current_exe().unwrap();
    let root = Builder::new()
        .prefix("m2-atomic-")
        .tempdir_in(executable.parent().unwrap())
        .unwrap();
    let (mut run, mut first) = fixture();
    let mut block = run.block_results.pop().unwrap();
    let mut writer = Store::writer(root.path()).unwrap();
    writer.create(&run, SUITE, None).unwrap();
    writer.begin_block(&run, &block, None).unwrap();
    writer
        .commit_trial(&run, &block, &mut first, Some(FIRST), &[])
        .unwrap();
    block.started_trials = 2;
    writer.save_attempt(&run, &block).unwrap();
    drop(writer);

    let mut child = CrashChild(
        Command::new(executable)
            .args(["--exact", "store::tests::pending_commit_child", "--ignored"])
            .env("RESUT_BENCH_DATA_ROOT", root.path())
            .env("RESUT_BENCH_TEST_PENDING_COMMIT", "1")
            .env_remove("RESUT_BENCH_OBJECT_LIMIT_BYTES")
            .spawn()
            .unwrap(),
    );
    let ready = root.path().join("at-commit");
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ready.exists() {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "child exited before pending commit"
        );
        assert!(Instant::now() < deadline, "pending commit never reached");
        thread::sleep(Duration::from_millis(5));
    }
    let pending = root.path().join("store/objects").join(hash(SECOND));
    assert_eq!(
        fs::read(&pending).unwrap(),
        SECOND,
        "file is visible before commit"
    );
    let reader = Store::reader(root.path()).unwrap().unwrap();
    assert_eq!(reader.show(&run.run_id).unwrap().trials.len(), 1);
    drop(reader);
    child.0.kill().unwrap();
    assert_eq!(child.0.wait().unwrap().signal(), Some(libc::SIGKILL));
    assert!(
        pending.is_file(),
        "crash left a published but unindexed object"
    );

    let mut writer = Store::writer(root.path()).unwrap();
    assert!(!pending.exists());
    let after_crash = writer.show(&run.run_id).unwrap();
    assert_eq!(after_crash.trials.len(), 1);
    assert_eq!(
        serde_json::to_value(&after_crash.trials[0]).unwrap(),
        serde_json::to_value(first).unwrap()
    );

    let (_, mut retry) = fixture();
    retry.trial_id = 2;
    retry.block_trial_index = 1;
    writer
        .commit_trial(&run, &block, &mut retry, Some(SECOND), &[])
        .unwrap();
    assert!(
        writer
            .commit_trial(&run, &block, &mut retry, Some(SECOND), &[])
            .is_err()
    );
    let recovered = writer.show(&run.run_id).unwrap();
    assert_eq!(recovered.trials.len(), 2);
    assert_eq!(
        writer
            .read_object(recovered.trials[1].output.as_ref().unwrap())
            .unwrap(),
        SECOND
    );
}

#[test]
#[ignore = "subprocess fixture killed just before commit by the crash test"]
fn pending_commit_child() {
    if env::var_os("RESUT_BENCH_TEST_PENDING_COMMIT").is_none() {
        return;
    }
    let root = data_override().unwrap().expect("test data root");
    let (run, mut trial) = fixture();
    trial.trial_id = 2;
    trial.block_trial_index = 1;
    let mut writer = Store::writer(&root).unwrap();
    let active = writer.show(&run.run_id).unwrap();
    let block = &active.block_results[0];
    writer.before_commit = Some(|| {
        File::create_new(data_override().unwrap().unwrap().join("at-commit")).unwrap();
        loop {
            thread::park();
        }
    });
    writer
        .commit_trial(&run, block, &mut trial, Some(SECOND), &[])
        .unwrap();
    panic!("expected parent to kill held transaction");
}

struct CrashChild(Child);
impl Drop for CrashChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
