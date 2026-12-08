mod export;
#[cfg(test)]
mod tests;

pub(crate) use export::{Selection, export};

use crate::{
    bench_error::{Error, Result},
    suite::{hex, read_limited},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    fs::{File, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::OpenOptionsExt,
    },
    path::{Path, PathBuf},
    sync::LazyLock,
};

const MANIFEST: &str = "bundle.json";
const MANIFEST_LIMIT: u64 = 8 * 1024 * 1024;
static V1: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    schema(include_str!(
        "../../../schemas/engine/v1/evidence-bundle.schema.json"
    ))
});
static V2: LazyLock<jsonschema::Validator> = LazyLock::new(|| {
    schema(include_str!(
        "../../../schemas/engine/v2/evidence-bundle.schema.json"
    ))
});

fn schema(source: &str) -> jsonschema::Validator {
    jsonschema::draft202012::new(&serde_json::from_str(source).expect("vendored JSON schema"))
        .expect("valid self-contained evidence bundle schema")
}

pub(crate) fn verify(path: &Path) -> Result<Value> {
    let root: PathBuf = path.components().collect();
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)
        .map_err(|error| integrity("bundle directory", error))?;
    let manifest = open_at(&dir, MANIFEST, 0)
        .and_then(|file| read_limited(file, MANIFEST_LIMIT))
        .map_err(|error| integrity(MANIFEST, error))?;
    let document = resut_bench_adapters::parse_unique_json(&manifest)
        .map_err(|error| invalid(format!("invalid manifest JSON: {error}")))?;
    let outputs = validate(&document)?;
    for output in outputs {
        let path = output["path"].as_str().expect("validated path");
        verify_output(&dir, path, &output["artifact"]).map_err(|error| integrity(path, error))?;
    }
    Ok(serde_json::json!({
        "status":"ok", "bundle_revision":document["bundle_revision"].as_f64().unwrap() as u32,
        "verified_outputs":outputs.len(),
    }))
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new("invalid_bundle", detail)
}

fn integrity(item: &str, error: impl std::fmt::Display) -> Error {
    Error::new("integrity_failed", format!("{item}: {error}"))
}

fn validate(document: &Value) -> Result<&[Value]> {
    let (revision, schema) = match document["bundle_revision"].as_f64() {
        Some(1.0) => (1, &*V1),
        Some(2.0) => (2, &*V2),
        Some(revision) if revision.fract() == 0.0 && revision >= 0.0 => {
            return Err(Error {
                code: 3,
                ..Error::new("unsupported_bundle_revision", revision.to_string())
            });
        }
        _ => return Err(invalid("bundle_revision must be a nonnegative integer")),
    };
    schema.validate(document).map_err(|error| {
        invalid(format!(
            "manifest violates revision {revision} schema at {}",
            error.instance_path()
        ))
    })?;
    let outputs = document["outputs"].as_array().expect("validated outputs");

    let mut ids = HashSet::new();
    let mut paths = HashMap::from([(MANIFEST.to_owned(), (MANIFEST, true))]);
    for output in outputs {
        let path = output["path"].as_str().expect("validated path");
        let id = output["artifact"]["id"]
            .as_str()
            .expect("validated artifact ID");
        if !ids.insert(id) {
            return Err(invalid("duplicate artifact ID"));
        }
        // Register every prefix so file/directory conflicts and aliased directory
        // spellings also fail on hosts with case-sensitive volumes.
        for (prefix, segment) in prefixes(path) {
            let is_file = prefix.len() == path.len();
            if !portable_segment(segment) {
                return Err(invalid("nonportable output path segment"));
            }
            if let Some((previous, previous_file)) =
                paths.insert(prefix.to_ascii_lowercase(), (prefix, is_file))
                && (previous != prefix || previous_file || is_file)
            {
                return Err(invalid("duplicate or colliding output path"));
            }
        }
    }
    Ok(outputs)
}

fn prefixes(path: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut end = 0;
    path.split('/').map(move |segment| {
        end += segment.len();
        let prefix = &path[..end];
        end += 1;
        (prefix, segment)
    })
}

fn portable_segment(segment: &str) -> bool {
    let edge = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-');
    if !segment.bytes().next().is_some_and(edge)
        || !segment.bytes().last().is_some_and(edge)
        || !segment.bytes().all(|byte| edge(byte) || byte == b'.')
    {
        return false;
    }
    let stem = segment
        .split('.')
        .next()
        .expect("one segment")
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !matches!(
            stem.as_bytes(),
            [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
        )
}

fn open_at(dir: &File, name: &str, flags: libc::c_int) -> io::Result<File> {
    let name = CString::new(name)?;
    // SAFETY: name is live and NUL-terminated, dir is live, and this call never creates a file.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK | flags,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat returned a new descriptor owned by this caller.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn verify_output(root: &File, path: &str, artifact: &Value) -> io::Result<()> {
    let mut parent = root.try_clone()?;
    let mut parts = path.split('/').peekable();
    let mut file = loop {
        let segment = parts.next().expect("validated nonempty path");
        if parts.peek().is_none() {
            break open_at(&parent, segment, 0)?;
        }
        parent = open_at(&parent, segment, libc::O_DIRECTORY)?;
    };
    // JSON Schema also admits equivalent integral decimals and exponents.
    let size = artifact["size_bytes"].as_f64().expect("validated size") as u64;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() != size {
        return Err(io::Error::other(
            "expected a regular file of the declared length",
        ));
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut bounded = (&mut file).take(size + 1);
    let mut length = 0;
    loop {
        let count = bounded.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        length += count as u64;
        hasher.update(&buffer[..count]);
    }
    if length != size || artifact["sha256"] != hex(&hasher.finalize()) {
        return Err(io::Error::other("output digest or byte length differs"));
    }
    Ok(())
}
