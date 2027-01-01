use crate::{
    bench_error::{Error, Result},
    record::{
        Artifact, BlockResult, BlockStatus, RUN_REVISION, RunRecord, RunStatus, TrialFailure,
        TrialRecord,
    },
    suite::{hash, read_limited},
    thresholds::ThresholdCommitment,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::{Builder, TempDir};

const STORE_REVISION: u32 = 3;
const OBJECT_LIMIT: u64 = 256 * 1024 * 1024;
const MAX_PAGES: u32 = 16_384;
pub(crate) const MAX_OBJECT_BYTES: u64 = resut_bench_adapters::MAX_ENGINE_PNG_BYTES;

pub(crate) fn data_override() -> Result<Option<PathBuf>> {
    env::var_os("RESUT_BENCH_DATA_ROOT")
        .map(|path| {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                Ok(path)
            } else {
                Err(Error::new(
                    "invalid_data_root",
                    "RESUT_BENCH_DATA_ROOT must be absolute",
                ))
            }
        })
        .transpose()
}

pub(crate) fn data_root() -> Result<PathBuf> {
    if let Some(path) = data_override()? {
        return Ok(path);
    }
    let home = env::home_dir()
        .ok_or_else(|| Error::new("invalid_data_root", "home directory unavailable"))?;
    Ok(home.join("Library/Application Support/de.brampf.resut.benchmark"))
}

fn make_private(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

fn make_owned_dir(path: &Path) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => verify_owned_dir(path),
        Err(error) => Err(error),
    }
}

fn verify_owned_dir(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "store directory is not a real directory: {}",
            path.display()
        )))
    }
}

pub(crate) fn exclusive_lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::invalid(format!(
            "lock is not a regular file: {}",
            path.display()
        )));
    }
    loop {
        // SAFETY: this live descriptor stays open for the scope of the run.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(file);
        }
        let error = io::Error::last_os_error();
        match error.kind() {
            io::ErrorKind::Interrupted => continue,
            io::ErrorKind::WouldBlock => {
                return Err(Error {
                    code: 5,
                    ..Error::new("busy", format!("lock already held: {}", path.display()))
                });
            }
            _ => return Err(error.into()),
        }
    }
}

pub(crate) struct Store {
    db: Connection,
    objects: PathBuf,
    scratch: PathBuf,
    // Closed after the connection when a writer exits, including cancellation.
    _lock: Option<File>,
    object_limit: u64,
    #[cfg(test)]
    before_commit: Option<fn()>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum PendingProvider {
    Block {
        run_id: String,
        block_index: usize,
        attempt: u32,
        scratch: PathBuf,
    },
    Probe {
        instance_id: String,
        scratch: PathBuf,
    },
}

impl Store {
    pub fn writer(root: &Path) -> Result<Self> {
        let index = root.join("store/index.sqlite3");
        // SQLite's header holds user_version. Check it read-only before touching
        // any paths, even if a future revision's journal needs recovery.
        inspect_revision(&index)?;
        make_private(root)?;
        let lock = exclusive_lock(&root.join("runner.lock"))?;
        let exists = inspect_revision(&index)?;
        let objects = root.join("store/objects");
        let scratch = root.join("scratch");
        make_owned_dir(index.parent().expect("index has a parent"))?;
        make_owned_dir(&objects)?;
        make_owned_dir(&scratch)?;
        if !exists {
            initialize(&index)?;
        }
        let db = Connection::open(&index)?;
        db.busy_timeout(Duration::from_secs(2))?;
        check_db_revision(db.pragma_query_value(None, "user_version", |row| row.get(0))?)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
        db.pragma_update(None, "max_page_count", MAX_PAGES)?;
        let object_limit = match env::var("RESUT_BENCH_OBJECT_LIMIT_BYTES") {
            Ok(limit) => limit
                .parse::<u64>()
                .map_err(|_| Error::new("invalid_data_root", "invalid object quota"))?
                .min(OBJECT_LIMIT),
            Err(env::VarError::NotPresent) => OBJECT_LIMIT,
            Err(error) => return Err(Error::new("invalid_data_root", error.to_string())),
        };
        let store = Self {
            db,
            objects,
            scratch,
            _lock: Some(lock),
            object_limit,
            #[cfg(test)]
            before_commit: None,
        };
        store.recover()?;
        Ok(store)
    }

    pub fn reader(root: &Path) -> Result<Option<Self>> {
        let index = root.join("store/index.sqlite3");
        if !inspect_revision(&index)? {
            return Ok(None);
        }
        let objects = root.join("store/objects");
        verify_owned_dir(&objects)?;
        let db = Connection::open_with_flags(index, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        check_db_revision(db.pragma_query_value(None, "user_version", |row| row.get(0))?)?;
        Ok(Some(Self {
            db,
            objects,
            scratch: root.join("scratch"),
            _lock: None,
            object_limit: OBJECT_LIMIT,
            #[cfg(test)]
            before_commit: None,
        }))
    }

    pub fn scratch(&self) -> Result<TempDir> {
        Ok(Builder::new()
            .prefix("resut-bench-")
            .tempdir_in(&self.scratch)?)
    }

    fn pending_path(&self) -> PathBuf {
        self.scratch.with_file_name("pending-provider.json")
    }

    pub fn pending_provider(&self) -> Result<Option<PendingProvider>> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(self.pending_path())
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(Some(serde_json::from_slice(&read_limited(file, 4096)?)?))
    }

    pub fn mark_provider(&self, pending: &PendingProvider) -> Result<()> {
        let path = self.pending_path();
        let parent = path.parent().expect("pending provider parent");
        let mut file = Builder::new().prefix(".provider-").tempfile_in(parent)?;
        file.write_all(&serde_json::to_vec(pending)?)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(&path).map_err(|error| error.error)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    }

    pub fn clear_provider(&self) -> Result<()> {
        let path = self.pending_path();
        fs::remove_file(&path)?;
        File::open(path.parent().expect("pending provider parent"))?.sync_all()?;
        Ok(())
    }

    pub fn record_unverified_provider(
        &mut self,
        pending: &PendingProvider,
        failure: &TrialFailure,
    ) -> Result<()> {
        let PendingProvider::Block {
            run_id,
            block_index,
            attempt,
            ..
        } = pending
        else {
            return Ok(());
        };
        let run = self.show(run_id)?;
        let mut block = run
            .block_results
            .iter()
            .find(|block| block.block_index == *block_index && block.attempt == *attempt)
            .cloned()
            .ok_or_else(|| {
                Error::new("integrity_failed", "pending provider has no block attempt")
            })?;
        block.set_status(BlockStatus::Compromised);
        block.failure = Some(failure.clone());
        let tx = self.db.transaction()?;
        update_attempt(&tx, &run, &block)?;
        update_state(
            &tx,
            &run,
            RunStatus::Failed,
            Some(failure),
            run.finished_blocks,
        )?;
        tx.commit()?;
        Ok(())
    }

    fn recover(&self) -> Result<()> {
        for entry in fs::read_dir(&self.objects)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if entry.file_type()?.is_file()
                && (name.starts_with(".pending-")
                    || valid_digest(name) && !indexed(&self.db, name)?)
            {
                fs::remove_file(entry.path())?;
            }
        }
        // The exclusive lock also covers worker cleanup. No current trial can
        // use scratch left by a dead writer.
        if self.pending_provider()?.is_some() {
            return Ok(());
        }
        for entry in fs::read_dir(&self.scratch)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("resut-bench-")
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    pub fn new_id(&self) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?)
    }

    pub fn create(
        &mut self,
        run: &RunRecord,
        suite_bytes: &[u8],
        thresholds: Option<&ThresholdCommitment>,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        let suite = publish(&tx, &self.objects, self.object_limit, suite_bytes)?;
        if suite != run.suite {
            return Err(Error::new(
                "digest_mismatch",
                "suite copy differs from run metadata",
            ));
        }
        tx.execute(
            "INSERT INTO runs (id, metadata) VALUES (?1, ?2)",
            params![run.run_id, serde_json::to_string(run)?],
        )?;
        if let Some(thresholds) = thresholds {
            // Additive extension to store revision 3. Older stores may lack
            // this table and older writers leave its rows intact on resume.
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS threshold_commitments (
                    run_id TEXT PRIMARY KEY REFERENCES runs(id),
                    record TEXT NOT NULL
                 );",
            )?;
            tx.execute(
                "INSERT INTO threshold_commitments (run_id, record) VALUES (?1, ?2)",
                params![run.run_id, serde_json::to_string(thresholds)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn threshold_commitment(&self, id: &str) -> Result<Option<ThresholdCommitment>> {
        let exists: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'threshold_commitments' AND type = 'table')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        let record: Option<String> = self
            .db
            .query_row(
                "SELECT record FROM threshold_commitments WHERE run_id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(record.as_deref().map(serde_json::from_str).transpose()?)
    }

    pub fn begin_block(
        &mut self,
        run: &RunRecord,
        block: &BlockResult,
        previous: Option<&BlockResult>,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        if let Some(previous) = previous {
            let mut interrupted = previous.clone();
            interrupted.set_status(BlockStatus::Interrupted);
            update_attempt(&tx, run, &interrupted)?;
        }
        tx.execute(
            "INSERT INTO blocks (run_id, block_index, attempt, record) VALUES (?1, ?2, ?3, ?4)",
            params![
                run.run_id,
                block.block_index,
                block.attempt,
                serde_json::to_string(block)?
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_attempt(&self, run: &RunRecord, block: &BlockResult) -> Result<()> {
        update_attempt(&self.db, run, block)
    }

    pub fn commit_trial(
        &mut self,
        run: &RunRecord,
        block: &BlockResult,
        trial: &mut TrialRecord,
        output: Option<&[u8]>,
        stderr: &[u8],
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        if let Some(output) = output {
            trial.output = Some(publish(&tx, &self.objects, self.object_limit, output)?);
        }
        if !stderr.is_empty() {
            trial.stderr = Some(publish(&tx, &self.objects, self.object_limit, stderr)?);
        }
        tx.execute(
            "INSERT INTO trials (run_id, trial_id, record) VALUES (?1, ?2, ?3)",
            params![run.run_id, trial.trial_id, serde_json::to_string(trial)?],
        )?;
        if let Some(failure) = &trial.failure {
            let mut failed = block.clone();
            failed.set_status(BlockStatus::Failed);
            failed.failure = Some(failure.clone());
            update_attempt(&tx, run, &failed)?;
            update_state(
                &tx,
                run,
                RunStatus::Failed,
                Some(failure),
                block.block_index,
            )?;
        }
        #[cfg(test)]
        if let Some(hook) = self.before_commit {
            hook();
        }
        tx.commit()?;
        Ok(())
    }

    pub fn finish_block(
        &mut self,
        run: &RunRecord,
        block: &mut BlockResult,
        run_status: RunStatus,
        block_status: BlockStatus,
        failure: Option<&TrialFailure>,
        stderr: &[u8],
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        block.stderr = if stderr.is_empty() {
            None
        } else {
            Some(publish(&tx, &self.objects, self.object_limit, stderr)?)
        };
        block.set_status(block_status);
        block.excluded_from_statistics |=
            run.host_policy.study() || block.host_compromised(&run.host_policy);
        // A recovery refusal after successful teardown belongs to the run.
        block.failure = if block_status == BlockStatus::Complete {
            None
        } else {
            failure.cloned()
        };
        let finished = block.block_index
            + usize::from(
                matches!(
                    block_status,
                    BlockStatus::Complete | BlockStatus::Compromised
                ) && run_status != RunStatus::Failed,
            );
        update_state(&tx, run, run_status, failure, finished)?;
        update_attempt(&tx, run, block)?;
        tx.commit()?;
        Ok(())
    }

    pub fn read_object(&self, artifact: &Artifact) -> Result<Vec<u8>> {
        if !valid_digest(&artifact.sha256) || artifact.bytes > MAX_OBJECT_BYTES {
            return Err(Error::new("integrity_failed", "invalid object reference"));
        }
        read_verified(&self.objects, artifact)
    }

    pub fn list(&self) -> Result<Vec<Value>> {
        let mut stmt = self.db.prepare(
            "SELECT id, json_extract(metadata, '$.status'), json_extract(metadata, '$.created_at_unix_ms'),
             json_extract(metadata, '$.suite.sha256'), (SELECT count(*) FROM trials WHERE run_id = runs.id)
             FROM runs ORDER BY 3 DESC, id"
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(json!({
                "run_id": row.get::<_, String>(0)?, "status": row.get::<_, String>(1)?,
                "created_at_unix_ms": row.get::<_, u64>(2)?, "suite_sha256": row.get::<_, String>(3)?,
                "trial_count": row.get::<_, u64>(4)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn show(&self, id: &str) -> Result<RunRecord> {
        let run = self.load_run(id)?;
        self.read_object(&run.suite)?;
        for block in &run.block_results {
            if let Some(stderr) = &block.stderr {
                self.read_object(stderr)?;
            }
        }
        for trial in &run.trials {
            for object in [&trial.output, &trial.stderr].into_iter().flatten() {
                self.read_object(object)?;
            }
        }
        Ok(run)
    }

    // Export needs the committed snapshot and verifies only the objects it uses.
    pub fn load_run(&self, id: &str) -> Result<RunRecord> {
        let tx = self.db.unchecked_transaction()?;
        let metadata: String = tx
            .query_row("SELECT metadata FROM runs WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or_else(|| Error::new("run_not_found", id))?;
        #[derive(serde::Deserialize)]
        struct Revision {
            run_revision: u32,
        }
        check_run_revision(serde_json::from_str::<Revision>(&metadata)?.run_revision)?;
        let mut run: RunRecord = serde_json::from_str(&metadata)?;
        let mut stmt =
            tx.prepare(
                "SELECT record FROM trials WHERE run_id = ?1
                 ORDER BY json_extract(record, '$.round'), json_extract(record, '$.position'),
                          json_extract(record, '$.block_attempt'), json_extract(record, '$.block_trial_index')"
            )?;
        let rows = stmt.query_map([id], |row| row.get::<_, String>(0))?;
        for row in rows {
            run.trials.push(serde_json::from_str(&row?)?);
        }
        drop(stmt);
        let mut stmt = tx
            .prepare("SELECT record FROM blocks WHERE run_id = ?1 ORDER BY block_index, attempt")?;
        let rows = stmt.query_map([id], |row| row.get::<_, String>(0))?;
        for row in rows {
            run.block_results.push(serde_json::from_str(&row?)?);
        }
        drop(stmt);
        tx.commit()?;
        // Post-teardown findings qualify earlier trials without rewriting their rows.
        let mut compromised = std::collections::BTreeSet::new();
        for block in run
            .block_results
            .iter_mut()
            .filter(|block| block.host_compromised(&run.host_policy))
        {
            // Older writers left completed blocks eligible after a refusal.
            block.excluded_from_statistics = true;
            let slot = run
                .schedule
                .get(block.block_index)
                .ok_or_else(|| Error::new("integrity_failed", "block missing from schedule"))?;
            compromised.insert((slot.round, slot.position, block.attempt));
        }
        for trial in &mut run.trials {
            trial.host_compromised =
                compromised.contains(&(trial.round, trial.position, trial.block_attempt));
        }
        Ok(run)
    }
}

fn update_attempt(db: &Connection, run: &RunRecord, block: &BlockResult) -> Result<()> {
    let count = db.execute(
        "UPDATE blocks SET record = ?4 WHERE run_id = ?1 AND block_index = ?2 AND attempt = ?3",
        params![
            run.run_id,
            block.block_index,
            block.attempt,
            serde_json::to_string(block)?
        ],
    )?;
    if count != 1 {
        return Err(Error::new("integrity_failed", "block attempt is missing"));
    }
    Ok(())
}

fn update_state(
    db: &Connection,
    run: &RunRecord,
    status: RunStatus,
    failure: Option<&TrialFailure>,
    blocks: usize,
) -> Result<()> {
    db.execute(
        "UPDATE runs SET metadata = json_set(metadata, '$.status', json(?2), '$.failure', json(?3),
         '$.finished_blocks', ?4) WHERE id = ?1",
        params![
            run.run_id,
            serde_json::to_string(&status)?,
            serde_json::to_string(&failure)?,
            blocks
        ],
    )?;
    Ok(())
}

pub(crate) fn artifact(bytes: &[u8]) -> Artifact {
    Artifact {
        sha256: hash(bytes),
        bytes: bytes.len() as u64,
    }
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn indexed(db: &Connection, digest: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM objects WHERE digest = ?1)",
        [digest],
        |row| row.get(0),
    )?)
}

fn publish(tx: &Transaction<'_>, objects: &Path, limit: u64, bytes: &[u8]) -> Result<Artifact> {
    let artifact = artifact(bytes);
    if artifact.bytes > MAX_OBJECT_BYTES {
        return Err(Error::full("object exceeds the per-object limit"));
    }
    let target = objects.join(&artifact.sha256);
    if indexed(tx, &artifact.sha256)? {
        read_verified(objects, &artifact)?;
        return Ok(artifact);
    }
    let used: u64 = tx.query_row("SELECT coalesce(sum(bytes), 0) FROM objects", [], |row| {
        row.get(0)
    })?;
    if used.saturating_add(artifact.bytes) > limit {
        return Err(Error::full("object store quota exhausted"));
    }
    let mut temporary = Builder::new().prefix(".pending-").tempfile_in(objects)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(target).map_err(|error| error.error)?;
    File::open(objects)?.sync_all()?;
    tx.execute(
        "INSERT INTO objects (digest, bytes) VALUES (?1, ?2)",
        params![artifact.sha256, artifact.bytes],
    )?;
    Ok(artifact)
}

fn read_verified(objects: &Path, reference: &Artifact) -> Result<Vec<u8>> {
    let path = objects.join(&reference.sha256);
    let bytes = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .and_then(|file| read_limited(file, reference.bytes))
        .map_err(|error| {
            Error::new("integrity_failed", format!("{}: {error}", reference.sha256))
        })?;
    if artifact(&bytes) != *reference {
        return Err(Error::new(
            "integrity_failed",
            format!("object {} digest or length differs", reference.sha256),
        ));
    }
    Ok(bytes)
}

fn check_db_revision(revision: u32) -> Result<()> {
    if revision != STORE_REVISION {
        return Err(Error::new(
            "unsupported_store_revision",
            format!("store revision {revision} opened read-only"),
        ));
    }
    Ok(())
}

fn check_run_revision(revision: u32) -> Result<()> {
    if !matches!(revision, 2..=RUN_REVISION) {
        return Err(Error::new("unsupported_run_revision", revision.to_string()));
    }
    Ok(())
}

fn inspect_revision(index: &Path) -> Result<bool> {
    use std::io::Read;
    if let Some(dir) = index.parent() {
        match verify_owned_dir(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        }
    }
    let mut file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(index)
    {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if !file.metadata()?.is_file() {
        return Err(Error::new(
            "integrity_failed",
            "SQLite index is not a regular file",
        ));
    }
    let mut header = [0; 64];
    file.read_exact(&mut header)?;
    if &header[..16] != b"SQLite format 3\0" {
        return Err(Error::new(
            "integrity_failed",
            "invalid SQLite store header",
        ));
    }
    check_db_revision(u32::from_be_bytes(header[60..64].try_into().unwrap()))?;
    if header[18..20] != [1, 1] {
        return Err(Error::new(
            "unsupported_store_revision",
            "unsupported SQLite journal format opened read-only",
        ));
    }
    Ok(true)
}

fn initialize(index: &Path) -> Result<()> {
    let dir = index.parent().expect("index has a parent");
    // All writers hold the lock. A fixed staging name lets the next writer
    // reuse the SQLite journal after a crash during initial schema creation.
    let staging = dir.join(".initializing.sqlite3");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&staging)?;
    let mut db = Connection::open(&staging)?;
    let revision: u32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if revision == 0 {
        db.pragma_update(None, "page_size", 4096)?;
        let tx = db.transaction()?;
        tx.execute_batch(
            "CREATE TABLE objects (digest TEXT PRIMARY KEY, bytes INTEGER NOT NULL);
             CREATE TABLE runs (id TEXT PRIMARY KEY, metadata TEXT NOT NULL);
             CREATE TABLE trials (
                 run_id TEXT NOT NULL REFERENCES runs(id),
                 trial_id INTEGER NOT NULL,
                 record TEXT NOT NULL,
                 PRIMARY KEY (run_id, trial_id)
             );
             CREATE TABLE blocks (
                 run_id TEXT NOT NULL REFERENCES runs(id),
                 block_index INTEGER NOT NULL,
                 attempt INTEGER NOT NULL,
                 record TEXT NOT NULL,
                 PRIMARY KEY (run_id, block_index, attempt)
             );",
        )?;
        tx.pragma_update(None, "user_version", STORE_REVISION)?;
        tx.commit()?;
    } else {
        check_db_revision(revision)?;
    }
    drop(db);
    file.sync_all()?;
    fs::rename(staging, index)?;
    File::open(dir)?.sync_all()?;
    File::open(dir.parent().expect("store has a root"))?.sync_all()?;
    Ok(())
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
