use super::{MANIFEST, MANIFEST_LIMIT, invalid, validate};
use crate::{
    bench_error::{Error, Result},
    record::{OutputSource, RunRecord, TrialRecord},
    store::Store,
    suite::{AdapterKind, LoadedSuite, hex},
};
use resut_bench_adapters::Status;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

pub(crate) enum Selection {
    Trial(u32),
    AllEligible,
}

pub(crate) fn export(
    data_root: &Path,
    run_id: &str,
    selection: Selection,
    destination: &Path,
    cancelled: &impl Fn() -> bool,
) -> Result<Value> {
    let store = Store::reader(data_root)?.ok_or_else(|| Error::new("run_not_found", run_id))?;
    let run = store.load_run(run_id)?;
    let mut host_excluded = 0;
    let trials: Vec<_> = match selection {
        Selection::Trial(id) => {
            let trial = run
                .trials
                .iter()
                .find(|trial| trial.trial_id == id)
                .ok_or_else(|| Error::new("trial_not_found", id.to_string()))?;
            if trial.refused_teardown(&run) {
                return Err(unsupported("compromised host state"));
            }
            if let Some(exclusion) = trial.other_cpu_exclusion(&run) {
                return Err(unsupported(exclusion.reason()));
            }
            if !eligible(trial) {
                return Err(unsupported(
                    "trial lacks a supported producer or verified generation",
                ));
            }
            vec![trial]
        }
        Selection::AllEligible => {
            let mut candidates = Vec::new();
            for trial in run.trials.iter().filter(|trial| eligible(trial)) {
                if trial.refused_teardown(&run) {
                    host_excluded += 1;
                } else if trial.other_cpu_exclusion(&run).is_none() {
                    candidates.push(trial);
                }
            }
            if candidates.is_empty() {
                if host_excluded > 0 {
                    return Err(unsupported(format!(
                        "compromised host state · {host_excluded}"
                    )));
                }
                return Err(unsupported("run contains no eligible generation trials"));
            }
            candidates
        }
    };
    let suite = LoadedSuite::parse(store.read_object(&run.suite)?, Some(&run.suite.sha256))?;
    let name = destination
        .file_name()
        .ok_or_else(|| Error::new("invalid_destination", "expected a new directory name"))?;
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent)?;
    let store_root = fs::metadata(data_root)?;
    for ancestor in parent.ancestors() {
        let metadata = fs::metadata(ancestor)?;
        if (metadata.dev(), metadata.ino()) == (store_root.dev(), store_root.ino()) {
            return Err(Error::new(
                "invalid_destination",
                "export destination is inside the run store",
            ));
        }
    }
    let destination = parent.join(name);
    let staging = tempfile::Builder::new()
        .prefix(".resut-evidence-")
        .tempdir_in(&parent)?;
    let mut bundles = Vec::new();
    for trial in trials {
        check_cancelled(cancelled)?;
        let relative = match selection {
            Selection::Trial(_) => ".".to_owned(),
            Selection::AllEligible => format!("trial-{}", trial.trial_id),
        };
        let dir = staging.path().join(&relative);
        if matches!(selection, Selection::AllEligible) {
            fs::create_dir(&dir)?;
        }
        write_bundle(&store, &run, trial, &suite, &dir)?;
        bundles.push(json!({"trial_id":trial.trial_id, "path":relative}));
    }
    File::open(staging.path())?.sync_all()?;
    check_cancelled(cancelled)?;
    publish(staging.path(), &destination)?;
    let _ = staging.keep();
    File::open(parent)?.sync_all()?;
    let mut result = json!({"status":"ok", "run_id":run.run_id, "bundles":bundles});
    if host_excluded > 0 {
        result["exclusions"] = json!({"compromised host state": host_excluded});
    }
    Ok(result)
}

fn check_cancelled(cancelled: &impl Fn() -> bool) -> Result<()> {
    if cancelled() {
        return Err(Error::new(
            "cancelled",
            "export interrupted before publication",
        ));
    }
    Ok(())
}

fn eligible(trial: &TrialRecord) -> bool {
    if trial.status != Status::Ok || trial.output.is_none() {
        return false;
    }
    let provider = &trial.provenance.provider;
    match (provider.adapter, &trial.provenance.output_source) {
        (AdapterKind::ResutEngine, Some(OutputSource::EngineVerifiedArtifact)) => {
            trial.provider_job_id.is_some() && provider.engine_build.is_some()
        }
        (
            AdapterKind::Mflux | AdapterKind::Diffusers,
            Some(OutputSource::KleinDecodedPng | OutputSource::ZImageDecodedPng),
        ) => external_version(trial).is_some(),
        _ => false,
    }
}

fn unsupported(detail: impl Into<String>) -> Error {
    Error {
        code: 3,
        ..Error::new("unsupported", detail)
    }
}

fn external_version(trial: &TrialRecord) -> Option<(&'static str, &str)> {
    let identity = &trial.provenance.provider;
    let provider = identity.adapter.klein()?.package();
    let (package, version) = identity.build_id.split_once(' ')?;
    (package == provider && !version.is_empty()).then_some((provider, version))
}

fn producer(trial: &TrialRecord) -> Result<Value> {
    let provider = &trial.provenance.provider;
    if provider.adapter == AdapterKind::ResutEngine {
        let engine = provider.engine_build.as_ref().expect("eligible build");
        if engine["binary_sha256"] != provider.executable_sha256 {
            return Err(Error::new(
                "integrity_failed",
                "Engine build digest differs from the trial pin",
            ));
        }
        if contains_private_text(&engine["compiler_flags"]) {
            return Err(Error::new(
                "private_metadata",
                "engine.compiler_flags contains private text",
            ));
        }
        return Ok(json!({
            "kind":"engine", "provider":"resut-engine", "build":engine,
            "job_id":trial.provider_job_id,
        }));
    }
    let (package, version) = external_version(trial).expect("eligible external build");
    let mut digests = serde_json::Map::new();
    digests.insert("executable".into(), json!(provider.executable_sha256));
    if let Some(pins) = &provider.klein_pins {
        for (name, field) in [
            ("python", "python_sha256"),
            ("entry_point", "entry_point_sha256"),
            ("mflux_cli", "mflux_cli_sha256"),
            ("venv_freeze", "freeze_sha256"),
            ("snapshot_inventory", "snapshot_inventory_sha256"),
        ] {
            if let Some(digest) = pins.get(field).filter(|value| !value.is_null()) {
                digests.insert(name.into(), digest.clone());
            }
        }
    }
    Ok(json!({"kind":"external", "provider":package, "version":version, "digests":digests}))
}

fn write_bundle(
    store: &Store,
    run: &RunRecord,
    trial: &TrialRecord,
    suite: &LoadedSuite,
    dir: &Path,
) -> Result<()> {
    let provider = &trial.provenance.provider;
    if trial.instance_id != provider.instance_id
        || trial.provider_build_id != provider.build_id
        || trial.provenance.suite_sha256 != suite.digest
    {
        return Err(Error::new(
            "integrity_failed",
            "trial provenance differs from its stored identity",
        ));
    }
    let producer = producer(trial)?;
    let output = trial.output.as_ref().expect("eligible output");
    let bytes = store.read_object(output)?;
    let sanitized = sanitized_png(&bytes, provider.adapter.klein().is_some())?;
    let (bytes, sha256) = if let Some(sanitized) = &sanitized {
        (sanitized.as_slice(), hex(&Sha256::digest(sanitized)))
    } else {
        (bytes.as_slice(), output.sha256.clone())
    };
    let effective = trial
        .effective_settings
        .as_ref()
        .ok_or_else(|| invalid("generation lacks effective settings"))?;
    let mut measurements = trial
        .metrics
        .evidence(provider.adapter == AdapterKind::ResutEngine)?;
    for measurement in &mut measurements {
        let observation = &mut measurement["observation"];
        if let Some(reason) = observation.get_mut("reason")
            && reason.as_str().is_some_and(private_text)
        {
            *reason = json!("Sensitive measurement detail omitted");
        }
    }
    let environment = &run.environment;
    let document = json!({
        "bundle_revision":2,
        "run_id":run.run_id,
        "trial_id":trial.trial_id.to_string(),
        "suite":suite.digest,
        "suite_revision":suite.suite.revision().to_string(),
        "model":effective.get("model"),
        "model_revision":effective.get("model_revision"),
        "producer":producer,
        "environment":{
            "os":environment.os, "os_version":environment.os_build,
            "architecture":environment.architecture, "hardware":environment.hardware_model,
            "memory_bytes":environment.memory_bytes,
        },
        "measurements":measurements,
        "outputs":[{
            "path":"outputs/image.png",
            "artifact":{
                "id":sha256, "media_type":"image/png",
                "size_bytes":bytes.len(), "sha256":sha256,
                "image":{"width":effective.get("width"), "height":effective.get("height")},
            },
        }],
    });
    validate(&document)?;
    // The top-level model is a schema-checked repository ID. All other
    // exported strings can exclude path/credential syntax.
    for (field, value) in document.as_object().expect("bundle object") {
        if field != "model" && field != "outputs" && contains_private_text(value) {
            return Err(Error::new(
                "private_metadata",
                "bundle identity or measurements contain private text",
            ));
        }
    }
    let mut manifest = serde_json::to_vec_pretty(&document)?;
    manifest.push(b'\n');
    if manifest.len() as u64 > MANIFEST_LIMIT {
        return Err(invalid("manifest exceeds the supported size limit"));
    }
    let output_dir = dir.join("outputs");
    fs::create_dir(&output_dir)?;
    write_file(&output_dir.join("image.png"), bytes)?;
    write_file(&dir.join(MANIFEST), &manifest)?;
    File::open(output_dir)?.sync_all()?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn contains_private_text(value: &Value) -> bool {
    match value {
        Value::String(text) => private_text(text),
        Value::Array(values) => values.iter().any(contains_private_text),
        Value::Object(values) => values.values().any(contains_private_text),
        _ => false,
    }
}

fn private_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    text.contains(['/', '\\', '=', '@'])
        || text.chars().any(char::is_control)
        || [
            "bearer ",
            "token:",
            "secret:",
            "password:",
            "api_key:",
            "hf_",
            "ghp_",
            "sk-",
            "akia",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
}

// Preserve pixel chunks byte-for-byte. External providers can attach textual
// and EXIF metadata; drop only these known chunks from the verified artifact.
fn sanitized_png(original: &[u8], external: bool) -> Result<Option<Vec<u8>>> {
    let rejected = || {
        Error::new(
            "private_metadata",
            "PNG contains unapproved metadata or framing",
        )
    };
    let mut bytes = original
        .strip_prefix(b"\x89PNG\r\n\x1a\n")
        .ok_or_else(rejected)?;
    let mut clean: Option<Vec<u8>> = None;
    while let Some((header, rest)) = bytes.split_at_checked(8) {
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let kind = &header[4..];
        let tail = rest.get(length.saturating_add(4)..).ok_or_else(rejected)?;
        if external && matches!(kind, b"tEXt" | b"zTXt" | b"iTXt" | b"eXIf") {
            clean.get_or_insert_with(|| original[..original.len() - bytes.len()].to_vec());
        } else if !matches!(kind, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND") {
            return Err(rejected());
        } else if let Some(clean) = &mut clean {
            clean.extend_from_slice(&bytes[..bytes.len() - tail.len()]);
        }
        bytes = tail;
        if kind == b"IEND" {
            return if length == 0 && bytes.is_empty() {
                Ok(clean)
            } else {
                Err(rejected())
            };
        }
    }
    Err(rejected())
}

fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn publish(staging: &Path, destination: &Path) -> Result<()> {
    let old = CString::new(staging.as_os_str().as_encoded_bytes()).map_err(io::Error::from)?;
    let new = CString::new(destination.as_os_str().as_encoded_bytes()).map_err(io::Error::from)?;
    // SAFETY: both paths are live C strings. RENAME_EXCL checks existence and
    // publishes in the same filesystem operation, including against concurrent writers.
    if unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            old.as_ptr(),
            libc::AT_FDCWD,
            new.as_ptr(),
            libc::RENAME_EXCL,
        )
    } != 0
    {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(Error::new(
                "destination_exists",
                "export destination already exists",
            ));
        }
        return Err(error.into());
    }
    Ok(())
}
