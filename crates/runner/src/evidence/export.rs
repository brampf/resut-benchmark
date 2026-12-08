use super::{MANIFEST, MANIFEST_LIMIT, invalid, validate};
use crate::{
    bench_error::{Error, Result},
    record::{OutputSource, RunRecord, TrialRecord},
    store::Store,
    suite::{AdapterKind, LoadedSuite},
};
use resut_bench_adapters::Status;
use serde_json::{Value, json};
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
    let trials: Vec<_> = match selection {
        Selection::Trial(id) => {
            let trial = run
                .trials
                .iter()
                .find(|trial| trial.trial_id == id)
                .ok_or_else(|| Error::new("trial_not_found", id.to_string()))?;
            if !is_engine(trial) {
                return Err(missing_producer(trial.provenance.provider.adapter));
            }
            if !eligible(trial) {
                return Err(unsupported(
                    "Engine trial has no successful, verified generation and job ID",
                ));
            }
            vec![trial]
        }
        Selection::AllEligible => {
            let candidates: Vec<_> = run
                .trials
                .iter()
                .filter(|trial| is_engine(trial) && eligible(trial))
                .collect();
            if candidates.is_empty() {
                if let Some(trial) = run
                    .trials
                    .first()
                    .filter(|_| !run.trials.iter().any(is_engine))
                {
                    return Err(missing_producer(trial.provenance.provider.adapter));
                }
                return Err(unsupported(
                    "run contains no eligible Engine generation trials",
                ));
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
    Ok(json!({"status":"ok", "run_id":run.run_id, "bundles":bundles}))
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

fn is_engine(trial: &TrialRecord) -> bool {
    trial.provenance.provider.adapter == AdapterKind::ResutEngine
}

fn eligible(trial: &TrialRecord) -> bool {
    trial.status == Status::Ok
        && matches!(
            trial.provenance.output_source,
            Some(OutputSource::EngineVerifiedArtifact)
        )
        && trial.output.is_some()
        && trial.provider_job_id.is_some()
        && trial.provenance.provider.engine_build.is_some()
}

fn unsupported(detail: impl Into<String>) -> Error {
    Error {
        code: 3,
        ..Error::new("unsupported", detail)
    }
}

fn missing_producer(adapter: AdapterKind) -> Error {
    let adapter = serde_json::to_value(adapter).expect("serializable adapter kind");
    let adapter = adapter.as_str().expect("string adapter kind");
    unsupported(format!(
        "{adapter} trial requires a provider-neutral producer identity (U2)"
    ))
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
    let output = trial.output.as_ref().expect("eligible output");
    let bytes = store.read_object(output)?;
    check_png(&bytes)?;
    let effective = trial
        .effective_settings
        .as_ref()
        .ok_or_else(|| invalid("Engine generation lacks effective settings"))?;
    let mut measurements = trial.metrics.evidence()?;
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
        "bundle_revision":1,
        "run_id":run.run_id,
        "trial_id":trial.trial_id.to_string(),
        "job_id":trial.provider_job_id,
        "suite":suite.digest,
        "suite_revision":suite.suite.revision().to_string(),
        "model":effective.get("model"),
        "model_revision":effective.get("model_revision"),
        "engine":engine,
        "environment":{
            "os":environment.os, "os_version":environment.os_build,
            "architecture":environment.architecture, "hardware":environment.hardware_model,
            "memory_bytes":environment.memory_bytes,
        },
        "measurements":measurements,
        "outputs":[{
            "path":"outputs/image.png",
            "artifact":{
                "id":output.sha256, "media_type":"image/png",
                "size_bytes":output.bytes, "sha256":output.sha256,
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
    write_file(&output_dir.join("image.png"), &bytes)?;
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

// Preserve the verified PNG bytes. Refuse chunks that can carry textual or
// application metadata, and refuse anything appended after the PNG terminator.
fn check_png(mut bytes: &[u8]) -> Result<()> {
    let rejected = || {
        Error::new(
            "private_metadata",
            "PNG contains unapproved metadata or framing",
        )
    };
    bytes = bytes
        .strip_prefix(b"\x89PNG\r\n\x1a\n")
        .ok_or_else(rejected)?;
    while let Some((header, rest)) = bytes.split_at_checked(8) {
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let kind = &header[4..];
        if !matches!(kind, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND") {
            return Err(rejected());
        }
        bytes = rest.get(length.saturating_add(4)..).ok_or_else(rejected)?;
        if kind == b"IEND" {
            return if length == 0 && bytes.is_empty() {
                Ok(())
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
