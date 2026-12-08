use super::*;
use crate::{record::RunRecord, store::Store, suite::AdapterKind};
use serde_json::json;
use std::{fs, os::unix::fs::symlink};

const CASES: &str = include_str!("../../../../schemas/engine/v1/fixtures/evidence-bundle.json");
const NOTES: &[u8] =
    include_bytes!("../../../../schemas/engine/v1/fixtures/evidence/outputs/notes.txt");

fn bundle() -> (tempfile::TempDir, Value) {
    let dir = tempfile::tempdir().unwrap();
    put_output(dir.path());
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    (dir, cases[0]["instance"].clone())
}

fn put_output(root: &Path) {
    fs::create_dir(root.join("outputs")).unwrap();
    fs::write(root.join("outputs/notes.txt"), NOTES).unwrap();
}

fn write_manifest(root: &Path, document: &Value) {
    fs::write(root.join(MANIFEST), serde_json::to_vec(document).unwrap()).unwrap();
}

#[test]
fn published_fixtures_dispatch_validate_and_verify() {
    let (dir, _) = bundle();
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for case in cases {
        write_manifest(dir.path(), &case["instance"]);
        let result = verify(dir.path());
        let expected = case["valid"].as_bool().unwrap();
        assert_eq!(result.is_ok(), expected, "{}", case["label"]);
        if !expected {
            assert_eq!(
                result.unwrap_err().status,
                if case["label"] == "future-revision" {
                    "unsupported_bundle_revision"
                } else {
                    "invalid_bundle"
                }
            );
        }
    }
}

#[test]
fn closed_shapes_unique_members_and_mathematical_integers() {
    let (dir, mut document) = bundle();
    document["outputs"][0]["artifact"]["size_bytes"] = json!(NOTES.len() as f64);
    document["bundle_revision"] = json!(1.0);
    write_manifest(dir.path(), &document);
    assert!(verify(dir.path()).is_ok());

    document["measurements"][0]["observation"]["method"]["unknown"] = json!(true);
    write_manifest(dir.path(), &document);
    assert_eq!(verify(dir.path()).unwrap_err().status, "invalid_bundle");

    fs::write(
        dir.path().join(MANIFEST),
        br#"{"bundle_revision":1,"engine":{"dirty":false,"dirty":true}}"#,
    )
    .unwrap();
    let error = verify(dir.path()).unwrap_err();
    assert_eq!(error.status, "invalid_bundle");
    assert!(error.detail.contains("duplicate object member"));
}

#[test]
fn rejects_duplicate_ids_paths_and_portability_collisions_before_opening_outputs() {
    let (dir, original) = bundle();
    for path in [
        "outputs/notes.txt",
        "outputs/Notes.txt",
        "Outputs/other.txt",
        "outputs",
        "outputs/notes.txt/child",
        "BUNDLE.JSON",
        "bundle.json/child",
        "aux.txt",
        "outputs/COM1.log",
        "LPT9/f.txt",
        "outputs/end.\n",
    ] {
        let mut document = original.clone();
        let mut output = document["outputs"][0].clone();
        output["path"] = json!(path);
        output["artifact"]["id"] = json!("another-id");
        document["outputs"].as_array_mut().unwrap().push(output);
        write_manifest(dir.path(), &document);
        assert_eq!(
            verify(dir.path()).unwrap_err().status,
            "invalid_bundle",
            "{path}"
        );
    }

    let mut document = original.clone();
    let mut output = document["outputs"][0].clone();
    output["path"] = json!("outputs/distinct.txt");
    document["outputs"].as_array_mut().unwrap().push(output);
    write_manifest(dir.path(), &document);
    assert_eq!(
        verify(dir.path()).unwrap_err().detail,
        "duplicate artifact ID"
    );
}

#[test]
fn copied_fixture_detects_missing_tampered_and_substituted_outputs() {
    let (original, document) = bundle();
    write_manifest(original.path(), &document);
    let relocated = tempfile::tempdir().unwrap();
    put_output(relocated.path());
    fs::copy(
        original.path().join(MANIFEST),
        relocated.path().join(MANIFEST),
    )
    .unwrap();
    assert!(verify(relocated.path()).is_ok());
    let output = relocated.path().join("outputs/notes.txt");
    fs::write(&output, vec![b'X'; NOTES.len()]).unwrap();
    assert_eq!(
        verify(relocated.path()).unwrap_err().status,
        "integrity_failed"
    );
    fs::remove_file(&output).unwrap();
    assert_eq!(
        verify(relocated.path()).unwrap_err().status,
        "integrity_failed"
    );
    symlink(original.path().join("outputs/notes.txt"), &output).unwrap();
    assert_eq!(
        verify(relocated.path()).unwrap_err().status,
        "integrity_failed"
    );
    fs::remove_file(&output).unwrap();
    fs::remove_dir(relocated.path().join("outputs")).unwrap();
    symlink(
        original.path().join("outputs"),
        relocated.path().join("outputs"),
    )
    .unwrap();
    assert_eq!(
        verify(relocated.path()).unwrap_err().status,
        "integrity_failed"
    );
}

#[test]
fn non_engine_trials_report_the_missing_producer_identity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("data");
    let source = include_str!("../../../../schemas/benchmark/v2/fixtures/run.json");
    let suite = include_bytes!("../../../../schemas/benchmark/v1/fixtures/suite.toml");
    let mut run: RunRecord = serde_json::from_str(source).unwrap();
    let mut trial = run.trials.pop().unwrap();
    let block = run.block_results.pop().unwrap();
    let mut store = Store::writer(&root).unwrap();
    store.create(&run, suite, None).unwrap();
    store.begin_block(&run, &block, None).unwrap();
    for (offset, adapter) in [
        AdapterKind::Mock,
        AdapterKind::Mflux,
        AdapterKind::Diffusers,
    ]
    .into_iter()
    .enumerate()
    {
        trial.trial_id = offset as u32 + 1;
        trial.provenance.provider.adapter = adapter;
        store
            .commit_trial(&run, &block, &mut trial, None, &[])
            .unwrap();
    }
    drop(store);
    let destination = dir.path().join("bundle");
    for id in 1..=3 {
        let error = export(
            &root,
            &run.run_id,
            Selection::Trial(id),
            &destination,
            &|| false,
        )
        .unwrap_err();
        assert_eq!((error.code, error.status), (3, "unsupported"));
        assert!(error.detail.contains("provider-neutral producer identity"));
        assert!(!destination.exists());
    }
    let error = export(
        &root,
        &run.run_id,
        Selection::AllEligible,
        &destination,
        &|| false,
    )
    .unwrap_err();
    assert_eq!((error.code, error.status), (3, "unsupported"));
    assert!(!destination.exists());
}
