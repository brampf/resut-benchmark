use super::EngineProvider;
use crate::Fault;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

// Observed Engine 0.3/0.4 layout. The Engine owns the format and revalidates
// receipts against the cache before using them.
const RECEIPTS: &str = "data/model-verification";

impl EngineProvider {
    /// Seed a fresh private data root from a stopped admission probe.
    pub fn seed_verification_receipts(&self, probe_scratch: &Path) -> Result<(), Fault> {
        let source = probe_scratch.join(RECEIPTS);
        match fs::symlink_metadata(&source) {
            Ok(metadata) if metadata.is_dir() => {
                copy_directory(&source, &self.scratch.join(RECEIPTS))?;
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
            Ok(_) => Err(invalid_receipt_entry().into()),
        }
    }
}

fn copy_directory(source: &Path, destination: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_directory(&entry.path(), &target)?;
        } else if kind.is_file() {
            let mut receipt = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(entry.path())?;
            if !receipt.metadata()?.is_file() {
                return Err(invalid_receipt_entry());
            }
            let mut copy = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(target)?;
            io::copy(&mut receipt, &mut copy)?;
        } else {
            return Err(invalid_receipt_entry());
        }
    }
    Ok(())
}

fn invalid_receipt_entry() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Engine verification receipts must contain only directories and regular files",
    )
}
