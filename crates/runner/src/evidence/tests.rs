use super::*;
use crate::{
    record::{OutputSource, RunRecord},
    store::Store,
    suite::AdapterKind,
};
use serde_json::json;
use std::{fs, os::unix::fs::symlink};

const CASES: &str = include_str!("../../../../schemas/engine/v1/fixtures/evidence-bundle.json");
const NOTES: &[u8] =
    include_bytes!("../../../../schemas/engine/v1/fixtures/evidence/outputs/notes.txt");
const CASES_V2: &str = include_str!("../../../../schemas/engine/v2/fixtures/revision-2.json");
const NOTES_V2: &[u8] = include_bytes!("../../../../schemas/engine/v2/fixtures/outputs/notes.txt");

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
    for (cases, notes, schema, revision) in [(CASES, NOTES, &*V1, 1), (CASES_V2, NOTES_V2, &*V2, 2)]
    {
        fs::write(dir.path().join("outputs/notes.txt"), notes).unwrap();
        for case in serde_json::from_str::<Vec<Value>>(cases).unwrap() {
            let instance = &case["instance"];
            let expected = case["valid"].as_bool().unwrap();
            assert_eq!(schema.is_valid(instance), expected, "{}", case["label"]);
            write_manifest(dir.path(), instance);
            let result = verify(dir.path());
            if expected {
                assert_eq!(result.unwrap()["bundle_revision"], revision);
            } else {
                // The v1-only “future-revision” fixture declares 2 and
                // fails the v2 shape now that this reader supports it.
                assert_eq!(
                    result.unwrap_err().status,
                    "invalid_bundle",
                    "{}",
                    case["label"]
                );
            }
        }
    }
    write_manifest(dir.path(), &json!({"bundle_revision":3}));
    let error = verify(dir.path()).unwrap_err();
    assert_eq!(
        (error.code, error.status),
        (3, "unsupported_bundle_revision")
    );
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
fn missing_supported_identity_or_verified_output_refuses_export() {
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

#[test]
fn external_exports_use_stored_versions_pins_and_pixel_data() {
    const PNG: &[u8] = include_bytes!("../../../../tests/fixtures/klein/solid-512.png");
    const TEXT: &[u8] = b"\0\0\0\x1btEXtComment\0fake token: fixture\x5e\x9a\xbd\x32";
    let mut with_metadata = PNG[..33].to_vec();
    with_metadata.extend_from_slice(TEXT);
    with_metadata.extend_from_slice(&PNG[33..]);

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
    let effective = trial.effective_settings.as_mut().unwrap();
    effective.insert("model".into(), json!("example/synthetic-model"));
    effective.insert("model_revision".into(), json!("a".repeat(40)));
    let cases = [
        (AdapterKind::Mflux, "mflux", "9.1.0", &with_metadata[..]),
        (AdapterKind::Diffusers, "diffusers", "9.2.0", PNG),
    ];
    for (index, (adapter, package, version, bytes)) in cases.iter().enumerate() {
        trial.trial_id = index as u32 + 1;
        trial.provider_build_id = format!("{package} {version}");
        let provider = &mut trial.provenance.provider;
        provider.adapter = *adapter;
        provider.build_id.clone_from(&trial.provider_build_id);
        provider.klein_pins = (*adapter == AdapterKind::Mflux).then(|| {
            json!({
                "mflux_cli_sha256": "1".repeat(64), "python_sha256": "a".repeat(64),
                "entry_point_sha256": null,
            })
        });
        trial.provenance.output_source = Some(OutputSource::KleinDecodedPng);
        store
            .commit_trial(&run, &block, &mut trial, Some(bytes), &[])
            .unwrap();
    }
    // A verified PNG from a completed block with failed recovery is still stored.
    let mut excluded = block.clone();
    excluded.block_index = 3;
    excluded.first_trial_id = 9;
    let mut after = excluded.host_before[0].clone();
    after
        .violations
        .push(crate::host::Violation::MemoryPressure);
    excluded.host_after.push(after);
    trial.trial_id = 9;
    trial.round = 1;
    trial.position = 1;
    store.begin_block(&run, &excluded, None).unwrap();
    store
        .commit_trial(&run, &excluded, &mut trial, Some(PNG), &[])
        .unwrap();
    store
        .finish_block(
            &run,
            &mut excluded,
            crate::record::RunStatus::Complete,
            crate::record::BlockStatus::Complete,
            None,
            &[],
        )
        .unwrap();
    assert!(excluded.excluded_from_statistics);
    drop(store);

    let destination = dir.path().join("bundles");
    let error = export(
        &root,
        &run.run_id,
        Selection::Trial(9),
        &destination,
        &|| false,
    )
    .unwrap_err();
    assert_eq!(
        (error.code, error.detail.as_str()),
        (3, "compromised host state")
    );
    assert!(!destination.exists());
    let result = export(
        &root,
        &run.run_id,
        Selection::AllEligible,
        &destination,
        &|| false,
    )
    .unwrap();
    assert_eq!(result["bundles"].as_array().unwrap().len(), 2);
    assert_eq!(result["exclusions"]["compromised host state"], 1);
    assert!(!destination.join("trial-9").exists());
    for (index, (_, package, version, _)) in cases.iter().enumerate() {
        let bundle = destination.join(format!("trial-{}", index + 1));
        assert_eq!(verify(&bundle).unwrap()["bundle_revision"], 2);
        assert_eq!(fs::read(bundle.join("outputs/image.png")).unwrap(), PNG);
        let manifest: Value =
            serde_json::from_slice(&fs::read(bundle.join(MANIFEST)).unwrap()).unwrap();
        assert!(manifest.get("job_id").is_none());
        let mut digests = json!({"executable":"1".repeat(64)});
        if *package == "mflux" {
            digests["mflux_cli"] = json!("1".repeat(64));
            digests["python"] = json!("a".repeat(64));
        }
        assert_eq!(
            manifest["producer"],
            json!({
                "kind":"external", "provider":package, "version":version, "digests":digests,
            })
        );
        let measurements = manifest["measurements"].as_array().unwrap();
        assert_eq!(measurements.len(), 3);
        assert_eq!(measurements[0]["metric"], "wall_time");
        assert_eq!(measurements[1]["metric"], "process_rss");
        assert_eq!(measurements[1]["observation"]["value"], 9348384);
        assert_eq!(measurements[2]["metric"], "process_physical_footprint");
        assert_eq!(measurements[2]["observation"]["value"], 8478720);
    }
}
