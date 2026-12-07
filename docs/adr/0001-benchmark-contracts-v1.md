# ADR 0001 — Benchmark suite, run and store contracts

- **Date** 2026-12-07
- **Status** M2 implementation candidate, pending independent review
- **Requirements** BEN-002/003/004/006/007/008/010, DAT-001/002/003, REL-002/003 and AT-10

## Suite and schedule

`suite_revision = 1` identifies the closed TOML format. The [suite JSON Schema](../../schemas/benchmark/v1/suite.schema.json)
describes the value obtained after parsing TOML. Runtime validation also checks
unique instance IDs, nonblank workload labels, UTF-8 byte limits (256 per
label, 2,048 per prompt and 256 KiB for the file), absolute executable and
scenario paths, divisibility of rounds and a maximum of 10,000 scheduled
trials. Optional TOML fields can be omitted. `validate` reads and hashes the
exact file bytes, checks `--sha256` when supplied, and prints the schedule
without executing a provider. The same digest pin can be used with `run`.

Provider IDs are suite-local, while the build ID comes from the executable's
discovery reply. Several instances can use the same adapter or executable.
Revision 1 recognizes `mock`, `resut-engine`, `mflux` and `diffusers` as
adapter kinds. M2 implements the mock and its closed settings for mode and
scenario path. Running an instance of another adapter kind returns
`unsupported`. Configured host policy and comparison category are retained
as input for later checks. Mock settings and outputs are synthetic.

Rounds default to the instance count and must be a positive multiple of
that count. The first round follows suite order. Each subsequent round
rotates left by one instance. This yields ABBA for two instances and balances
position across rounds. Carryover balance is outside this schedule's
guarantee. Every block starts and loads the provider where applicable, runs
one resident cold trial on the first prompt and seed, runs warmups and
measured trials, then tears down and verifies termination. Defaults are one
warmup and five measured repetitions per prompt/seed case. Each repetition
visits prompts first and seeds in their declared order for each prompt.
Per-invocation generation includes its own start, load and unload. Only
warmup trials carry the warmup exclusion flag.

## Records and resume

The [run JSON Schema](../../schemas/benchmark/v1/run.schema.json) identifies
`run_revision = 1`. A run stores the exact suite copy by SHA-256, the
absolute source path for local resume checks, the schedule, environment and
provider identities. Each trial carries its own ID, suite-local instance
and reported build IDs, block position, warmup exclusion, start and finish
Unix timestamps in milliseconds, status, failure details, requested and
effective settings, and output and diagnostic references with hashes and
provenance. Provider job ID is null when the interface supplies none. A
settings mismatch records each differing key, including missing and
additional values. These timestamps support audit and ordering. Duration
and resource measurement are scheduled for M3.

`resume RUN_ID` verifies the immutable suite and compares the original source
bytes when the source still exists. If it has been moved or removed,
resume uses the verified immutable copy. `--suite FILE` selects an explicit
comparison file and requires its exact bytes to match. Resume checks the
macOS build, architecture, model, CPU, physical memory, hashed host UUID and
runner executable digest, as well as each provider's executable and
scenario digests and its reported build identity. A mismatch refuses resume
without changing completed results. Each active block rechecks its provider
pins before and after execution. If a change is detected, the run is
invalidated.

The store commits finished trials incrementally and enforces one committed
record per run and trial ID. Each `block_results` entry describes one block
attempt, identified by its zero-based schedule index and one-based attempt
number. A trial's round and position locate its scheduled block, and
`block_attempt` identifies the recorded attempt. The attempt records its
reserved trial ID range and advances `started_trials` before dispatching
each trial, so an interruption can leave an admitted slot without a
finished trial record. An admission records intent to dispatch. Only a
finished row records a verified outcome.

Resume skips finished blocks and skips committed trials in per-invocation
blocks. An interrupted resident block starts a new recorded attempt with
fresh IDs above all previously reserved IDs. It runs the whole block,
including startup, cold generation, warmups, measured repetitions and
teardown. The original attempt is marked `interrupted` and excluded from
statistics by default. Its committed trials remain unchanged. Statistical
consumers use the attempt's `excluded_from_statistics` flag along with
each trial's warmup flag and kind. Outputs are verified when produced and
when read from the store. A new attempt can produce different bytes.

Provider failure ends the run. Resuming a compatible terminal run returns
its existing result.

## Store and process ownership

`RESUT_BENCH_DATA_ROOT` selects an absolute data root. The default is
`~/Library/Application Support/de.brampf.resut.benchmark/`. An exclusive
advisory lock at `runner.lock` covers the run or resume and its teardown.
A second writer to that root receives `busy` immediately. A worker in a
separate process group owns the lock and provider processes. If the CLI
dies, including by SIGKILL, the worker observes parent exit and attempts
documented shutdown followed by M1 process-tree cleanup before releasing
the lock. This recovery requires the worker to survive. It inherits M1's
limits on observing detached descendants.

Provider scratch is in a private directory under `scratch/`, separate from
the durable `store/` directory. Each trial gets a fresh scratch directory.
`probe` uses private temporary scratch. The runner imports only verified
output bytes and retained stderr. Providers receive scratch destinations.

The SQLite index uses bundled SQLite, rollback journals and
`PRAGMA user_version = 2`. The writer stages each content-addressed object
on the same volume, fsyncs the file, renames it to its SHA-256 pathname, and
fsyncs its directory before committing the rows that reference it. Store
reads verify referenced bytes and digests. The next writer reclaims
unindexed object files and abandoned private scratch under the lock.
Cleanup touches only reserved store and scratch paths. User exports live
outside those directories and are never pruned. Object payloads are capped
at 256 MiB total and 256 KiB per object. `RESUT_BENCH_OBJECT_LIMIT_BYTES`
can tighten the total cap. The SQLite database is capped at 64 MiB with
separate transient space for a rollback journal. Quota exhaustion returns
`disk_full` and preserves committed evidence. A subsequent writer can
retry the same run if capacity is available.

The runner inspects a store's revision read-only before acquiring a writer
lock or creating store files. Unsupported revisions are refused without
migration, record interpretation or cleanup. Store revision 1 was used by
the first review candidate and lacks the block-attempt history required
by this contract. The revised candidate opens those stores read-only and
refuses operations on them. Listing and showing known
stores use a read-only connection. A journal requiring recovery may need a
writer before records are available again.

## Exit status and compatibility

`validate`, `run`, `resume` and `runs list|show` emit one JSON document.
Structured refusals carry `status` and `detail`. Check the status as well
as the exit code to distinguish errors with the same code. For a terminated
CLI or a storage error after run creation, use `runs list` to find the
persisted run ID.

| Code | Meaning |
|---|---|
| 0 | Successful validation, query, run or probe. Discovery can report unavailable providers. |
| 1 | I/O or store failure, disk full, checksum or integrity failure, unrecognized store revision, provider crash or invalid provider output, or settings mismatch. |
| 2 | Usage error, invalid suite, or unsupported suite revision. Usage diagnostics go to stderr. |
| 3 | Unsupported adapter or required capability unavailable. |
| 4 | Process termination could not be verified. |
| 5 | Run store busy. |
| 6 | Incompatible resume or invalidated run. |
| 124 | Phase deadline exceeded. |
| 130 | Cancelled by SIGINT. |
| 143 | Cancelled by SIGTERM or CLI parent disappearance, if the worker can return a result. |

Suite, run and store revisions evolve independently. Compatible fixes may
ship in a patch release. Before 1.0, breaking public changes require a
minor version bump, a new affected contract revision and migration
guidance. On or after 1.0, normal SemVer applies. Revision 1 readers reject
unknown suite keys and unsupported revisions. Fixtures and generated
schemas are versioned with the source. Regenerate the checked-in schemas
from the repository root with
`cargo run --locked -p resut-bench --example write_schemas`.
