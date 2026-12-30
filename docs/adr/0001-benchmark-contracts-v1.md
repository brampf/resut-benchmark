# ADR 0001 — Benchmark suite, run and store contracts

- **Date** 2026-12-07
- **Status** Updated by the M4 implementation candidate, pending independent review
- **Requirements** BEN-002/003/004/006/007/008/009/010, DAT-001/002/003/005, REL-002/003 and AT-10

## Suite and schedule

`suite_revision = 1` identifies the closed TOML format. The [suite JSON Schema](../../schemas/benchmark/v1/suite.schema.json)
describes the value obtained after parsing TOML. Runtime validation also checks
unique instance IDs, nonblank workload labels, UTF-8 byte limits (256 per
label, 2,048 per prompt and 256 KiB for the file), absolute mock executable
and scenario paths, divisibility of rounds and a maximum of 10,000 scheduled
trials. Optional TOML fields can be omitted. `validate` reads and hashes the
exact file bytes, checks `--sha256` when supplied, and prints the planned schedule
without executing a provider. The same digest pin can be used with `run`.

Provider IDs are suite-local, while the build ID comes from the executable's
discovery reply. Several instances can use the same adapter or executable.
Revision 1 recognizes `mock`, `resut-engine`, `mflux` and `diffusers` as
adapter kinds. The mock accepts mode and scenario settings. The Engine
accepts a sibling CLI and daemon pair, a model-store path, and a workload
profile. Guidance is workload-specific and omitted for Qwen Turbo and FLUX 3. Engine paths and the cooperating lock can be relative
to the source suite directory. Other adapter kinds return `unsupported`.
Runs retain the effective host policy and comparison category.

Rounds default to the instance count and must be a positive multiple of
that count. The first round follows suite order. Each subsequent round
rotates left by one instance. This yields ABBA for two instances and balances
position across rounds. Carryover balance is outside this schedule's
guarantee. Every block starts and loads the provider where applicable, runs
one mock resident cold trial on the first prompt and seed, runs warmups and
measured trials, then tears down and verifies termination. The Engine records
its fresh start and first generation as distinct process-cold and model-cold
trials. Its later trials verify residency before warm generation. For Qwen Turbo and FLUX 3 the
same schedule records first and follow-up jobs, since each reads its weights.
The inventory checks first and follow-up handle state. Defaults are one
warmup and five measured repetitions per prompt/seed case. Each repetition
visits prompts first and seeds in their declared order for each prompt.
Per-invocation generation includes its own start, load and unload. Only
warmup trials carry the warmup exclusion flag.

## Records and resume

The [run JSON Schema](../../schemas/benchmark/v7/run.schema.json) identifies
`run_revision = 7`. It adds a required other-CPU observation to every trial
and an optional host-policy limit. Readers retain
[revision 6](../../schemas/benchmark/v6/run.schema.json) with first and follow-up
jobs and Engine nanosecond and count observations, as well as
[revision 5](../../schemas/benchmark/v5/run.schema.json) and its Engine
measurement lease outcomes,
[revision 4 records](../../schemas/benchmark/v4/run.schema.json),
[revision 3 records](../../schemas/benchmark/v3/run.schema.json) and
[revision 2](../../schemas/benchmark/v2/run.schema.json). A run stores the exact suite copy by SHA-256, the
absolute source path for local resume checks, the schedule, environment and
provider identities. Each trial carries its own ID, suite-local instance
and reported build IDs, block position, warmup exclusion, start and finish
Unix timestamps in milliseconds, status, failure details, requested and
effective settings, and output and diagnostic references with hashes and
provenance. Provider job ID is null when the interface supplies none. A
settings mismatch records each differing key, including missing and
additional values. These timestamps support audit and ordering.

`resume RUN_ID` verifies the immutable suite and compares the original source
bytes when the source still exists. If it has been moved or removed,
resume uses the verified immutable copy. `--suite FILE` selects an explicit
comparison file and requires its exact bytes to match. Resume checks the
macOS build, architecture, model, CPU, physical memory, hashed host UUID and
runner executable digest, as well as each provider's executable and
scenario digests and its reported build identity. For Engine instances this
includes the sibling daemon digest. A mismatch refuses resume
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

Provider failure ends the run. Before admitting the measured schedule, the
runner starts a private Engine probe per instance, validates the daemon's
live capabilities against the interface revision and workload, then stops
the probe and verifies termination. Probes submit zero jobs and produce zero
trials. An incompatible revision or unverified probe termination refuses
the run before measurement. An unsupported workload is recorded on the
instance, and the measured schedule retains only admitted slots in their
planned order. Resuming a compatible terminal run returns its existing result.

## M17 compatibility

FLUX 3 uses the existing revision 6 job phases, stage observations and
effective settings. Suite revision 1, run revision 6, store revision 3,
report revision 1 and evidence bundle revision 2 still describe the
same layouts. Comparison revision 2 applies when both selected instances
are Resut Engine and both records use run revision 6 or later. It adds
Engine versions, effective optimizations and descriptive PNG evidence,
and permits an explicit threshold-free comparison. Comparisons involving
an older run or a non-Engine instance use revision 1. Precision trade-offs
continue to use descriptive estimates. No package version bump or store
migration is required.
[Comparison contract](../reports.md#engine-comparisons-in-revision-2)

## M18 compatibility

Suite revision 1 admits the optional `maximum_other_cpu_percent` field.
An omitted field serializes as absent and existing suite bytes and digests
continue to work. A suite that uses the field requires an M18 reader because
older revision 1 readers reject unknown keys. Run revision 7 requires a new
trial metric. Store revision 3 keeps the same tables and objects. Resume
retains the original policy and verifies the suite bytes as before. The
threshold commitment still predates the first recorded non-warmup trial,
including one later excluded for other CPU load.

Run revision 7 selects report revision 2. A comparison involving run revision
7 selects comparison revision 3 and retains the Engine-specific additions
when both sides qualify for them. A study report containing revision 7
records uses study revision 2. Earlier runs retain their report and
comparison layouts. Bundle revision 2 and its measurement vocabulary stay
in force. The optional suite extension and versioned new outputs require
neither a package version bump nor a store migration.

## Metrics and host controls

Each generation records an elapsed observation from the monotonic host
clock. The boundary begins immediately before spawning the child or
exchanging the resident request and ends at output verification or
failure. If a per-invocation exchange fails, the measurement stops before
forced cleanup. A result verified after its deadline keeps the elapsed
measurement and `deadline_exceeded` status. Warmup setup and collection
after verified generate are outside this timing boundary.

The runner waits for its own child with `waitid(WEXITED | WNOWAIT)`, queries
`proc_pid_rusage(RUSAGE_INFO_V4)` for that child's
`ri_lifetime_max_phys_footprint`, then reaps it with `wait4` to obtain
`ru_maxrss`. The two process-scope byte counters use the `high_water`
method. Resident trials poll live `ri_resident_size` and
`ri_phys_footprint` after sending the generate request until observing its
reply. The trial records separate `sampled_peak` values, the count of live
kernel samples and the configured target interval. The event loop and
macOS scheduling can shift the actual timestamps or miss short peaks.
The same lifetime counters are collected on resident teardown and stored
on the block attempt. A metric records measured, estimated or unavailable
status. Unavailable data includes a null value and a reason.

For every timed trial, including Engine process-cold startup, the adapter
reads `host_statistics(HOST_CPU_LOAD_INFO)` immediately outside the wall-time
interval. It takes wrapping 32-bit deltas of user, system and nice ticks and
converts them using `sysconf(_SC_CLK_TCK)`. From this total it subtracts
`proc_pid_rusage` user and system time for the run worker, its reaped children,
its CLI supervisor and live owned provider processes. Each sampled process contributes its
reaped-child time as well. The Mach timebase converts these counters to
seconds. An identified provider process born within the interval contributes
its time since birth. The existing Engine startup identification supplies
the detached daemon where applicable. CPU sampling uses owned identities
and their direct-child queries, with no new system-wide process census,
polling thread or unrelated process names.

These reads are sequential and include boundary skew and tick rounding,
which matter most on short trials. The runner clamps negative residuals
within the aggregate tick-resolution bound to zero. macOS can return cached
host snapshots without timestamps. The runner treats identical snapshots and
total tick counts inconsistent with elapsed time as unavailable. Idle ticks
serve only this consistency check. [Apple XNU host statistics](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/host.c)

Missing readings,
unverifiable ownership and inconsistent deltas produce an unavailable
metric with a reason. Work attributed to kernel or driver processes for the
benchmark's GPU jobs stays in the residual when macOS cannot separate it.
The optional limit accepts 0–10,000 percent of one logical CPU. A measured
value above the limit or an unavailable reading excludes the trial from
statistical and export eligibility. The run continues and study runs always
use the record-only behavior.

The immutable suite defines the sample interval and recovery policy. Older
revision 1 suites can omit these fields and use the explicit M3 defaults
documented in the [README](../../README.md#measurement-and-host-policy).
Sampling accepts 1–60,000 ms and recovery accepts 0–300,000 ms. Memory
pressure warnings and critical states fail the screen. Free memory below
15%, swap growth greater than 512 MiB over the captured run baseline,
and a thermal warning fail the default policy. The process screen matches
configured names exactly and excludes owned processes by PID and start
time. Default names are empty. When macOS withholds some process names,
an incomplete screen reports visible matches as a lower bound and still
enforces them. A partial census records the observed match list as
`estimated` with its reason, including an empty list. Only a complete
empty presence screen clears a recorded competitor violation. A failed
census is unavailable. macOS inputs come from the memorystatus
pressure sysctl, the read-only `memorystatus_get_level` percentage,
the swap usage sysctl, IOKit thermal warning level and libproc names.
The thermal probe maps normal, warning and critical. Other successful
IOKit return levels, including Danger (5) and Trap (110), are recorded as
unavailable with the numeric level in the reason.

The M6 activity screen uses a separate exact-name list,
`active_competing_process_names`. It defaults to empty. The default inclusive
threshold is `active_competitor_min_cpu_percent = 10` (range 1–10,000) and
the default window is `active_competitor_window_ms = 250` (range 1–1,000).
The initial sample runs whenever the list is configured. Each match carries
PID, name and a CPU observation in `active_competitors`. The runner divides
the delta in cumulative user and system time from `proc_pid_rusage` by elapsed
`mach_absolute_time` in the same timebase. A value of 100% corresponds to a
fully occupied logical CPU. Owned identities are excluded at both boundaries.
A changed identity, a process visible at only one boundary, or a failed CPU
read yields an unavailable observation. A partial census still enforces a
visible busy process. macOS exposes no public per-process GPU counter. The
screen uses CPU activity as a proxy.
[Apple XNU CPU accounting](https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/osfmk/kern/bsd_kern.c#L1182-L1198)

Real Klein suites enable `keep_awake`, which defaults to false. Before
provider discovery and while holding the cooperating lock, the run worker
takes `PreventUserIdleDisplaySleep` and `PreventUserIdleSystemSleep` using
`IOPMAssertionCreateWithName`. Each acquired ID is released when the worker
leaves the run, including partial acquisition and early refusal. The
assertions are process-scoped and leave settings unchanged.
`IOPMCopyAssertionsStatus` supplies the system-wide display level and
`IOPMAssertionCopyProperties` supplies the worker's two levels. The run
records three independent boolean observations at baseline and at every
block boundary. An unavailable level includes a reason. Unless all three
are verified active at baseline, the runner records `host_refused` before
provider discovery. Resume reacquires and verifies the assertions before
probing providers. A failed verification on resume keeps the saved run
available for a later attempt. Boundary failures feed the existing
host recovery policy.

The runner stores the run baseline and each block's preflight and teardown
checks. A check retains its first host snapshot, the last retry snapshot
when it polls, elapsed recovery time and outstanding violations. Recovery
waits in intervals of up to 100 ms within the configured window. An activity
retry reserves its sampling window before it starts. An unavailable field
leaves the existing violation state in place. A missing swap
baseline disables the swap delta check for that run. Resume keeps that
baseline and makes a fresh admission check. The default `refuse` policy
records a refused block attempt when its admission check fails. When
recovery after teardown fails, it keeps the completed block, counts it in
`finished_blocks`, and records the violation in `host_after`. If another
block is scheduled, the run ends `host_refused` before creating that
block's attempt. After final teardown, the run completes with the same
host evidence. Under `compromised`, successful blocks with remaining
violations are completed
for scheduling and excluded from statistics. A trial's displayed
`host_compromised` flag includes pre-block and post-teardown findings
without rewriting its committed data. Provider and cleanup failures
still stop the run regardless of host policy.

Observation studies select `on_recovery_failure = "record"` and declare a
`study_sample_interval_ms`. Revision 4 retains in-block samples and the
teardown polling series with elapsed time and measured recovery outcome.
Memory recovery failures allow the next block. Process activity, thermal
and power checks still apply. The run carries the study label, and timing
comparisons refuse it.
[Study method and limitations](../validation/M7-z-image-recovery.md)

The optional `cooperating_lock` file is held by the same worker
before provider discovery through teardown and host recovery. Both
runner and cooperating locks use exclusive nonblocking `flock`; use
`lockf -k` for external holders so processes continue to lock the same
inode. The runner leaves the lock file in place.

## Store and process ownership

`RESUT_BENCH_DATA_ROOT` selects an absolute data root. The default is
`~/Library/Application Support/de.brampf.resut.benchmark/`. An exclusive
advisory lock at `runner.lock` covers the run or resume and its teardown.
A second writer to that root receives `busy` immediately. A worker in a
separate process group owns the lock and provider processes. If the CLI
dies, including by SIGKILL, the worker observes parent exit and attempts
documented shutdown followed by M1 process-tree cleanup before releasing
the lock. This recovery requires the worker to survive. Before provider
startup for either a probe or a measured block the worker syncs a
pending-provider record. If the worker dies or teardown is unverified, the
next run or resume returns exit 4 and records any affected measured block
as compromised.
[Process observation and recovery limits](../adapters/engine.md#measurements-and-interruption)

Mock provider scratch is under private `scratch/`, separate from the durable
`store/` directory. The Engine gets private data and runtime paths in the
system temporary directory. Each trial gets a fresh scratch directory.
`probe` uses private temporary scratch. The runner imports only verified
output bytes and retained stderr. Providers receive scratch destinations.

The SQLite index uses bundled SQLite, rollback journals and
`PRAGMA user_version = 3`. The writer stages each content-addressed object
on the same volume, fsyncs the file, renames it to its SHA-256 pathname, and
fsyncs its directory before committing the rows that reference it. Store
reads verify referenced bytes and digests. The next writer reclaims
unindexed object files and abandoned private scratch under the lock.
Cleanup touches only reserved store and scratch paths. User exports live
outside those directories and are never pruned. Object payloads are capped
at 256 MiB total and 20 MiB per object. `RESUT_BENCH_OBJECT_LIMIT_BYTES`
can tighten the total cap. The SQLite database is capped at 64 MiB with
separate transient space for a rollback journal. Quota exhaustion returns
`disk_full` and preserves committed evidence. A subsequent writer can
retry the same run if capacity is available.

The runner inspects a store's revision read-only before acquiring a writer
lock or creating store files. Unsupported revisions are refused without
migration, record interpretation or cleanup. Revision 3 requires the host
and metric fields introduced with run revision 2. Keep existing revision 1
or 2 stores intact and use the matching earlier runner to read or export
their evidence. Select a fresh `RESUT_BENCH_DATA_ROOT` to start new runs
with the M3 runner. Listing and showing current stores use a read-only
connection. A journal requiring recovery may need a writer before records
are available again.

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
| 5 | Data-root or cooperating lock busy. |
| 6 | Incompatible resume or invalidated run. |
| 7 | Host policy refused work. |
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
