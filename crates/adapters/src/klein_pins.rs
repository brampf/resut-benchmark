use crate::{Fault, PhaseContext, Status};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

pub const MODEL: &str = "black-forest-labs/FLUX.2-klein-4B";
pub const REVISION: &str = "e7b7dc27f91deacad38e78976d1f2b499d76a294";
pub const INVENTORY: &str = include_str!("../../../schemas/providers/klein-4b-g2-inventory.json");
pub const Z_IMAGE_MODEL: &str = "Tongyi-MAI/Z-Image-Turbo";
pub const Z_IMAGE_REVISION: &str = "f332072aa78be7aecdf3ee76d5c247082da564a6";
pub const Z_IMAGE_INVENTORY: &str =
    include_str!("../../../schemas/providers/z-image-turbo-g2-inventory.json");
pub const Z_IMAGE_ENTRY_SHA256: &str =
    "badc687e9b9b5d90ac322b3316de76d4fae8858a28e267754fa415f3cbc39ba3";
pub const Z_IMAGE_MFLUX_SHA256: &str =
    "a78e4e3215643eeeb37c640e89fa3229faeb9d8f623a4626bf7caf1195e803ea";
pub const PYTHON_SHA256: &str = "6520e7641f42d4a2922f3e3663f75a2049b38c5dc5d740a3e66ecbb2ebef13e7";
pub const MFLUX_SHA256: &str = "9682a0bfae58eb257d0c994c06023adb437779156c92e93fc56a2f0b0436c2b1";
pub const MFLUX_FREEZE: &str = "934f52e461c2f7bb07cac5f9cfd2323c46bc56bc88e71b53beae2d57f0d2fc0c";
pub const DIFFUSERS_FREEZE: &str =
    "9a574ee31d6700489c435815ce246ec38c929bef7a2afa5df4fc29b12ba88498";
pub const ENTRY_POINT: &[u8] = include_bytes!("../../../adapters/python/klein.py");
const SETUP: &str = "docs/comparisons.md#recreate-the-g2-klein-environments";

pub fn pin_fault(label: &str, path: &Path, detail: impl std::fmt::Display) -> Fault {
    Fault::new(
        Status::IncompatibleVersion,
        format!("{label} at {}: {detail}. See {SETUP}", path.display()),
    )
}

pub fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    Ok(file)
}

pub fn file_digest(path: &Path, label: &str, context: PhaseContext<'_>) -> Result<String, Fault> {
    let mut file = file(path).map_err(|error| pin_fault(label, path, error))?;
    sha256(&mut file, context).map_err(|fault| {
        if fault.status == Status::IoFailure {
            pin_fault(label, path, fault.detail)
        } else {
            fault
        }
    })
}

fn sha256(file: &mut File, context: PhaseContext<'_>) -> Result<String, Fault> {
    let mut data = [0; 128 * 1024];
    let mut sha = Sha256::new();
    loop {
        context.check()?;
        let read = file.read(&mut data)?;
        if read == 0 {
            return Ok(hex(&sha.finalize()));
        }
        sha.update(&data[..read]);
    }
}

#[derive(Deserialize)]
struct Inventory {
    repository: String,
    revision: String,
    files: Vec<InventoryFile>,
}

#[derive(Deserialize)]
struct InventoryFile {
    file: String,
    bytes: u64,
    digest: String,
}

unsafe extern "C" {
    fn CC_SHA1(data: *const u8, len: u32, digest: *mut u8) -> *mut u8;
}

fn git_blob(file: File, size: u64, context: PhaseContext<'_>) -> Result<String, Fault> {
    // G2's non-LFS files are small. Cap this one-shot CommonCrypto call and allocation.
    let mut input = format!("blob {size}\0").into_bytes();
    if size > 16 * 1024 * 1024 {
        return Err(Fault::new(
            Status::IoFailure,
            "Git blob exceeds verification bound",
        ));
    }
    context.check()?;
    file.take(size + 1).read_to_end(&mut input)?;
    let mut sha = [0u8; 20];
    // SAFETY: input and output buffers cover the bounded input and SHA-1 result.
    unsafe { CC_SHA1(input.as_ptr(), input.len() as u32, sha.as_mut_ptr()) };
    Ok(hex(&sha))
}

pub fn snapshot(
    root: &Path,
    inventory: &str,
    model: &str,
    revision: &str,
    context: PhaseContext<'_>,
) -> Result<(), Fault> {
    let fail = |detail| pin_fault("provider snapshot", root, detail);
    let inventory: Inventory =
        serde_json::from_str(inventory).expect("checked-in provider inventory");
    if inventory.repository != model || inventory.revision != revision {
        return Err(fail("inventory model or revision differs"));
    }
    if root.file_name().is_none_or(|name| name != revision) || !root.is_dir() {
        return Err(fail("pinned revision directory missing or misnamed"));
    }
    for entry in inventory.files {
        context.check()?;
        let path = root.join(entry.file);
        let mismatch = |detail| pin_fault("provider snapshot file", &path, detail);
        let mut file =
            file(&path).map_err(|error| pin_fault("provider snapshot file", &path, error))?;
        if file.metadata()?.len() != entry.bytes {
            return Err(mismatch("byte count differs from the verified inventory"));
        }
        let actual = if entry.digest.len() == 40 {
            git_blob(file, entry.bytes, context)?
        } else {
            sha256(&mut file, context)?
        };
        if actual != entry.digest {
            return Err(mismatch(
                "content digest differs from the verified inventory",
            ));
        }
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(result, "{byte:02x}").expect("writing to a String");
    }
    result
}
