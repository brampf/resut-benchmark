# PLAN — Resut Benchmark

Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md).
Roles and review flow: [AGENTS.md](AGENTS.md). Development (the headless benchmark core)
starts after this gate is reported and the user approves continuing.

Status values: `todo` · `in-progress` · `review` · `needs-user` · `done` · `blocked` (reason).

## G2 — External provider feasibility

- **Status:** done (Claude review 2026-12-06: approve, no blocking findings; merged to `main`)
- **Result:** MFLUX and Diffusers each completed five measured Klein 4B trials on the
  reference Mac and produced a valid Z-Image Turbo smoke image. Z-Image exceeded the
  post-run swap limit for both providers; Siliconed and Draw Things generation remain
  unverified. Review follow-ups 1–5 (counterbalanced order, RSS versus footprint,
  Z-Image swap recovery, Siliconed qualification, interface-only adapters) feed the
  milestones below.
- **Record:** scope, user-authorized setup, candidate `fce52bc`, checks and review
  wording moved verbatim to [G2 provider validation](docs/validation/G2-providers.md#gate-record).
  Raw evidence: ignored `artifacts/g2/` with `SHA256SUMS`.

## Headless benchmark core (M1–M9)

**Focus:** the Benchmark is the current priority for the program. Resut Studio is
deferred to the end of the program.

Planned 2026-12-07 by Claude from the requirements, the G2 report and review, and
the Resut Engine's public interface at `c5b8643`. Revised the same day for the
user's priority: the Benchmark should measure the effect of Engine speed and
memory optimizations between builds and compare progress with other providers.
The decision owner decided U1–U6 as recommended on 2026-12-07 and approved M1.

**Primary goal: Engine build-versus-build comparison.** One run can measure
several Engine builds side by side. Separate runs can be compared across builds.
`compare` flags speed and memory changes against thresholds declared before the
candidate is measured. This lands in M4 (Engine provider instances and paired
runs) and M5 (compare and reports). The cross-provider comparison follows in M6.

**Order.** M1 → M2 → M3 → M4 Engine provider → M5 reports and compare → M6
MFLUX and Diffusers → M7 Z-Image swap recovery → M8 evidence export → M9
Siliconed (conditional). This is the requested order, and no dependency forces
another. M4 needs only M1–M3. M5's golden tests use mock runs, and its real check
uses M4's Engine runs. M6 reuses M3's collectors and M5's reports. M7 needs all
three Z-Image providers from M4 and M6. M8 needs real Engine trials from M4.

Milestones use `M` IDs so they do not collide with the requirement gates. M2
delivers G4's suite and run contracts, and M8 completes G4's export conformance.
G9 distribution and release, BEN-014 quality judgments and Draw Things are later
work and are not planned here.

### Rules for every milestone

These carry the five G2 follow-ups into every milestone.

- **Engine independence (BEN-001, ARC-002).** No Cargo dependency, path,
  submodule or build step refers to `resut-engine`. Each Engine provider instance
  is an external executable at an explicitly configured path. The workspace
  builds and its full suite passes on a machine with no Engine installed and no
  sibling checkout. Copied Engine schemas and fixtures are data under
  `schemas/engine/v1/`, with their Engine commit and SHA-256 recorded.
- **Interface-only adapters (G2 follow-up 5, GOV-001).** An adapter acts only on
  documented outputs: exit status, declared machine-readable stdout, declared
  output files and its own process observations. Stderr is retained as a
  diagnostic artifact and never parsed for control flow or values. No adapter
  imports, reads or derives behavior from provider source, tracebacks or import
  lines. Each adapter documents its interface sources in
  `docs/adapters/<provider>.md` with versions and access dates.
- **Distinct memory metrics (G2 follow-up 2, BEN-009, DAT-005).** Maximum RSS,
  peak physical footprint and any provider-internal allocator counters are
  separate metrics with their own source, scope and method. They are never
  summed, substituted for each other or reported under one label. A counter
  the OS cannot provide is `unavailable` with a reason and never zero.
- **Counterbalanced order (G2 follow-up 1, BEN-008).** Every run with more than
  one provider instance uses the recorded schedule from M2. This includes two
  builds of the same Engine. A single-order comparison is labelled as such and
  is not accepted as a baseline.
- **Z-Image gate (G2 follow-up 3).** No Z-Image timing or memory baseline, and no
  Z-Image build-versus-build verdict, before M7 is accepted and the decision
  owner has frozen its recovery policy (U3). Z-Image smoke generation is allowed
  and is not a baseline.
- **Siliconed (G2 follow-up 4).** No milestone launches, queries or writes to
  Siliconed or its helper unless the decision owner has authorized M9 (U4).
- Real-provider runs are opt-in with `RESUT_BENCH_REAL=1` and take place only on
  the reference Mac. Sessions that need the GPU run unsandboxed under the
  workspace decision of 2026-12-05. On the shared reference Mac every real run
  holds the workspace GPU lock through the M3 cooperating-lock option.
- Every milestone ends with `cargo fmt --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` passing (with `--locked` once the lockfile exists). It
  updates README, CHANGELOG and `docs/provenance/sessions.md`.

### Technical decisions

Claude made these decisions during planning. An implementer who finds one
infeasible records the evidence and stops instead of substituting another.

1. **Workspace layout.** Rust edition 2024, resolver 3, a stable toolchain in
   `rust-toolchain.toml`, a committed `Cargo.lock` and
   `CARGO_TARGET_DIR=build/target`. The crates are `crates/runner` (library and
   the `resut-bench` binary), `crates/adapters` (provider trait and adapters) and
   `crates/reporting` (added in M5), following requirements §13. The mock
   provider is a separate unpublished workspace binary,
   `crates/mock-provider`, and is never part of a distributed artifact. This
   keeps the §13 layout. A test-only binary is the only way to exercise real
   process trees, signals and hangs.
2. **The mock is a real external process.** Tests drive the mock through the
   same spawn, pipe, signal and wait path as real providers. A scenario file or
   arguments select its behavior: per-invocation or resident lifecycle, hang in
   any phase, crash, nonzero exit, malformed or missing output, missing
   capability, slow start, child and grandchild processes, memory growth, and
   a configurable build identity and speed or memory factor. The last two let
   the build-comparison path be tested without an Engine. An in-process fake
   would not test BEN-004.
3. **Provider lifecycle.** The interface has the BEN-002 phases: discover,
   capabilities, preflight, start, load, warmup, generate, collect, unload, stop
   and verify termination. Each phase returns `Supported(outcome)` or
   `NotApplicable(reason)`. A per-invocation provider reports start, load and
   unload as part of each generate. A resident provider reports them as
   separate phases. No phase assumes cold and warm timing exist. Every phase has
   a deadline from the suite, with a documented default.
4. **Owned process trees (BEN-004).** The runner starts each provider in a new
   process group and records the PIDs it observes. Teardown first uses the
   adapter's documented stop, then sends SIGTERM to the owned group, then SIGKILL
   after a grace period. It signals only PIDs whose start time and parent chain
   match the recorded tree, never a PID read from a file or found by name.
   Termination is verified before the next phase. A provider that escapes the
   group (for example by daemonizing) must be stopped through its documented
   interface. Otherwise the trial is marked compromised.
5. **Run store.** The default data root is
   `~/Library/Application Support/de.brampf.resut.benchmark/`. The
   `RESUT_BENCH_DATA_ROOT` absolute override is used by all tests. The store
   uses SQLite through `rusqlite` with the bundled feature for run and trial
   indexes. Outputs, logs and the immutable suite copy are content-addressed
   files, written to a temporary file, synced and renamed before the row commits.
   Requirements §11 proposes this design. It matches the Engine's ADR 0007
   pattern, and the bundled build keeps the store independent of the system
   library version. No provider ever receives a writable path inside the store.
   Provider output goes to a per-trial scratch directory, which the runner
   verifies and then imports.
6. **Suites and provider instances.** Suites are TOML with
   `suite_revision = 1`. Unknown keys are rejected. The digest is SHA-256 over
   the exact file bytes, and the run keeps an immutable copy. The JSON Schema
   for suites and run records is published under `schemas/benchmark/v1/`.
   A suite lists provider *instances*, not provider kinds. Each instance has a
   suite-local ID, an adapter kind (`mock`, `resut-engine`, `mflux`,
   `diffusers`), its explicit executable paths and its provider-specific
   requested settings. The same kind may appear several times. The runner stores
   requested and effective settings and reports every mismatch (BEN-006,
   BEN-007).
7. **Counterbalanced schedule.** A run consists of `rounds` rounds. Each round
   runs every instance's full block once: start, cold trial where applicable,
   warmups, measured repetitions, teardown and recovery check. Block order
   follows a cyclic Latin square, so `rounds` must be a multiple of the number
   of instances. For two instances, such as a baseline and a candidate Engine
   build, this gives the ABBA pattern. The default is one warmup and five
   measured repetitions per block (requirements §9.3), with `rounds` equal to the
   number of instances. The schedule is computed before the first trial and
   stored in the run. This balances position against drift. It does not claim
   carryover balance, and the report says so.
8. **External measurement.** Wall time uses the host monotonic clock from spawn
   or request to verified output. For per-invocation providers, the runner
   collects the child's `ru_maxrss` and its lifetime maximum physical footprint
   from macOS resource usage (G2 relied on the same counters through
   `/usr/bin/time -l`). Both are labelled `high_water` with process scope. The
   runner does not query its own process. For resident providers, whose lifetime
   counters never reset per trial, the runner samples the owned daemon's RSS and
   footprint during each trial at an interval set in the suite. These are
   labelled `sampled_peak` with sample count and target interval. The block's
   lifetime high-water is recorded separately. Measurement types follow the
   Engine's published `Observation` semantics
   (measured/estimated/unavailable), so export maps one-to-one.
9. **Host controls (BEN-003).** Before each block and after each teardown, the
   runner records memory pressure level, free-memory percentage, system swap
   used, thermal state and a list of competing processes. Competing processes
   are matched by configured names and owned trees are excluded. Recovery
   tolerances come from the suite's `host_policy` and are fixed before the run.
   A failed recovery check waits up to a bounded recovery window. If recovery
   still fails, the next block is refused and the run stops with a structured
   status, or the result is marked compromised, as the policy declares.
   Defaults until U3 are the G2 screening values: 15% free-memory floor,
   512 MiB swap increase over the run baseline, and no thermal warning.
10. **Locks.** The runner holds an exclusive advisory lock under its data root
    for the whole run. Optionally it also holds a configured cooperating lock
    file with `flock` semantics, the same lock `lockf(1)` takes, such as the
    workspace `logs/gpu.lock`. The path is configuration and is never
    hard-coded.
11. **Engine contract consumption.** The Engine adapter copies the published
    revision 1 schemas and conformance fixtures. It checks
    `resut --version --json` and `resut capabilities --json` against a pinned
    inclusive revision range before any work (Engine ADR 0004). It validates
    every machine document it reads against the copied schemas. It branches on
    exit codes and stable error codes only (Engine ADR 0001). Each block uses its
    own `RESUT_DATA_ROOT` and `RESUT_RUNTIME_ROOT`. Engine 0.3 and later can
    read BF16 from the pinned Hugging Face snapshot with a private scratch
    store. Explicit stores keep the Hub isolated. The adapter issues no
    download, import, conversion or removal commands during a run.
12. **Engine provider phases.** Process-cold means a fresh `resut start`.
    Model-cold means the first generate in a daemon epoch for that model. Warm
    means a later generate with the model resident, confirmed by
    `model list --json` residency. Provider-internal values (`mlx_peak_bytes`
    and active, cached and estimated bytes) are imported with source
    `engine_result` and their published scope. They sit next to the external
    process metrics and never replace them.
13. **Binary pinning (REL-015).** Every provider entry point, Python
    interpreter and venv lock (`pip freeze` digest) is hashed at preflight and
    again at teardown. For an Engine instance this covers both `resut` and the
    sibling `resutd` it launches. A change invalidates the block, and `resume`
    refuses incompatible trials. See U6 for the Engine measurement lock.
14. **Engine build identity and instances.** An Engine instance's label comes
    from what the build reports: `git_commit`, `dirty`, `variant`,
    `engine_version`, `profile` and `features` from `resut --version --json`,
    plus the measured digests of `resut` and `resutd`. The suite-local ID is
    only a name. A Cargo rebuild overwrites `build/target/release` in place, so
    each build to be compared must be in its own directory (for example a copied
    pair under `build/engines/<commit>/`). Preflight refuses two instances with
    the same `resutd` digest unless the suite declares an explicit A/A control.
    A `dirty` build is accepted but labelled
    not reproducible in every report and comparison. If an instance's
    capabilities do not accept the suite's model revision, profile or settings,
    that instance is `unsupported` for the workload and is never coerced.
15. **Comparison verdicts.** `compare` reads a thresholds file whose SHA-256
    and creation time are recorded before the candidate's first measured trial
    (BEN-012). It holds a relative budget per metric and phase: process-cold,
    model-cold and warm wall time; external RSS and footprint; and the Engine
    allocator peak. For each metric it reports both medians, the relative delta
    with its denominator, and a 95% percentile-bootstrap interval for the ratio
    of medians. The bootstrap uses a fixed seed, recorded with the resample
    count. The verdict is `regressed` or `improved` when the whole interval lies
    beyond the budget, `within_budget` when it lies inside, and `inconclusive`
    when it straddles a bound. Each outcome has its own exit status, so CI can
    gate on `regressed` and treat `inconclusive` separately. An interval rather
    than a bare median stops a five-sample run from claiming a change it cannot
    support (requirements §9.3 step 6). Fixing the seed makes verdicts
    reproducible.

### M1 — Workspace, provider lifecycle and mock provider

- **Status:** done (Claude review 2026-12-07: approve, no blocking findings; merged to `main`)
- **Role:** Codex implementation session (sandboxed; no GPU) · **Branch:**
  `m/M1-workspace-mock`
- **Candidate:** `868fa582dc548016296a5d6544306b31c0e949a0`
- **Checks (pure tier, sandboxed arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  and `cargo test --locked --workspace` passed with no `resut` or `resutd` on
  `PATH`. Five integration tests passed, including 19 applicable phase
  deadlines. The subprocess fixture runs under the interruption test.
  `cargo tree --locked --workspace --edges normal,build,dev` showed no Engine
  crate. The built CLI passed discovery and probes in both modes. Actual CLI
  SIGINT and SIGTERM during generate returned 130 and 143 with the three owned
  PIDs gone in each case.
- **Known limits:** macOS process backend and external mock only. Verification
  covers the observed owned tree and process group. A process that detaches and
  reparents between observations can escape a snapshot. Real providers, GPU,
  and other platforms were not tested.
- **Review:** candidate `868fa58` (+ status commit `b33074a`). The reviewer read
  the full diff and ran `cargo fmt --check`, locked Clippy, and
  `cargo test --locked --workspace` three times (5 passed, 1 subprocess fixture,
  about 7 s each, no flakes). `cargo tree` had no Engine crate, and the CLI
  checks covered discovery, probes in both modes and usage exit code 2. No test
  temporary directories were left behind. Acceptance met: every phase in both
  modes, a hang per applicable phase at its deadline, distinct fault statuses,
  stderr not affecting outcomes, no orphan after a hang or runner interruption,
  and the unrelated same-name process survived. Follow-ups (not blocking):
  1. `probe` creates its scratch directory beside the executable. M2 moves
     scratch under the run store or a private temporary root (decision 5) so an
     installed, read-only binary still works.
  2. An escaped descendant (setsid or a daemon) is reported compromised, but no
     test covers it. M4 must test this path. `resut start` launches `resutd`,
     which is stopped only through `resut stop` (decision 4).
  3. A phase that succeeds after its deadline has passed is reported as
     `deadline_exceeded`. This is conservative and acceptable. Keep it
     documented when M3 adds timing.
- **Outcome:** a building Cargo workspace whose `resut-bench` binary drives the
  mock provider through every lifecycle phase as a real external process, with
  owned-process cleanup proven by tests.
- **Do:** create the workspace from technical decision 1. Define the provider
  trait, capability model and phase outcomes (decision 3), and the
  interface-only adapter contract (stdout, exit, declared files; stderr retained
  only). Implement process-group spawning, per-phase deadlines, cancellation on
  SIGINT/SIGTERM and verified termination (decision 4). Build the mock provider
  with per-invocation and resident modes and the scenarios from decision 2.
  Implement `resut-bench engines discover --json` and a minimal
  `resut-bench probe --provider mock` that runs one lifecycle without a store.
  Document the exit codes this milestone introduces.
- **Acceptance:** tests exercise every phase in both lifecycle modes, including
  `NotApplicable` phases. They cover a hang in each phase ending at its deadline;
  a crash; malformed, missing and extra output; and a missing capability. Each
  produces a distinct structured status (BEN-002). A simulated hang, and an
  interruption of the runner mid-generate, leave no owned process or grandchild
  alive. An unrelated process with a matching name survives (BEN-004). A test
  proves stderr content does not change any outcome. `cargo tree` shows no Engine
  crate. The full suite passes with no Engine on `PATH`.
- **Stop:** no run store, suites, real providers or measurement collectors yet.
  No placeholder tests.

### M2 — Suites, run store, schedule and resume (G4 contracts)

- **Status:** done (Claude review 2026-12-07: approve after B1 fix; merged to `main`)
- **Role:** Codex implementation session (sandboxed) · **Branch:**
  `m/M2-suites-runs`
- **Candidate:** `71ac92e2c5549008f6f4eef6da5ef9da13cec406`
- **Review:** Claude requested changes on `400d6f8` (+ status commit
  `7111601`). The reviewer ran the pure suite three times, with 15 tests
  passing each time. B1 required visible resident block attempts. The revised
  candidate preserves interrupted trials, excludes their attempt from
  statistics by default, and reruns the full block under fresh trial IDs.
  Review follow-ups N1 (direct worker SIGKILL) and N2 (stop on first failed
  trial) retain their current behavior. N1 is tracked for M4.
  Re-review of `71ac92e` (+ `035fbb2`): B1 resolved. Resident resume now marks
  the earlier attempt interrupted and excluded, and reruns the whole block as
  attempt 2 with fresh IDs above every planned ID. It no longer replays work or
  needs identical output bytes. A SIGKILL by the worker before the status update
  is covered because `begin_block` marks the earlier attempt interrupted in the
  same transaction. The reviewer ran fmt, locked Clippy and the full suite three
  times (16 tests, no flakes). Approved.
- **Checks (pure tier, sandboxed arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  and `cargo test --locked --workspace` passed. Sixteen tests passed (eleven M2
  and five M1). The two subprocess fixtures ran under their parent tests.
  SIGKILL coverage verifies cleanup, unchanged trials in the interrupted
  resident attempt, a complete replacement attempt with unique IDs, and
  skipping committed per-invocation trials. Schema fixtures, position
  balance, identity and compatibility refusals, read-only installation,
  lock contention, quota failure and the file-to-SQLite crash window also
  passed. The dependency tree had no Engine crate and neither Engine
  executable was on `PATH`.
- **Contracts:** [ADR 0001](docs/adr/0001-benchmark-contracts-v1.md) records
  the revision freeze, exit status, storage and resume policies.
- **Known limits:** External mock on macOS only. SIGKILL recovery covers the
  CLI while its cleanup worker survives and inherits M1's process observation
  limits. Disk-full evidence uses the store quota, and atomicity evidence is
  from process termination rather than hardware power loss. SQLite store
  revision 2 adds attempt history and refuses revision 1 stores from the
  first review candidate read-only. Real providers, GPU, resource collectors
  and host policy enforcement are outside this check.
- **Outcome:** `validate`, `run`, `resume` and `runs list|show` work end to end
  with the mock, including several instances of one provider kind. Trials
  persist incrementally and survive a kill.
- **Do:** implement suite revision 1 with provider instances (decision 6). It
  covers model identity and revision, prompts, dimensions, seeds, steps,
  scheduler, precision, repetition and warmup policy, rounds, host policy,
  comparison category and per-instance settings. Publish the suite and run JSON
  Schemas with fixtures. Build the run store (decision 5), the runner lock
  (decision 10, without the cooperating option), the counterbalanced schedule
  over instances (decision 7) and per-trial records. Records include instance
  ID, the build identity the instance reported, trial ID, provider job ID when
  available, schedule position, timestamps, warmup exclusion, status, failure
  reason, requested and effective settings, output hashes and provenance
  (DAT-001/002, BEN-008). Record the environment identity, and treat any
  environment change on resume as a new run or an explicit invalidation
  (BEN-010). Bound disk use, keep user exports, and handle unknown store
  revisions read-only (DAT-003). Record the M2 contract freeze, exit codes and
  compatibility policy in an ADR under `docs/adr/`.
- **Acceptance:** suite tests accept valid fixtures and reject unknown keys,
  wrong types, a digest mismatch, an unsupported revision and duplicate instance
  IDs. A run with two mock instances that report different build identities
  stores each trial under the right instance and identity. Schedule tests prove
  position balance for two and three instances and reject `rounds` that are not
  a multiple of the instance count. The same suite and seed reproduce the same
  schedule. Killing the runner mid-run (SIGKILL in a test) and then resuming keeps
  every finished trial, accepts no duplicate trial ID and leaves no orphan
  process (AT-10). Resume after a changed suite digest or provider digest is
  refused. A second runner instance gets a structured `busy` status and does not
  contend (BEN-003). Tests cover a disk-full write (simulated quota or injected
  error) and an atomic-commit crash window.
- **Stop:** no external memory collectors, host checks or real providers. Report
  output is JSON records only.

### M3 — External measurement and host controls

- **Status:** done (approved by Claude on 2026-12-07; merged to `main`)
- **Role:** Codex implementation session (sandboxed, no GPU) · **Branch:**
  `m/M3-measurement-host`
- **Candidate:** `4786ca5c9cf8a5a35f0f7ce75aa3cc7201c7417f`
- **Round 1 review:** Claude requested changes on `17bdd42` after passing
  fmt, locked Clippy and two pure-tier workspace test runs. B1 required a
  failed teardown check under `refuse` to stop the next block while preserving
  the completed block, its trials and the teardown evidence. The revised
  candidate stops before writing an attempt for the next block. The run
  completes if the check follows its final block. The two refuse regressions
  reproduced B1 before the fix, and all three teardown-policy tests now pass.
- **Checks (pure tier, sandboxed arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`, and
  `cargo test --locked --workspace` passed. The full suite passed 28 tests on the revised candidate,
  with the two subprocess fixtures exercised by their parent tests.
  M3 coverage includes distinct RSS and footprint on the real mock process,
  stored resident peaks and lifetime counters, unavailability with reasons,
  late-success deadline timing, injected host refusals and compromise,
  recovery, process-name coverage and owned-PID exclusion, and contention
  with a separate `lockf` holder. A separate pure-tier run measured
  [mock collector overhead](docs/validation/M3-collectors.md).
- **Round 2 review:** Claude approved `4786ca5` (record commit `f71424d`).
  The fix keeps the completed block and stops before the next one, and the
  `compromised` policy is unchanged. Claude reran fmt, locked Clippy and two
  full workspace test runs (28 tests, no flakes).
- **Reference tier (unsandboxed, run by Claude after direct user confirmation
  on 2026-12-07):** Mac17,16, 64 GB, macOS 27.2.1, debug build of `f71424d`.
  `RESUT_BENCH_HOST_COUNTERS=1 cargo test --locked -p resut-bench --test
  m3_measurement reference_mac_counters_match_time_l -- --ignored --nocapture`
  passed. Maximum RSS: runner 19,283,968 B, `/usr/bin/time -l` 19,283,968 B.
  Peak footprint: runner 18,104,656 B, `/usr/bin/time -l` 18,104,680 B
  (tolerance 2 MiB). One mock per-invocation trial, no GPU or providers.
- **Known limits:** Mock and macOS only. Resident sampled peaks can miss short
  transients. IOKit thermal levels outside the normal, warning and critical
  mappings, including Danger (5) and Trap (110), are unavailable. Sandbox
  restrictions limit pressure, swap, thermal and
  process-name coverage. Unavailable inputs leave gaps in screening, and a
  partial name scan can still enforce visible matches. Existing process-tree
  observation limits apply. Run format 2 and store revision 3 preserve older
  stores without writes or migration.
- **Outcome:** every trial carries externally measured wall time, maximum RSS
  and peak footprint as distinct metrics. Every block is gated by recorded host
  state and a predeclared recovery check.
- **Do:** implement decision 8, with the per-invocation collectors and the
  resident sampler (interval and sample count recorded; collector overhead
  measured against the mock and recorded). Implement decision 9: pressure, free
  memory, swap, thermal state, competing-process screen, bounded recovery
  window, and refuse or compromised outcomes. Add the cooperating-lock option
  (decision 10). Map every metric to the measured, estimated and unavailable
  observation model with unit, source, scope and method (DAT-005).
- **Acceptance:** the mock's memory-growth scenario yields RSS and footprint
  values that differ and are stored as separate metrics. A test proves they are
  never merged. A metric the platform withholds is `unavailable` with a reason,
  never zero (AT-14 for the black-box fixture). A sampled resident peak records
  sample count and interval. Injected host states (pressure, swap growth above
  tolerance, thermal warning, competing process) each refuse the next block or
  mark the trial compromised as declared, and recovery within the window lets
  the run continue. The cooperating lock blocks while another holder has it,
  tested with a second process. On the reference Mac, a short unsandboxed check
  confirms the real counters against `/usr/bin/time -l` for one mock run. That
  check is recorded with its tier.
- **Stop:** no real image providers yet.

### M4 — Resut Engine provider and build-versus-build runs

- **Status:** done (approved by Claude on 2026-12-07 after the real tier passed; merged to `main`)
- **Role:** Codex implementation session (sandboxed, pure tier) · **Branch:**
  `m/M4-engine-provider`
- **Candidate:** `6d3baee511c3964e9919bad8dd7d403d7235ab7e`
- **Review round 1:** Claude requested changes on `8648008` (status commit
  `ca097df`) after passing the pure-tier checks. B1 required measurements
  for a daemon that detaches before the start CLI's process tree captures it.
  The revised candidate records `tree` or `census` as the identification
  method. A unique new identity at the pinned daemon path supports read-only
  collection. A detached stand-in yielded sampled RSS and footprint and
  lifetime footprint. Two new identities yielded unavailable observations
  with the count as their reason.
- **Review round 2:** Claude approved the B1 fix in `dd78f79` (status commit
  `b236b51`) after fmt, locked Clippy and two pure-tier runs of 41 tests.
  The first real-tier attempt found B2. The revised candidate verifies live
  capabilities in an unmeasured probe for each instance and verifies probe
  termination before measured work. A stand-in reproduced the stopped-daemon
  error before the fix. Tests cover probe ordering and cleanup,
  incompatibility, excluded unsupported instances and refusal when probe
  termination cannot be verified.
- **Review round 3:** Claude approved the B2 fix in `b60ad57` (status commit
  `53470fc`) after fmt, locked Clippy and two pure-tier runs of 42 tests.
  The second real-tier attempt found B3. The revised candidate derives
  effective precision from all reported component weights. The original
  fixture and the real Engine's uniform component layout both match
  `bf16`. Mixed weights produce a mismatch and retain the component list.
  Schema-valid equivalent integer representations for dimensions and steps
  compare equally.
- **Contract source:** Engine commit
  `deb3d234567fc6231f57396a7324814ff584d661`.
  [Copy manifest](schemas/engine/v1/SHA256SUMS) ·
  [M4 input record](docs/provenance/sessions.md#2026-12-07--m4-implementation).
- **Checks (sandboxed pure tier, arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`
  and `cargo test --locked --workspace` passed (44 tests), with neither
  `resut` nor `resutd` on PATH. The vendored manifest verified and the tests
  checked 94 labelled cases across 18 fixture documents.
  `cargo tree --locked --workspace` showed no Engine crate. Tests ran the
  paired stand-ins in ABBA order, verified binary pins and artifact hashes,
  exercised A/A, dirty builds, early compatibility and workload refusals,
  residency checks, and recorded distinct CLI, daemon and allocator metrics.
  The escaped-daemon and direct-worker-SIGKILL regressions reported
  compromised blocks, covering M1 follow-up 2 and M2 N1.
- **Known limits:** If the tree missed the daemon and the census returns
  zero or multiple new identities, daemon memory is unavailable. Census
  identities are used only for measurements. macOS wait4 lifetime RSS is
  unavailable for the Engine daemon. Unverified termination preserves
  scratch and blocks further runs in that data root until the operator
  verifies cleanup.
- **Real tier, failed first attempt (Claude, 2026-12-07):** On the reference
  Mac, unsandboxed after direct user confirmation, the reviewer copied the
  only available release pair to `build/engines/{baseline,candidate}/` and
  used `build/engine-klein-aa.toml` with `aa_control = true` and executable
  paths relative to `build/`. The pair reported commit `a08c410`,
  `dirty = false` and profile `release`. The SHA-256 prefixes were
  `7334d1e2` for `resut` and `41b624cf` for `resutd`.
  `resut-bench run` exited 1 after 0.27 s with status
  `provider_failure` and detail
  `unavailable: daemon is stopped; run resut start`.
  `runs list` was empty and no `resutd` remained. With private Engine roots,
  `resut --version --json` succeeded and `resut capabilities --json` returned
  the structured `unavailable` error while the daemon was stopped.
- **Real tier, failed second attempt (Claude, 2026-12-07):** On the same
  reference Mac, unsandboxed after direct user confirmation, the reviewer
  reused the A/A pair and suite from the first attempt. Run
  `7f88d978dd0ca978842cb3c660db389a` exited 1 after 16.7 s with status
  `failed`. The probe passed and the process-cold trial took 44.4 ms.
  The daemon was identified by `tree`. Model-cold generation took 15.35 s
  and produced a verified PNG, then block 0 failed on `settings_mismatch`
  in `generate`: requested precision was `bf16` and effective precision
  was null. The Engine reported `text_encoder`, `denoiser`, `scheduler`,
  `vae` and `pixels`, all with `bf16` weights. The adapter had looked
  for the fixture's `transformer` component. No `resutd` remained.
  Binary digests and the sorted model-store stat snapshot were unchanged.
- **Review round 4:** Claude approved the B3 fix in `6d3baee` (status commit
  `ee68a28`) after fmt, locked Clippy and two pure-tier runs of 44 tests, with
  no Engine crate.
- **Real tier, passed third attempt (Claude, 2026-12-07):** reference Mac
  (Mac17,16, 64 GB, macOS 27.2.1), unsandboxed after direct user
  confirmation, under `logs/gpu.lock`, with the same A/A pair (`a08c410`) and
  suite as before. Run `2cb3022b1d7679ff69d50650ab2b6bc1` completed in 136 s:
  blocks baseline, candidate, candidate, baseline, all `complete`, no host
  violations, the daemon identified by `tree` in every block. Each block had a
  process-cold start (36–69 ms), a model-cold generation (13.25–13.41 s), one
  warmup and five warm generations. Warm wall-time medians: baseline 3,359 ms
  (3,332–3,391, n = 10), candidate 3,294 ms (3,193–3,373, n = 10); for an
  identical build this spread is the A/A noise floor. Separate metrics per
  trial: CLI high-water RSS about 9.6 MB; sampled daemon RSS about 14.26 GB
  and footprint 15.85–16.31 GB (about 300 samples per warm trial at 10 ms);
  Engine allocator `mlx_peak_bytes` 16,462,658,390 B (job scope, identical
  for model-cold and warm), `mlx_model_load_peak_bytes` 14,078,506,566 B on
  model-cold, admission estimate 18,310,629,830 B. No `resutd` remained,
  both binary digests were unchanged, and the sorted model-store stat
  snapshot was unchanged. Run record kept at
  `build/engine-klein-data` and in the workspace log `M4-real-3.run.json`
  (outside the repository).
- **Follow-ups (not blocking):** the checked-in suite still needs two real
  builds for a true build-versus-build run; preparing a second Engine build is
  an Engine-side step. M5 verdicts should treat the A/A spread above as the
  noise floor when choosing budgets.
- **Outcome:** the Engine runs as an optional resident provider through its
  public CLI only. One suite can measure two or more Engine builds in the same
  counterbalanced run. This produces the first Engine Klein baseline.
- **Do:** copy the Engine's revision 1 schemas and conformance fixtures at a
  recorded Engine commit into `schemas/engine/v1/` with a SHA-256 manifest.
  Implement the Engine adapter (decisions 11–14): handshake and revision range,
  separate data and runtime roots per block, `start`, blocking `generate --json`,
  `model list --json` residency, `artifact` verification, `stop`, and
  termination verification of `resutd`. Label each instance with its reported
  build identity and binary digests, refuse identical builds unless the suite
  declares an A/A control, and label `dirty` builds. Map cold, model-cold and warm
  phases as decision 12 defines them. Import the result's allocator counters as
  provider-internal metrics. Treat refusal codes (`resource_refused`,
  `unsupported_*`, `incompatible_version`) as structured unsupported or failed
  trials, never as retries. Add `suites/engine-klein-builds.toml`: 512 × 512,
  four steps, seed 42, the G2 prompt, and two Engine instances (`baseline`,
  `candidate`) with two rounds. FLUX guidance is fixed at 1.0. Also document a
  short README workflow for preparing two builds side by side.
- **Acceptance:** contract tests validate every copied fixture and check
  compatible and incompatible version and capability documents. An out-of-range
  revision fails cleanly before work (AT-16). Tests run with stand-in executables
  that replay fixture documents with two different build identities, and need no
  Engine build. They show per-instance labelling, refusal of identical digests
  without an A/A declaration, a `dirty` label, and an instance that is
  unsupported for the workload. The full suite still passes with no Engine
  present (BEN-001). On the reference Mac, the store from U5 is used with two real
  Engine builds: the current `main` and either an earlier commit or an A/A copy
  if no second build exists. The paired Klein suite completes both rounds in
  ABBA order. It reports external wall time, RSS and footprint for the CLI and
  the sampled daemon separately. It reports Engine-internal allocator peaks
  separately, labels process-cold, model-cold and warm trials, and leaves no
  `resutd` running. Binary digests are unchanged at teardown.
- **Stop:** no verdicts or HTML yet (M5). No Z-Image timing. Never mutate the
  Engine model store, link Engine crates, or read Engine source beyond its
  README, schemas, ADRs and validation results.

### M5 — Reports and comparisons, including Engine build verdicts

- **Status:** done (approved by Claude on 2026-12-07 after the reference tier; merged to `main`)
- **Role:** Codex implementation session (sandboxed; read-only replay of
  M4 evidence) · **Branch:** `m/M5-reports-compare`
- **Candidate:** `f76a8869d18f7eb07cef469ff7c8d4781733851f`
- **Review round 1:** Claude requested changes on `dbe2026` (status commit
  `eaa5080`) after two passing pure-tier runs of 50 tests and an offline
  HTML check on a copy of the M4 store. B1 required byte-identical
  threshold copies to work in CI. The regression reproduced B1 on the
  original candidate. The revised candidate validates the timing of the
  stored commitment and matches its digest against the supplied file.
- **Checks (sandboxed pure tier, arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  and `cargo test --locked --workspace` passed (50 tests).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no Engine
  crate. Mock goldens covered regression, improvement, A/A, noisy small samples,
  fresh-checkout threshold timestamps, missing and late commitments,
  digest mismatches, and cross-run compatibility. Engine
  stand-ins covered dirty labels, instrumentation and embedded PNGs.
- **Checks (sandboxed read-only M4 evidence tier):** JSON and HTML for
  `2cb3022b1d7679ff69d50650ab2b6bc1` showed 32 trials and 28 embedded images.
  The copied HTML parsed offline. The store index and object hashes matched
  before and after the replay. The within-run comparison with the Klein
  example returned `thresholds_not_recorded` (exit 1) on the revised candidate.
  [Exact output and local reports](docs/reports.md#m4-read-only-replay).
- **Known limits:** The bootstrap treats eligible trials within each case
  as independent and the interval reflects that assumption. Offline HTML
  verification used a network-disabled parser and byte checks of embedded
  assets. Graphical browser verification remains pending.
- **Review:** round 1 requested changes on `dbe2026`: B1, compare rejected
  an identical, precommitted thresholds file whenever its own timestamps were
  newer (fresh clone, CI checkout or copy). Round 2 approved `f76a886`
  (status commit `ce06357`): the stored commitment and a digest match are the
  authority. Claude reran fmt, locked Clippy and two runs of 50 tests, and
  rendered the M4 run to HTML from a copy of its store: 20 MB, 28 embedded
  PNGs, no external references. Graphical browser verification was not done
  (the browser pane would not open a 20 MB file); the structure was checked as
  text. Optional follow-up: show readable units (ms, GiB) next to the raw
  nanoseconds and bytes in the HTML summaries.
- **Reference tier (Claude, unsandboxed after direct user confirmation,
  2026-12-07):** a fresh A/A run with the example thresholds copied first:
  `run --thresholds` recorded the commitment 39 s before the candidate's first
  measured trial. Run `c854565acb68fc3d569760ee294f4384` completed (ABBA,
  4 blocks, no host violations). Reports rendered in JSON and HTML.
  `compare --run … --baseline-instance baseline --candidate-instance candidate`
  exited 10 (`inconclusive`): 13 metric cases `within_budget`, and two
  `inconclusive` (warm wall time +4.6%, interval 0.999–1.109; model-cold CLI
  footprint +4.8%, n = 2). Warm times were 3.7–4.5 s and drifted upward within
  blocks (M4: 3.3 s). During the run an animated aerial wallpaper
  (`WallpaperAerialsExtension`, `VTDecoderXPCService`) was decoding video at a
  load average of about 4, and the IOKit thermal level was unavailable. So the
  verdict correctly refused to call a difference on an identical build under
  host noise. No `resutd` remained; binary digests and the model store were
  unchanged. Evidence in `build/m5-aa/`.
- **Follow-ups (not blocking):** add GPU-using background processes such as
  `WallpaperAerialsExtension` to the Klein suite's `competing_process_names`
  (or tell the operator to pause them) before real build comparisons. With two
  samples per side, process-cold and model-cold verdicts will often be
  inconclusive; more rounds are needed when those phases matter.
- **Outcome:** offline JSON and self-contained HTML reports, and a CI-usable
  `compare` that gives speed and memory verdicts between Engine builds, within
  one paired run or across separate runs.
- **Do:** add `crates/reporting`. Implement `report <run> --format json|html`
  with embedded assets and no network. The report shows aligned prompts, seeds
  and images; effective settings; per-instance build identity; raw trials;
  median, min–max and IQR where meaningful; counts, exclusions and failures;
  missing data with reasons; schedule order; host state; and comparability labels
  (BEN-011, AT-12). p95 appears only above a declared sample count. Implement
  `compare` (decision 15) in two forms. The within-run form
  (`compare --run R --baseline-instance A --candidate-instance B`) compares two
  instances of one paired run. The cross-run form
  (`compare --baseline R1 --candidate R2`) compares separate runs. It accepts only
  an identical suite digest, workload, comparison category and host policy, and
  matching environment identity (hardware, OS version). Any difference is
  rejected unless an explicit flag allows it, and then it is labelled in the
  output. Both forms take `--thresholds FILE`, flag budget breaches with distinct
  exit statuses, and also cover same-commit instrumentation pairs (BEN-012,
  GOV-005).
- **Acceptance:** golden tests on mock runs, with mock builds set 20% slower
  and 20% lighter, give `regressed` for time and `improved` for memory. An A/A
  mock pair gives `within_budget`. A three-sample noisy pair gives
  `inconclusive`. Further tests show that a thresholds file created after the
  candidate's first measured trial is rejected, that cross-run comparisons with
  a changed suite or OS are rejected without the flag and labelled with it, and
  that a `dirty` build carries its label into the verdict. Reports render missing
  metrics, failed trials, compromised blocks and mixed categories. The HTML opens
  offline from a copied directory, and a scan finds no external references. The
  M4 real paired run renders, and its comparison runs with a recorded thresholds
  file.
- **Stop:** no evidence-bundle export, quality judgments or GUI.

### M6 — MFLUX and Diffusers adapters and the cross-provider Klein baseline

- **Status:** done (approved by Claude on 2026-12-08 after the reference tier; merged to `main`)
- **Role:** Codex implementation session (sandboxed, pure tier) · **Branch:**
  `m/M6-mflux-diffusers`
- **Candidate:** `aeb60bd1d5f1d9443dda856e0a0a47a6beab7952`
- **Round 1 review:** Claude requested changes on `c4a48dc` after passing
  the pure tier. B1: the presence-based screen would reject an idle aerial
  wallpaper helper. N1: replace the unverified constraint suggestion with
  the verified `uv pip sync` commands. The reviewer recreated both G2 venvs
  with user approval and confirmed their live freezes, interpreter and
  launcher hashes, and the historical G2 summary values.
- **Round 1 addendum A1:** On 2026-12-07 the decision owner selected
  temporary display and system idle-sleep assertions. The real Klein suites
  enable `keep_awake`. The worker acquires both IOKit assertions before
  provider discovery and releases them when the run ends. Baseline and
  block-boundary records include the system display and both worker
  observations. An absent or unreadable baseline assertion is a recorded
  `host_refused` before provider discovery.
- **Checks (pure tier, sandboxed arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  and `cargo test --locked --workspace` passed (63 tests). The full locked
  dependency tree has no Engine crate. Neither `resut` nor `resutd` was on
  PATH. The CLI validated all three Klein suites. Stand-ins verified that
  a matching idle process passes, a busy process refuses with its CPU
  percentage stored, and the presence screen still refuses on presence.
  Tests cover activity policy validation, owned-process exclusion, and
  unreadable CPU observations. Injected power tests cover acquisition,
  recorded states, a boundary violation, and release after success,
  baseline refusal and partial acquisition. The original candidate also passed
  entry-point syntax compilation and a CLI missing-venv refusal. The full
  suite still exercises ABBA and Latin-square schedules, verified PNGs,
  memory metrics, pin refusals and AT-11.
- **Reference tier (Claude, 2026-12-08, reference Mac, user-confirmed):**
  candidate `aeb60bd`, release build. A first attempt (runs `4b837f6b…`,
  `f4e1ecf2…`) was correctly `host_refused` before any generation:
  `WallpaperAerialsExtension` used 52–69% CPU. Power assertions were held,
  recorded at baseline and block boundary, and released. The user chose to
  run anyway with a label: copies of both suites drop that one name from
  `active_competing_process_names` (header comment in
  `build/klein-4b-*-wallpaper-load.toml`). A 30 s monitor then showed it at
  0.0% CPU in all 19 samples, so the load did not recur during the runs.
  - Two-provider run `e14788b0…` (PATH `/usr/bin:/bin`, no `resut`):
    complete, ABBA (mflux, diffusers, diffusers, mflux), 24 trials ok, no
    host violations.
  - Three-provider run `3bfdee7e…`: complete, Latin square (E M D / M D E /
    D E M), 60 trials ok, no host violations. Engine process-cold median
    60 ms, model-cold 14.16 s, warm 3.40 s (n = 15).
  - G2 comparison (three-provider run; two-provider run within 4%): MFLUX
    wall 4.30 s vs 5.29 s (−19%), Diffusers 9.35 s vs 16.65 s (−44%).
    RSS and footprint match G2 within 1.3% (MFLUX 9.07 / 11.11 GiB,
    Diffusers 0.69 / 17.46 GiB). Explanation: the G2 trials (22:59 UTC on
    2026-12-05) overlapped the Klein HTTP download, which finished at
    23:25, and the Z-Image download, which finished at 00:01. The host then
    held 3.7 GiB of swap at 38% free memory, against under 1 GiB of swap and
    45% free here. Memory being unchanged while only time moved is consistent
    with contention rather than a provider change.
  - Images: Diffusers PNGs are byte-identical across trials and to G2
    (`8b8d553f…`). MFLUX PNG bytes differ per trial only in embedded
    EXIF/XMP metadata; all 30 decode to one RGB hash, equal to G2's decoded
    hash `23c2528c…`.
  - Teardown: no `resutd` left; `resut`/`resutd` digests unchanged; the
    Engine model store stat snapshot is unchanged; no display assertion held
    afterwards. Reports: `build/m6-real/{external,practical}-report.{json,html}`.
  - Venvs: recreated by the reviewer with the G2 commands after the user's
    direct approval, then synced to the G2 freezes (`logs/M6-venvs.md`).
- **Follow-ups (non-blocking):** store a decoded-pixel hash per PNG next
  to the file hash, so per-trial determinism is visible without re-decoding
  (MFLUX metadata makes file hashes differ). Find out why
  `WallpaperAerialsExtension` sometimes decodes video with a still desktop
  photo; the activity screen catches it either way.
- **Known limits:** MFLUX's qualified CLI exports neither resolved timesteps
  nor RNG identity. Diffusers reports timesteps and uses a CPU Torch generator
  for initial sampling. The comparison establishes practical performance
  only. Snapshot preflight reads the 18 pinned files before timing and can
  affect filesystem-cache state. Live venv metadata verifies the G2 freeze;
  installed module contents are outside that digest. The MFLUX launcher
  pin assumes the G2-generated launcher at its original checkout path.
  The activity threshold is 10% of one logical CPU over 250 ms. CPU is
  a proxy for competing work because macOS exposes no public per-process GPU
  counter. A process visible at only one sample boundary has unavailable CPU.
  [Adapter contracts](docs/adapters/klein.md) ·
  [Fixture provenance](docs/provenance/m6-g2-inputs.md)
- **Outcome:** `resut-bench` runs the pinned Klein 4B workload on MFLUX and
  Diffusers. One counterbalanced run compares them with the Engine in the
  practical-performance category, replacing the G2 single-order figures.
- **Do:** implement two per-invocation adapters against the G2-qualified
  interfaces. MFLUX 0.24.0 uses its published CLI and metadata JSON. Diffusers
  0.43.0 uses a small benchmark-owned Python entry point under
  `adapters/python/`. It is rewritten from the G2 interface findings, not
  imported from `drafts/`, and it emits one declared JSON result and a PNG. Both
  use the existing project-local venvs under `build/venvs/` and the pinned Hub
  snapshot. Preflight checks the snapshot digests from G2, the venv freeze digests
  and the entry-point hashes, and never downloads (BEN-005, NFR-005; Hub
  offline variables set). Record effective settings and the BEN-007 differences:
  scheduler, timesteps where exported, RNG and initial-noise support. Add
  `suites/klein-4b-practical.toml`, using the M4 workload with Engine, MFLUX and
  Diffusers instances in three rounds.
- **Acceptance:** the pure tier runs adapter contract tests against recorded,
  sanitized fixture outputs of both providers (no weights). On the reference
  Mac, a two-provider run with no `resut` executable available completes in ABBA
  order (AT-09, BEN-001). The three-provider suite completes three rounds in
  Latin-square order. Both runs record RSS and footprint separately, decode and
  hash every PNG, and label the comparison practical performance with RNG and
  scheduler equivalence not established. A numerical-equivalence claim is
  refused (AT-11). Host recovery passes at every block boundary, or the run
  records the refusal. The M5 report compares medians and ranges with the G2
  figures and explains any difference.
- **Stop:** no Z-Image timing. No new provider installs or version changes
  beyond those G2 authorized.

### M7 — Repeatable Z-Image swap recovery

- **Status:** done (approved by Claude on 2026-12-08; U3 Z-Image policy adopted by the user on 2026-12-08; merged to `main`)
- **Role:** Codex implementation session (sandboxed pure tier) ·
  **Branch:** `m/M7-z-image-recovery` · **Go-ahead:** 2026-12-07.
- **Review (Claude, 2026-12-08):** approved and merged to `main`; the
  milestone stays `needs-user` only for U3. The reviewer reran the U3 replay
  from the validation doc (34/34 blocks pass, recovery 2–6 ms) and the full
  suite on the merge.
- **Candidate:** `e086a8030c4b45a80e68687d3b1c61c0f8661f7d` (analysis and N1).
  Claude approved tooling `2645663` in round 1 without blocking findings.
  The reviewer passed fmt, Clippy, 70 workspace tests, and an Engine-free
  Cargo dependency tree.
- **Reference tier (Claude, user-confirmed 2026-12-08):** Mac17,16, M5 Pro,
  64 GB, macOS 27.2.1 (26B131), release build `43efe3d`. All five suites
  completed, with 34 blocks and 70 successful trials. Evidence is retained
  read-only in ignored `build/m7-review.zOsCrT`.

  | Suite | Run ID |
  | --- | --- |
  | 01 Z-Image provider order | `7ed975871cd379803f18d3f2bbb017ae` |
  | 02 MFLUX model order | `468a0d09b061d5fc4828cb35a6dbf213` |
  | 03 Diffusers model order | `7e4ce170b8126f1819b2447ea76cf2a1` |
  | 04 Engine Z-only epochs | `4200f33644090fe0665e7ca39144b8ee` |
  | 05 Engine model-switch epochs | `92b729f702234ad39cc044588481fa78` |

  All ten conditions recovered repeatedly. Every block showed zero sampled
  swap growth and zero post-teardown swap delta, normal pressure and first
  qualifying recovery at 2–6 ms. The 30-second monitor stayed at 897.25 MiB
  swap. [Commands, evidence hashes and observation tables](docs/validation/M7-z-image-recovery.md)
- **Proposed U3 policy:** 55% free at admission and recovery (15% reference
  floor plus the largest observed 40-point drawdown), 512 MiB swap growth
  over the run baseline, 30 seconds to recover, and refusal after failed
  recovery. Keep normal pressure, the thermal-warning check, activity screen,
  keep_awake and the cooperating GPU lock. The study supports the common
  gate for all three providers with counterbalanced scheduling and no
  added order restriction. Replay passed 34/34 admissions and 34/34
  recoveries. [Policy example and replay](docs/validation/M7-z-image-recovery.md#example-and-replay)
- **Checks (sandboxed pure tier, arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`,
  `cargo test --locked --workspace` (71 passed), and
  `cargo tree --locked --workspace --edges normal,build,dev` (no Engine crate).
  Verified all six evidence hashes and ran the documented replay from a
  separate store copy. N1 coverage verifies partial empty process lists
  retain an estimated observation with their reason and cannot clear a
  prior presence violation. Visible matches still trigger the screen.
- **Known limits:** Run baselines were 88–90% free, with one lightly loaded
  host state and no preloaded-host condition. IOKit thermal level was
  unavailable (`0xe00002f0`). Process-name coverage was partial and CPU
  activity is a proxy for GPU contention. The one-second sampling cadence
  can miss brief peaks. The study did not exercise the proposed admission
  boundary or delayed recovery.
- **Outcome:** evidence-based, repeatable host recovery for Z-Image on each
  provider that generates it. A proposed recovery policy goes to the decision
  owner before any Z-Image timing baseline or Z-Image build verdict.
- **Do:** with the runner's host controls, run repeated Z-Image Turbo blocks
  per provider (Engine, MFLUX, Diffusers) at the pinned revision. Each block runs
  a fixed small workload, separated by teardown and a bounded recovery window.
  Record swap, free memory and pressure before, during (sampled) and after each
  block. Record time-to-recovery and whether swap returns within tolerance. Vary
  the order of providers and of FLUX/Z-Image blocks to separate model, provider
  and carryover effects. For the Engine, include a standalone Z-Image daemon epoch
  and an alternating FLUX/Z-Image epoch, because G6c's CLI serving recovered but
  its combined replay did not. Report observations only. Do not tune providers
  to pass.
- **Deliver:** `docs/validation/M7-z-image-recovery.md` with commands,
  observations, which conditions recover repeatably, and a proposed Z-Image
  `host_policy`: tolerances, recovery window, minimum free memory and block
  order constraints. Include a recommendation for each provider.
- **Acceptance:** at least three repeated blocks per provider, or a documented
  reason why a provider cannot reach that number. Every block's host state is
  retained. The proposed policy is reproducible from the recorded runs. Status
  ends `needs-user` for U3.
- **Stop:** no Z-Image timing or memory baseline, and no change to the Klein
  host policy.

### M8 — Evidence-bundle export (G4 completion)

- **Status:** done (approved by Claude on 2026-12-08 after one fix; merged to `main`)
- **Role:** Codex implementation session (sandboxed) · **Branch:**
  `m/M8-export`
- **Candidate:** `adc37f084fea8f53442818143f29084753765f93`.
  The user gave the go-ahead on 2026-12-07 under U2 option a.
- **Review:** Claude committed `309bb0a` because the linked worktree index
  was unwritable, reproduced the real-data checks, and raised B1 in round 1.
  Claude approved `adc37f0` in round 2. B1 preserves recorded compiler flags
  and refuses private flags before publication. N1 takes `suite_revision`
  from the stored suite.
- **Checks (sandboxed pure tier, arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`
  and `cargo test --locked --workspace` passed (69 tests). Neither Engine
  executable was on PATH. The locked workspace dependency tree with normal,
  build and dev edges had no Engine crate. The vendor manifest verified and
  all nine published bundle cases produced their labelled results. Tests
  covered closed shapes, duplicate names and output collisions, portable
  paths, symlink substitution, measured and estimated observation mapping,
  unchanged empty and benign compiler flags, refusal without publication
  for private flags in both export modes, the stored suite revision,
  unsupported producer identities, and competing publishers with a single
  complete destination.
- **Integration checks with main at `da78097`:** formatting, locked Clippy
  and all 77 workspace tests passed. The locked dependency tree contained
  no Engine crate. `write_schemas` reproduced the suite v1 and run v4
  schemas byte-for-byte. The merged CLI replayed all 34 M7 study blocks
  under the adopted policy and exported and verified Engine trial 2 from
  both the saved M7 run `4200f33644090fe0665e7ca39144b8ee` and the M4 run.
- **Checks (sandboxed read-only stored-data tier):** M4 run
  `2cb3022b1d7679ff69d50650ab2b6bc1`, trial 2, exported and verified.
  A copy at another root verified with the data root set to an absent
  directory. A same-length byte change and a missing PNG each produced
  `integrity_failed` (exit 1). The entire Engine identity matched the stored
  trial, and CLI, daemon and allocator sources remained distinct. The
  manifest and PNG scan found no prompt, credential patterns or private
  absolute paths. MFLUX and Diffusers
  trials in both M6 runs returned `unsupported` (exit 3) with the
  provider-neutral identity detail. In the mixed run
  `3bfdee7e038a57d4b7ee591ccca16e5c`, all 21 eligible Engine bundles
  exported and verified. File lists and SHA-256 for all 100 files across the
  two input stores matched before and after the replay.
- **Known limits:** revision 1 only. Export covers successful Engine jobs
  with verified output, including warmups. The public Engine interfaces
  identify no released MCP reader, so the reader exchange was not run.
  No new provider or GPU workload ran. See the [export contract](docs/export.md)
  and [implementation provenance](docs/provenance/sessions.md#2026-12-08--m8-implementation).
- **Outcome:** immutable, portable exports that conform to the Engine-published
  evidence-bundle schema, verified with its fixtures and without an Engine
  install (BEN-013, DAT-002, DAT-004).
- **Do:** implement `export <run> --format evidence-bundle` and
  `verify-bundle <dir>`. Export one bundle per trial (the schema has one
  `trial_id`, `job_id` and engine identity). It writes `bundle.json` and portable
  relative outputs, publishes the directory atomically with exclusive creation,
  and omits prompts, diagnostics, credentials and absolute paths by default.
  Verification checks revision dispatch, closed shapes, portable-path rules,
  duplicate and colliding paths, byte lengths and digests (Engine ADR 0007).
  Map measurements one-to-one (decision 8). Under U2's recommended option, only
  Engine-provider trials export, each carrying its own build identity. Other
  providers return a structured `unsupported` status naming the missing
  provider-neutral identity, and nothing is fabricated.
- **Acceptance:** every copied evidence fixture gives its labelled result. A real
  M4 Engine trial exports, verifies, still verifies after being copied to
  another root, and fails with `integrity_failed` after tampering or a missing
  file. A secret and absolute-path scan of the bundle is clean. Exporting an
  MFLUX trial gives the documented unsupported status. Fixture exchange with a
  compatible reader runs only if a released Engine MCP reader exists. Otherwise
  that check is recorded as not run.
- **Stop:** no Engine schema edits from this repository. Schema changes are the
  Engine's, through U2.

### M9 — Siliconed resident-provider qualification (conditional)

- **Status:** done (approved by Claude on 2026-12-08; finding: no-go for a managed resident adapter with the current interface; merged to `main`)
- **Role:** Codex implementation session (sandboxed pure tier); Claude reviewer
  for the unsandboxed reference tier after direct user confirmation.
  **Branch:** `spike/m9-siliconed` · **Go-ahead:** 2026-12-07 within U4.
- **Probe candidate:** `2417f172a144e0de6e9fd6535b8dae1a4430f709`. Claude
  approved it on 2026-12-08 with no blocking findings.
- **Reference tier (Claude, 2026-12-08):** After direct user confirmation, the
  reviewer exported and decoded one Z-Image Turbo PNG from Siliconed 0.35
  (734), Compact 8-bit. The app and worker stayed resident. The helper exited 0.
  The probe exited 1 because its sandbox-container classification flagged four
  changes in the reported Application Support folder the user had approved for
  this run. [Validation and evidence manifest](docs/validation/M9-siliconed.md)
- **Recommendation:** no-go for a managed resident adapter with the current
  interface. Reconsider after documented ownership-safe quit and termination
  verification, exclusive use during runs, and pinning the app, helper and model
  variant. User-provisioned Standard is needed if BF16 weight parity is a goal.
- **Checks (sandboxed pure tier):** `bash -n`, `zsh -f -n`, `sh -n` on
  the probe and `perl -c` on the metadata helper. Eleven temporary stand-in
  scenarios covered PNG export/decode, the advisory 55% check, busy CPU and
  queue, a queue change before submission, license/install/readiness stops,
  generation failure, and outside-container changes after contact or generation.
  `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` (77 passed).
- **Known limits:** The initial idle response needs reviewer interpretation.
  The final JSON comparison and CPU samples cannot reserve the shared queue.
  The reported folder lacks a pre-contact baseline. Metadata comparisons
  cannot establish the absence of writes outside their coverage. One smoke
  generation cannot establish repeatable U3 recovery or benchmark timing.
- **Outcome:** a go/no-go finding on Siliconed as a resident provider, through
  its documented `silicontrol` interface only.
- **Do (once authorized, within the authorized scope):** pin the installed
  version and digests. Establish model inventory, license state and readiness
  without accepting licenses on the user's behalf. Run one Z-Image generation
  through `add --wait --out` (Siliconed does not list Klein), and map its
  lifecycle onto the provider interface. Record every app-state write it
  causes.
- **Acceptance:** a validation note with commands, observed writes and
  capabilities, and a recommendation. An adapter follows only on a go and a
  separate approval.
- **Stop:** no GUI automation, no license acceptance by an agent, no model
  downloads inside Siliconed, and no writes outside the authorized scope.

### M10 — Engine G7a follow-up: schema refresh, revision 2 export, measurement lease

- **Status:** done (approved by Claude on 2026-12-08 in round 1; merged to `main`)
- **Role:** Codex implementation session (sandboxed) · **Branch:** `m/M10-g7a`
- **Candidate:** `123d7a61db9e57bef7f09596aac2a4173818928e`.
- **Review:** Claude approved round 1 with no blocking findings. The vendored
  v1 schemas and fixtures and the v2 schema, fixtures and fixture output are
  byte-identical to Engine `7c7e9c5`, and both manifests verify. On the merged
  tree, formatting, locked Clippy and all 82 tests passed, with no Engine crate
  in the dependency tree. On copies of the stored data, MFLUX trial 2 of
  `e14788b01e3000a15c9bb0fc3ff6bda8` exported as revision 2, byte-identical to
  the retained bundle, verified, verified after relocation with no data root,
  returned `integrity_failed` (exit 1) after a one-byte change, and contained
  no prompt, credential or local-path text. M4 Engine trial 2 exported as
  revision 2 with `producer.kind = "engine"` and its daemon job ID, and
  verified. The stored M6 run and the M7 study replay still read. The Engine
  conformance check is the Benchmark verifier passing all 105 Engine fixture
  cases; no separate Engine-side validator exists.
- **Follow-ups (not blocking):** the first real lease validation runs with the
  G8a build-versus-build run, whose baseline is the G7a build `7c7e9c5`. The
  lease covers the block's private daemon endpoint only; cross-session GPU
  exclusion still relies on `$RESUT_GPU_LOCK`.
- **Engine history rewrite (2026-12-08):** the Engine rewrote its history for
  public release with unchanged content. Engine hashes recorded here, in
  `schemas/engine/*/SOURCE_COMMIT` and in Engine build identities refer to the old
  history; the Engine's `docs/provenance/history-rewrite.md` maps them (for example
  `7c7e9c5` is now `4bc95a1`, `deb3d23` is `0392ed3`, `a08c410` is `03c3518`). The
  Benchmark records an Engine build's `git_commit` as reported and never resolves
  it, so builds with old-history commits are accepted; reports cite the map.
- **GPU lock incident (2026-12-08):** Engine-side `lockf` without `-k` let two
  holders lock different inodes between about 15:02 and 17:20 local time. The
  Benchmark opens the lock path fresh for each run and never deletes it. Its
  last real run that day ended about 09:10, so no Benchmark measurement is
  affected and nothing needs re-measuring.
- **Checks (sandboxed pure tier, arm64 macOS 27.2.1, Rust 1.99.1):**
  `cargo fmt --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`
  and `cargo test --locked --workspace` passed (82 tests).
  `cargo tree --locked --workspace --edges normal,build,dev` contained no
  Engine crate. Both vendor checksum manifests verified. The 94 revision 1
  cases and 11 revision 2 cases matched their schema labels. Tests also cover
  optional replies, both external producer identities, and holder grant,
  refusal, early exit, generation error, cancellation and reaping before stop.
- **Checks (sandboxed read-only stored-data tier):** all 24 eligible bundles
  from M6 run `e14788b01e3000a15c9bb0fc3ff6bda8` and all 57 from
  `3bfdee7e038a57d4b7ee591ccca16e5c` exported as revision 2 and verified.
  MFLUX trial 2 of the first run passed the Engine v2 schema, relocation and
  privacy checks. A same-length byte change to the relocated PNG returned
  `integrity_failed` (exit 1). The manifest and PNG scan found no private
  paths or credential markers, and all image data chunks matched the source.
  The original bundle is retained under ignored `artifacts/m10/mflux-trial-2/`.
  M4 run `2cb3022b1d7679ff69d50650ab2b6bc1`, trial 2, verified in revision 1
  (exported by the Benchmark at `1563274`) and revision 2 with identical PNGs.
  File lists and SHA-256 for all 100 files across the two input stores matched
  before and after the checks.
- **Decisions and limits:** all new exports default to revision 2. External
  PNGs can contain private text and EXIF metadata. The exporter checks the
  full stored file, strips those chunks while preserving image data, and
  records the published bytes' digest. Engine PNGs retain their original
  bytes. The measurement lease begins after daemon readiness and protects
  generation. Absent G7a fields select digest pinning, which also runs for
  lease-capable builds. No Engine contract defect was found. A real G7a
  lease, real provider execution and GPU work were not run.
  [Export contract](docs/export.md) ·
  [Implementation provenance](docs/provenance/sessions.md#2026-12-08--m10-implementation).
- **Approval:** the user approved this follow-up ("Yes, after the merge"); the
  Engine coordinating session reported G7a merged to Engine main as `7c7e9c5`.
  The revision 2 MFLUX bundle is part of the Engine's G7a acceptance.
- **Outcome:** the Benchmark accepts replies from G7a Engine builds and from
  older builds, exports and verifies evidence bundle revision 2 for MFLUX and
  Diffusers trials with the Engine's provider-neutral producer identity, and
  holds the Engine measurement lease around Engine measurement blocks where the
  build supports it (U2, U6; BEN-013, REL-015).
- **Do:**
  - Refresh `schemas/engine/v1/` and its fixtures from Engine `7c7e9c5`
    `schemas/v1/`, add `schemas/v2/evidence-bundle.schema.json` and the revision 2
    evidence fixtures, update `SHA256SUMS` and `SOURCE_COMMIT`. The new fields
    are optional with no version bump (Engine decision); replies from older
    builds stay valid.
  - Export revision 2 bundles. Engine trials use `producer.kind = "engine"` with
    the build identity and daemon `job_id`; MFLUX and Diffusers trials use
    `producer.kind = "external"` with provider, version and only digests the run
    record actually holds, and no `job_id`. Nothing is fabricated. Which
    revision Engine trials export by default is the implementer's documented
    choice. `verify-bundle` reads revisions 1 and 2 and reports any other
    revision `unsupported`.
  - Engine adapter: when the build's capabilities or status show the
    measurement lease, acquire `resut measurement lock HOLDER --ttl-seconds N --json`
    for each measured block, keep the holder process alive, release it by
    terminating and reaping it, and record lease acquisition and release in the
    run record. Builds without the command keep the interim digest pinning
    (decision 13) and record that no lease was held. If the lease is not usable
    as published, record why and leave it as a follow-up instead.
- **Acceptance:** the vendor manifest verifies; every copied Engine fixture,
  revision 1 and 2, gives its labelled result. A real stored MFLUX trial from the
  M6 runs exports as revision 2, validates against the Engine v2 schema,
  verifies, verifies after copying to another root, fails `integrity_failed`
  after tampering, and passes the secret and absolute-path scan. M8's revision 1
  Engine exports still verify. Lease handling is covered by deterministic tests
  with a fake holder (acquire, refusal, early exit, release and reap). A real
  lease run against a G7a build needs the user's direct confirmation in the
  reviewer session, with Siliconed and Lamadu idle; otherwise it is recorded as
  not run.
- **Stop:** no Engine schema edits from this repository; Engine defects go back
  to the Engine coordinating session. No new provider installs, GPU or real
  provider runs without the user's direct confirmation.

### M11 — Z-Image benchmark runs and build verdicts under the U3 policy

- **Status:** done (approved by Claude on 2026-12-08 in round 1; merged to `main`)
- **Role:** Codex implementation session (sandboxed) · **Branch:** `m/M11-z-image-verdicts`
- **Candidate:** `d84166e6cfd4a1951b02e593cb95900ff7b0ffc8`.
- **Checks (sandboxed pure tier):** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (86 tests).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no Engine
  crate. The checked-in suite validated with ABBA order. Tests admitted the
  U3 settings and stricter limits, refused each weakened control and
  unpinned workload, and obtained a deterministic Z-Image verdict using
  Engine stand-ins. Study comparisons returned `invalid_comparison`,
  including with the cross-run compatibility override.
- **Checks (sandboxed read-only stored-data tier):** all five M7 runs and
  the G8a Z-Image study read successfully and replayed with
  `study --policy suites/m7/policy/z-image-replay.toml`. M7 qualified
  34/34 blocks in 2–6 ms. G8a qualified 4/4 blocks in 4–6 ms. The G8a study
  comparison returned exit 1 with the study label. The G8a Klein record also
  read successfully. File lists and hashes of both source stores matched
  before and after the checks.
- **Decisions and limits:** U3 retains the fixed 250 ms activity window.
  The proposed thresholds use the maximum within-build, within-condition
  spreads in G8a and the standalone M7 Engine observations. G8a used two
  different builds, with two samples per cold phase for each build. The
  proposed budgets allow 30% for process-cold wall time, 10% for model-cold
  CLI footprint and 5% for all other declared metrics.
  No GPU or real-provider execution ran in implementation. Real benchmark
  validation requires direct user confirmation in the reviewer session.
  [Budget derivation](suites/thresholds/engine-z-image.toml) ·
  [Implementation provenance](docs/provenance/sessions.md#2026-12-08--m11-implementation).
- **Review:** Claude approved round 1 with no blocking findings. Admission
  enforces every U3 value and retained control for any benchmark-mode suite
  whose primary workload is Z-Image; alternate workloads stay study-only.
  On the candidate, formatting, locked Clippy and all 86 tests passed. On a
  copy of the G8a store, `compare` refused the Z-Image study run (exit 1)
  and still gave the Klein run `improved`. The warm wall-time spread of 4.29%
  matches the G8a baseline build's own range (7.474–7.795 s).
- **Fixed thresholds (before any judged candidate is measured):**
  `suites/thresholds/engine-z-image.toml` SHA-256
  `16e2364dc83cef28ef3317a5d8ef3e65bc1e369c3ad32f9749ce57be205f4298`, suite
  `suites/engine-z-image-builds.toml` SHA-256
  `1457b2bc732564316ff9368991b372cb98649aaa27ae7f92774ee116dba49325`. Budgets
  come from M7 study runs `7ed975871cd379803f18d3f2bbb017ae` and
  `4200f33644090fe0665e7ca39144b8ee` and G8a study run
  `ecf8259560938fb32114fff5e9a8d60a`, using within-build spreads only.
- **Approval:** the user approved this on 2026-12-08 ("Yes, build it") after the
  G8a run showed Z-Image could only run as an observation study.
- **Outcome:** Z-Image runs in benchmark mode and `compare` gives build verdicts
  for it, under the host policy the user adopted in U3.
- **Do:**
  - Admit Z-Image suites outside study mode only with the pinned G2 workload
    and a host policy at least as strict as the adopted U3 policy: 55% minimum
    free memory, at most 512 MiB swap increase, a recovery window of at most 30
    seconds, refusal on recovery failure, plus the retained controls
    (normal pressure, thermal warning, activity screen, keep_awake, GPU lock).
    Anything looser stays refused with a clear status. Study mode keeps working.
  - `compare` accepts such Z-Image runs; study runs stay refused.
  - Add a checked-in Z-Image Engine build-versus-build suite and a Z-Image
    thresholds file. Derive the budgets from recorded evidence (the M7 study
    and the G8a study run) and document the derivation, as the Klein file does.
    Budgets are proposals for the reviewer; they do not change any frozen
    requirement tolerance.
- **Acceptance:** deterministic tests for admission (adopted policy accepted,
  each looser value refused, study unchanged) and for compare on Z-Image runs.
  Stored M7 study runs and the G8a study run still read and replay. Real runs
  need the user's direct confirmation in the reviewer session.
- **Stop:** no change to the U3 values or other requirements; no GPU or real
  provider runs from the implementation session.

### Decisions (decided by the user on 2026-12-07)

The decision owner accepted every recommendation below ("go with your
recommendations and start M1"). Each entry keeps its context and ends with
the decision.

- **U1 — Start development with M1.** M1 is sandboxed, uses no GPU, installs
  nothing outside Cargo dependencies and touches no provider.
  *Recommendation:* approve M1 now. Approve M2–M8 one at a time after each
  review, as with the Engine gates.
  **Decided:** M1 approved. Each later milestone is approved separately after the
  previous milestone's review.
- **U2 — Exporting non-Engine trials.** The Engine's evidence bundle revision 1
  requires an `engine` build identity, including the Engine version, git
  commit, Cargo.lock digest, profile and variant. An MFLUX or Diffusers trial
  cannot fill it without fabricating values. BEN-013 asks for conforming
  exports for all runs.
  - Option a: export Engine-provider trials only, and ask the Engine to add a
    provider-neutral producer identity in bundle revision 2.
  - Option b: defer M8 until the Engine publishes revision 2.
  - Option c: a Benchmark-owned bundle format for other providers. This departs
    from BEN-013.
  *Recommendation:* option a. It ships a verified export now, keeps the schema
  Engine-owned, and needs a small Engine follow-up milestone.
  **Decided:** option a. Export Engine-provider trials only. Engine follow-up:
  a provider-neutral producer identity in a later bundle revision.
  **Resolved (2026-12-08, M10):** Engine G7a published bundle revision 2 with
  an external producer identity; MFLUX and Diffusers trials now export.
- **U3 — Recovery tolerances (OD-07).** The Engine provider now lands in M4, so
  the Klein host policy is needed then, before MFLUX and Diffusers.
  *Recommendation:* adopt the G2 screening values (15% free-memory floor,
  512 MiB swap increase, no thermal warning) as the provisional Klein policy when
  M4's real tier starts. Revisit them after M6, once three providers have run
  under them. Freeze the Z-Image policy from M7's evidence before any Z-Image
  baseline or build verdict.
  **Decided:** the G2 screening values are the provisional Klein host policy from
  M4 onward. The Z-Image policy is frozen from the recovery evidence (M7 after the
  reorder) before any Z-Image baseline.
  **Z-Image decision pending:** M7 proposes 55% free memory at admission and
  recovery, a 512 MiB swap increase cap over baseline, a 30-second bounded
  recovery window and refusal on failure. Retain normal pressure, the
  thermal-warning and activity checks, keep_awake, the GPU lock and
  counterbalanced scheduling. All 34 recorded blocks passed admission and
  recovery replay on the lightly loaded reference Mac.
  **Decided (2026-12-08, "Adopt it"):** the proposed Z-Image host policy is
  adopted as proposed (`suites/m7/policy/z-image-replay.toml` values plus the
  retained controls). Z-Image timing baselines and build verdicts may use it.
  [M7 proposal and evidence limits](docs/validation/M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3)
- **U4 — Siliconed qualification.** Qualifying Siliconed launches its GUI app
  and writes to its own application state, and it may need interactive license
  acceptance. *Recommendation:* defer until M6 is accepted. Then authorize M9
  with writes limited to Siliconed's own container, no license acceptance by the
  agent, and no model downloads.
  **Decided:** Siliconed is deferred until the Engine provider (M4) is accepted.
  M9 then runs only within the scope above.
  **M9 scope interpretation (2026-12-08):** the reviewer found no Siliconed
  sandbox-container entry. After confirming Lamadu was idle, the user
  explicitly authorized one generation with app-state writes in the reported
  `~/Library/Application Support/Siliconed` folder, which served as Siliconed's
  own state container for this run. The authorization covered that generation.
- **U5 — Engine model source. Superseded on 2026-12-29.** The 2026-12-07
  decision used the retained converted Engine store as read-only
  configuration. The user superseded that decision with “Benchmark umstellen.”
  The checked-in BF16 suites use the pinned Hugging Face cache and the
  Benchmark no longer needs `g6a-model-store`.
  Comparing Engine builds older than 0.3 requires a converted store
  recreated by the user and supplied as `settings.model_store`.
- **U6 — Engine measurement lock (REL-015 / Engine REL-014).** The Engine's
  published maintenance lock grants an idle lease that stops new work, so it
  cannot protect a generating run. The Engine has no managed activation yet.
  *Recommendation:* accept digest pinning of `resut` and `resutd` before and
  after each block as the interim REL-015 control (decision 13). Ask the Engine
  for a lease that is compatible with measurement before it ships managed
  installation.
  **Decided:** digest pinning is the interim REL-015 control. Engine follow-up:
  a measurement lease that still allows generation.
  **Resolved (2026-12-08, M10):** Engine G7a published the measurement lease;
  the Engine adapter holds it per measured block on G7a builds and keeps digest
  pinning for all builds.

### M12 — Quantized workloads: Engine 8-bit and MFLUX 8-bit

- **Status:** done (approved by Claude on 2026-12-14 in round 2; merged to `main`) · **Role:** Codex implementation session (sandboxed,
  pure tier) · **Branch:** `m/M12-quantized-workloads`
- **Approval:** decision owner, 2026-12-14 ("Start M12").
- **Candidate:** `05169ebdac2c16f9187cedb8827bbf79c206da55`.
- **Review round 1:** the reviewer reproduced all pure checks on `8e99177`
  (review record `6859a5c`). The real Klein Engine/MFLUX smoke run completed
  and confirmed Engine `u8` with `affine_q8` and MFLUX `quantize = 8`.
  Engine warm requests took 3.16–3.45 s and measured MFLUX invocations took
  4.71–5.12 s. Observed footprint was 6.29 GiB for the Engine daemon
  sampled peak and 13.01 GiB for the MFLUX process lifetime maximum.
  The smoke run had no threshold commitment. The same-build BF16/u8 pair
  was refused by the identical-daemon check. The reviewer asked for that
  pair to be admitted, a model-cold wall-time pairing, and a labelled
  footprint verdict with measurement methods visible.
- **Checks (sandboxed pure tier):** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (89 tests).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no Engine
  crate. All four example suites validated. Stand-ins completed same-build
  BF16/u8 pairs and retained the A/A requirement for identical digests at
  the same precision. Tests covered effective quantization, both wall-time
  pairings, a lifetime-max footprint verdict in both comparison directions,
  and the descriptive sampled-peak fallback.
- **Checks (sandboxed read-only stored-data tier):** the G8a Klein record,
  its JSON and HTML reports, and its comparison matched `f82625d` byte for
  byte. The comparison still returned `improved` with exit 8. The G8a
  Z-Image record and U3 policy replay matched, as did both M6 records and
  their JSON and HTML reports. The reviewer's saved Klein smoke run was
  readable and contained measured Engine daemon lifetime maxima in both
  Engine blocks. All 130 files across the replayed stores kept their
  original paths and SHA-256 values.
- **Decisions:** suite precision `u8` selects Engine optimized or MFLUX
  8-bit weights. One Engine build may serve a BF16 instance and a u8
  instance with separate stores in the same suite. Cross-precision
  comparisons return descriptive estimates and intervals without verdicts.
  The new threshold files precommit separate 10% materiality budgets for
  Engine warm and model-cold wall time against full MFLUX invocations,
  plus 10% for process lifetime peak physical footprint grouped by block.
  A fallback to Engine sampled peak keeps the methods visible and yields
  an inconclusive memory verdict. The original warm-only threshold bytes
  remain available for earlier commitments. See
  [reports and suites](docs/reports.md#8-bit-and-cross-precision-comparisons)
  and [implementation provenance](docs/provenance/sessions.md#2026-12-14--m12-implementation).
- **Known limits:** the implementation session used stand-ins and
  read-only replay. Real verification of the revised pairings requires
  fresh runs with the expanded threshold files precommitted. Z-Image
  requires direct decision-owner confirmation.
- **Review round 2 (2026-12-14): approved.** The three findings are fixed:
  same-build BF16/u8 pairs with separate stores run without `aa_control`;
  Engine/MFLUX comparisons carry separate `practical_generation` (Engine warm)
  and `practical_model_cold` pairings that state what each interval covers;
  `practical_block.peak_physical_footprint` compares process lifetime maxima
  on both sides. Pure checks reproduced on `9806bfc` (fmt, Clippy, 89 tests,
  four example suites valid, no Engine crate).
- **Real runs (reviewer, reference Mac, 2026-12-14, Z-Image confirmed by the
  decision owner; Engine `main` `75953cb`, release build; ABBA, GPU lock,
  keep-awake; the first attempt was host-refused by an active
  WallpaperAerialsExtension and rerun unchanged once it was idle).** The
  decision owner chose report-only for the MFLUX comparisons ("Report only,
  no gate"), so none of these numbers gates Engine G8.

  | Comparison | Warm time | Model-cold time | Peak memory |
  | --- | --- | --- | --- |
  | Engine Klein BF16 → 8-bit (trade-off) | 3.03 → 3.18 s (+5.2%) | 14.66 → 13.83 s | daemon 9.75 → 6.21 GiB; MLX peak −21% |
  | Engine Z-Image BF16 → 8-bit (trade-off) | 7.72 → 7.94 s (+2.8%, interval 0.90–1.14) | 26.92 → 26.13 s | daemon 22.16 → 16.42 GiB; MLX peak −25% |
  | Klein: MFLUX 8-bit → Engine 8-bit | MFLUX invocation 5.05 s vs Engine warm 3.43 s (improved) | vs Engine model-cold 14.30 s (regressed, +183%) | 13.01 → 6.38 GiB lifetime max (improved) |
  | Z-Image: MFLUX 8-bit → Engine 8-bit | MFLUX invocation 12.71 s vs Engine warm 7.79 s (improved) | vs Engine model-cold 24.89 s (regressed, +96%) | 29.89 → 16.46 GiB lifetime max (improved) |

  Evidence is in ignored `build/m12-real/`. A complete MFLUX invocation,
  including its process start, model load and on-load 8-bit quantization,
  is faster than the Engine's first generation after a model load; this is
  recorded for the Engine as a cold-start follow-up.
- **Why:** Engine G8b ships an explicit 8-bit mode (`profile = "optimized"`,
  `precision = "u8"`, separate 8-bit model store). The Benchmark admits only
  BF16 Klein and Z-Image workloads, so the Engine's 8-bit-versus-BF16 and
  versus-MFLUX 8-bit verdicts cannot run. They are a condition for closing
  Engine G8.
- **Do:** admit a pinned 8-bit workload for the Engine adapter (profile,
  precision and store selection per the Engine README) and for MFLUX's
  documented 8-bit quantization, with effective-settings evidence that
  records the quantization each provider actually used; refuse unverified
  or mismatched quantization. Keep BF16 behavior and existing verdicts
  unchanged. Define how a cross-precision comparison is labeled (a trade-off
  report, not a same-workload regression verdict) and how thresholds are
  committed before measuring.
- **Acceptance:** pure-tier tests for admission, refusal and labeling; the
  reviewer runs the real Klein and Z-Image 8-bit comparisons (Z-Image only
  with the decision owner's direct confirmation).

### M13 — Engine 0.4 and the Hugging Face cache

- **Status:** done (approved by Claude on 2026-12-29; merged to `main`).
- **Approval and role:** The user approved M13 on 2026-12-29
  (“Benchmark umstellen”). Codex implemented on `m/M13-hugging-face-cache`
  in the sandbox. Claude reviews and runs the real-provider checks.
- **Candidate:** the review fix on top of `c0a027b`. Git writes were blocked
  in the sandbox, so Claude committed both after review.
- **Outcome:** The BF16 suites use verified, pinned Hugging Face snapshots on
  Engine 0.3.x or 0.4.x with private scratch stores. Explicit stores use a
  private empty Hub directory. The run record and report identify the model
  source. Legacy Engine series remain supported with explicit stores.
  Published revision 1 schemas come from Engine v0.4.0.
  [Adapter contract](docs/adapters/engine.md) ·
  [Session provenance](docs/provenance/sessions.md#2026-12-29--m13-implementation)
- **Checks (sandboxed pure tier, Rust 1.99.1):** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (92 tests).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no Engine
  crate. All 13 checked-in suites validated. The v0.4.0 manifest verified and
  the refreshed schemas accepted the 94 legacy fixture cases with their
  original labelled outcomes, eight stored Engine build identities and
  112 stored Engine effective-settings documents.
- **Checks (sandboxed read-only evidence):** the M4 record and JSON report,
  M6 records and JSON/HTML reports, G8a records, Klein reports and comparison,
  five M7 policy replays, G8a Z-Image policy replay, and four M12 records,
  JSON reports and comparisons were byte-identical to reference output.
  All 208 retained run-store files kept their original hashes.
- **Blocking review finding (Claude, Engine 0.4.0 Klein):** With four complete
  pinned snapshots, fresh-root capabilities took about 34 s and exceeded the
  suite's probe deadline. A second epoch with receipts took 0.07 s. Raising
  the probe limit allowed admission, but repeated verification in each fresh
  block root read about 110 GB. The first block became compromised after its
  stop deadline expired, and the run took 101 s. Repeated verification around
  trials can distort load time and host observations.
- **Review fix:** The first cache admission probe verifies in private scratch.
  Later cache probes and blocks receive copies of the latest probe's receipts.
  Resume starts with fresh verification. The cache-only admission allowance
  is at least 120 s for capabilities and preflight. Existing measured and
  explicit-store deadlines stay in effect. The Engine revalidates receipts
  and exposes no documented rehash signal on the measured CLI path.
- **Review fix checks (sandboxed):** Formatting, locked workspace Clippy and
  tests passed (95 tests). The dependency tree still has no Engine crate,
  all 13 suites validated, and the schema manifest and legacy document
  checks passed. Stand-ins verified receipt reuse across probes and blocks,
  fresh verification on resume, private receipt modes, missing receipts,
  isolation for explicit stores and the cache probe deadline. Retained
  reports, comparisons and replays matched byte for byte, and all 208
  run-store files kept their original hashes.
- **Real tier (Claude, reference Mac, 2026-12-29):** short A/A runs of the
  build suites with no warmup and one repetition, other settings and
  deadlines as checked in, under the shared GPU lock. All four blocks
  completed in each run: Klein with Engine 0.4.0 from the cache, Klein with
  Engine 0.4.0 and 0.1.0 from an explicit converted store, and Z-Image with
  Engine 0.4.0 from the cache (the user confirmed this run directly). The
  three Klein runs produced the same PNG. These runs check function and carry
  no performance verdict. The 8-bit suites were not rerun.

### M14 — Full models only

- **Status:** done, 2026-12-29.
- **Candidate:** `5655ed30006f5e2884f10851088be5dae4ce7a0c`.
- **Approval and role.** On 2026-12-29 the decision owner approved
  full-model-only workloads across Studio, Engine and Benchmark.
  Codex implemented M14 in the sandbox on `m/M14-full-models-only`. Claude
  reviewed the candidate, repeated formatting, Clippy and the workspace
  tests (95 passed) and accepted it.
- **Outcome.** New and resumed model trials require BF16. The adapter
  retains the Engine v0.4.0 revision 1 contract and explicit BF16 store
  support. Four u8 suite examples were retired. Stored runs use their
  immutable suite copies for offline replay. The committed u8 comparison
  thresholds are [historical inputs](docs/reports.md#8-bit-and-cross-precision-comparisons).
- **Checks (sandboxed pure tier, Rust 1.99.1).** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (95 passed, 15 ignored).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no
  Engine crate. All nine active suites validated. CLI tests covered u8
  refusal for Engine, MFLUX and a provider-level override before run-store
  creation. BF16 explicit stores and the A/A requirement passed stand-in
  tests.
- **Review follow-up.** A synthetic stored-run regression covers the
  BF16/u8 label and absence of verdicts in compare, JSON and HTML, the
  Engine/MFLUX u8 timing and footprint verdicts against the historical
  threshold commitment, and refusal to resume u8 before provider access.
- **Checks (read-only evidence tier).** The validation records and 22
  retained run stores checked had no references to the retired checked-in
  suite paths. The two expanded MFLUX threshold files match stored
  commitments. The earlier warm-only files remain available for historical
  comparisons. Ten runs from M12 and G8c produced identical records, JSON
  and HTML reports, comparisons and exit statuses against `3f4adb3`.
  All 93 files in the replayed stores kept their hashes.
- **Known limits.** Verification was sandboxed. No real providers, Engine
  binaries, GPU, actual model stores or Hugging Face cache were used.

### M15 — Engine 0.5

- **Status:** done. Accepted by Claude and merged into `main` with the
  decision owner's approval on 2026-12-29.
- **Approval and role.** The decision owner requested M15 on 2026-12-29.
  Codex implemented in the sandbox on `m/M15-engine-0.5`. Claude reviews
  and runs the live check.
- **Candidate:** `70495e5b83b3e4e8e047164b403ffcae040b05b4`.
- **Outcome.** Engine 0.1.x through 0.5.x are accepted. Stand-ins verified
  that 0.0.9, 0.6.0, 0.50.0 and 1.5.0 are refused before daemon startup.
  Engine 0.5.0 stand-ins completed BF16 generation from the Hugging Face
  cache and explicit stores, including a store with ready BF16 alongside
  retired u8. A store with only retired u8 was excluded before measured
  startup and its preflight message asks for a pinned BF16 conversion.
  All 21 revision 1 schemas match Engine v0.5.0 byte for byte. The retired
  inventory fixture and source pin were refreshed.
  [Adapter contract](docs/adapters/engine.md) ·
  [Session provenance](docs/provenance/sessions.md#2026-12-29--m15-implementation)
- **Checks (sandboxed pure tier, Rust 1.99.1).** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings`, and
  `cargo test --locked --workspace` passed (96 passed, 0 failed, 15 ignored).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no
  Engine crate. All nine active suites and both mock suite fixtures
  validated. Both vendor checksum manifests verified. The revision 1
  conformance test checked 109 cases across 21 JSON fixture files.
- **Review (Claude, 2026-12-29).** No blocking finding. Formatting, Clippy,
  the workspace tests (96 passed, 15 ignored), the checksum manifest and
  validation of all nine suites were repeated and passed.
- **Live check (Claude, reference Mac, real tier).** Klein 512 × 512, four
  steps, BF16 from the Hugging Face cache, two rounds without warmup and one
  measured generation per block. One run paired Engine 0.4.0 with a clean
  build of tag `v0.5.0`, and one used 0.5.0 on both sides. All eight blocks
  completed with acquired measurement leases, no setting mismatches and
  memory observations present. All 16 generations produced the same PNG.
  Each run took 84 s. Blocks in the 0.5.0-only run started about 9 s apart,
  so the cache was verified once before the schedule and its receipts were
  reused. The receipt files themselves were not inspected.
- **Known limits.** The live runs check function and carry no performance
  verdict. They counted an unrelated idle Engine daemon as a competitor by
  CPU activity instead of by presence. Not run live: an explicit store,
  retired versions, Z-Image, and suites with the default host policy.

### M16 — Measure Qwen-Image-2.1-Turbo

- **Status:** done. Accepted by Claude on 2026-12-30. The decision owner
  approved the thresholds and the merge into `main` the same day.
- **Approval and role.** The decision owner approved M16 on 2026-12-29
  (“Ja, einbauen”). Codex implemented in the sandbox on
  `m/M16-qwen-turbo`.
- **Candidate:** `34fa416b14ee9a6d7724421d0fdb802a0e74d984`.
- **Review follow-up (2026-12-30).** Claude accepted the original candidate
  subject to enforcing M15's Engine version range for Turbo. The revised
  candidate requires Engine 0.5.x and preserves the Turbo-specific diagnostic
  for older versions. Stand-ins verified `incompatible_version` before
  daemon startup for 0.4.0, 0.6.0, 0.50.0 and 1.5.0.
- **Outcome.** The Engine-only suite measures BF16 Turbo at 640 × 640 in
  ABBA order. Each block measures daemon startup, the first job and four
  follow-up jobs. The two job phases include stage weight reads. The
  follow-up saves only model handle setup. Reports show descriptive stage
  timings and keep measured zero active bytes.
  [Suite](suites/engine-qwen-turbo-builds.toml) ·
  [Adapter contract](docs/adapters/engine.md#qwen-image-21-turbo) ·
  [Session provenance](docs/provenance/sessions.md#2026-12-29--m16-implementation)
- **Contracts.** Run revision 6 adds job phases and typed stage observations.
  The runner keeps revision 2–5 readers. Suite revision 1, store revision 3,
  report and comparison revision 1, and evidence bundle revision 2 continue
  to apply. [ADR 0001](docs/adr/0001-benchmark-contracts-v1.md#records-and-resume)
- **Checks (sandboxed pure tier, Rust 1.99.1).** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (103 passed, 0 failed, 15 ignored).
  `cargo tree --locked --workspace --edges normal,build,dev` showed no
  Engine crate. All 10 checked-in suites and both mock suite fixtures
  validated. The Turbo stand-in run recorded 24 eligible trials, including
  20 generations. Both job phases compared against a synthetic threshold
  commitment. JSON, HTML, and revision 2 export and verification passed.
- **Checks (read-only evidence tier, original candidate `e2a17af`).**
  Against `36f6a993` on copies of 27 retained stores, 71 run records,
  71 JSON reports, 44 HTML reports, 27 HTML refusals and 61 comparison
  outputs and exit statuses matched byte
  for byte. The comparisons yielded 5 within budget, 2 improved, 5
  regressed, 12 inconclusive and 37 structured refusals. Both binaries
  refused the revision 1 store. All 464 copied files kept their hashes.
- **Review (Claude, 2026-12-30).** The version-gate finding is fixed.
  Formatting, Clippy, the workspace tests (103 passed, 15 ignored) and
  validation of all 10 suites were repeated and passed.
- **Live check (Claude, reference Mac, real tier).** Two A/A runs of the
  suite with one clean build of Engine tag `v0.5.0`, reading the Hugging
  Face cache. Both completed in under six minutes each, with acquired
  measurement leases and no setting mismatches. All 40 generations produced
  the same PNG. Every first job reported handle reuse 0 and every follow-up 1.

  | Phase, pooled A/A | Run 1 wall time | Run 2 wall time | Run 1 daemon footprint |
  | --- | --- | --- | --- |
  | First job (4 per run) | 14.48–15.19 s | 14.41–15.34 s | 15.32 GB |
  | Follow-up job (16 per run) | 14.01–14.98 s | 14.11–15.08 s | 15.67–15.72 GB |

- **Thresholds.** Derived from run 1 before run 2 started
  ([budgets and method](suites/thresholds/engine-qwen-turbo.toml)). Run 2
  committed them and `compare` returned `within_budget`. Its evidence
  bundles exported and verified. The first block of each run was up to
  about 1 s faster than later ones, mostly in the later denoising steps.
  This is consistent with the machine warming up, which was not tested.
  Approval changed only the status comment in the file. Run 2 committed
  the bytes in `9941af7`, so use that version to compare it again.
- **Known limits.** No GPU, Engine binaries, real providers, model stores
  or Hugging Face cache were used in implementation. The live suite copy
  counted an unrelated idle Engine daemon as a competitor by CPU activity
  instead of by presence. No two different Engine builds, no size other
  than 640 × 640 and no explicit store were measured. These live runs
  omitted the Engine allocator cache observation.
- **Cache metric follow-up (2026-12-30).** New runs record the Engine's
  `mlx_cache_bytes` at end of job. Reporting and export use
  `mlx_cached_bytes` for both new and legacy observations. The Turbo
  capture regression checks the recorded values, report medians, missing
  data and evidence export in the stand-in tier.
  Claude reviewed the fix and ran FLUX.2 Klein at 512 × 512 with Engine
  0.4.0 and 0.5.0. Both reported 348,717,200 bytes in every job phase.

### M17 — FLUX 3 across Engine versions

- **Status:** done, 2026-12-30. The decision owner approved the merge and
  the FLUX 3 budgets.
- **Approval and role.** The decision owner approved M17 on 2026-12-30
  (“Yes, add FLUX 3”). Codex implemented in the sandbox on
  `m/M17-flux3-versions`. Claude owns independent review and the live tier.
- **Candidate:** `e84cd0c9bae2c2af3b8f90bf1ff32896531f317b`.
- **Outcome.** Engine-only BF16 FLUX 3 support for 0.4.x and 0.5.x.
  The 1024 × 1024 comparison and 512 × 512 smoke suites use the same pinned
  workload at 16 steps in ABBA order. Comparisons show first-job and
  follow-up timing, effective optimizations and descriptive PNG evidence.
  Process memory remains visible, with MLX peak for cross-version memory
  comparison of models that read weights per job on Engine 0.4.x and 0.5.x.
  [Version suite](suites/engine-flux3-versions.toml) ·
  [Smoke suite](suites/engine-flux3-smoke.toml) ·
  [Comparison contract](docs/reports.md#engine-comparisons-in-revision-2) ·
  [Session provenance](docs/provenance/sessions.md#2026-12-30--m17-implementation)
- **Review follow-up.** Claude repeated formatting, Clippy, workspace tests
  (109 passed at default parallelism) and suite validation on `eb6e07a`.
  The blocking finding was the FLUX 3-only comparison scope. Claude, as
  reviewer, extended comparison revision 2 to every Engine pair on run
  revision 6 or later. Each side reports effective optimizations and PNG evidence from
  eligible generation trials. Threshold-free comparisons use the selected
  instances' recorded generation phases. Revision 1 remains the output
  for older runs and comparisons involving a non-Engine provider.
- **Checks (sandboxed stand-in tier, Rust 1.99.1).** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (110 passed, 0 failed, 15 ignored
  at default test parallelism). `cargo tree --locked --workspace --edges
  normal,build,dev` showed no Engine crate. All 12 checked-in suites
  and both mock suite fixtures validated. A resident FLUX.2 Klein
  0.4.0-versus-0.5.0 stand-in comparison covered differing and equal PNGs,
  model-cold and warm generation, both comparison modes and a revision 5
  replay with a threshold-free refusal. The existing measurement-lease
  cleanup test passed on this candidate at default parallelism.
- **Checks (sandboxed read-only replay).** Against main at `48f5d8c` on
  copies of 29 retained stores, 74 run records, 74 JSON reports, 47 HTML
  reports, 27 HTML refusals, 63 comparison outputs and the revision 1
  store refusal matched byte for byte, including exit statuses.
  The sole changed comparison was M16 run
  `f006805889113cad2a3282546a6f2f28` (`baseline` versus `candidate`).
  Its revision changed from 1 to 2 and it adds `engine` on each side plus
  `images` and `image_review`. Every existing field, including metrics,
  estimates and the `within_budget` verdict, matched. The other M16
  thresholded comparison still returned `thresholds_not_recorded`.
  Both M16 runs produced descriptive first-job and follow-up comparisons
  with matching PNGs. All 500 copied files kept their hashes.
- **Review and live tier (Claude, 2026-12-30).** Formatting, Clippy, the
  workspace tests (110 passed, 0 failed, 15 ignored) and all suites passed
  again on `70cb4bd`, whose code equals the candidate. Engine 0.4.0 against
  0.5.0 on the reference Mac, ABBA, no failed trials:
  FLUX 3 at 1024 × 1024 (`c7e882627be4a5c5860e6811e3206b0b`), FLUX.2 Klein
  (`adc070bf3e18ab4f5e931e31b5a4fa9d`) and Z-Image
  (`d4f110142e4797640758976170835933`) at 512 × 512. The decision owner
  confirmed the Z-Image run directly in the reviewer session. The FLUX 3
  smoke suite also completed (`637cb5f8dd61057715d040e121f590ec`), with its
  timings unused. An independent decoder gave the same FLUX 3 image
  differences as `compare`.
  [Improvements by Engine version](docs/improvements.md)
- **Local suite changes.** The live suites used local build paths. For FLUX 3
  and FLUX.2 Klein, another `resutd` counted as a competitor only while active.
  Z-Image kept its full safety policy.
- **Invalidated timings.** FLUX 3 run `4c2f0ba6f7852708ece06cab423b05fc` and
  FLUX.2 Klein run `9686d001a4c599d5000577c05d06db3b` overlapped another
  build on the same Mac. They were judged by time stamps, retained and
  repeated. The host policy screens named competitors only, so it did not
  detect the build.
- **Approved budgets.** For later FLUX 3 comparisons at
  1024 × 1024: 10% on first-job and follow-up wall time, 5% on MLX peak.
  Within one version and job phase, the times differed by up to 4.9% and the MLX peak by
  up to 0.7%. No run has compared identical FLUX 3 builds. The decision owner
  approved the values on 2026-12-30.
  [Threshold file](suites/thresholds/engine-flux3.toml)
- **Known limits.** The live comparisons cover one prompt and one seed per
  model.

### M18 — Notice other CPU load during timed trials

- **Status:** complete and merged into `main` in `c80664d` with the decision
  owner's approval on 2026-12-30.
- **Candidate:** implementation `e82dcba`, merged with main in `aff6878`.
  Claude committed the implementation because the sandbox could not write
  the worktree's Git index.
- **Approval and role.** The decision owner requested M18 on 2026-12-30.
  Codex implemented and tested it on `m/M18-cpu-load` from M17 candidate
  `35c8e82`. Claude owns independent review, quiet-run calibration and
  the live check on the reference Mac.
- **Scope.** BEN-001/006/008/009/010/011/012, DAT-001/002/003/005 and
  REL-002/003. Run revision 7 records other CPU load over each trial's
  elapsed interval. An optional limit excludes individual trials above it
  or without a measured reading. Reports expose both reasons and the peak
  by phase and instance. Comparisons with too few clean samples or lost
  position balance withhold the affected relative results. Studies record
  without filtering.
- **Sandbox checks.** Formatting and all-target Clippy passed. The full
  locked workspace suite passed 115 tests with 15 ignored harnesses and
  live checks. All 12 checked-in suites and both suite fixtures validated.
  The normal, build and dev dependency tree contained no Engine crate.
  The native test verified CPU tick advance and runner and reaped-child
  attribution. A supervised mock run completed four blocks across both
  provider modes and recorded six measured and four unavailable CPU samples.
  No GPU or real provider ran.
- **Offline replay.** Against a binary built from `35c8e82`, 154 run records,
  154 JSON reports, 100 HTML reports and 54 HTML refusals matched byte for
  byte. All 290 comparison invocations matched, including structured
  refusals. The 64 copied stores retained their hashes. Both binaries
  refused the same two revision 1 stores.
- **Decision.** The decision owner chose to leave disturbed trials out of
  the statistics instead of only warning or stopping the run.
- **Review (Claude, 2026-12-30).** No blocking findings. Formatting, Clippy,
  the workspace tests (115 passed, 0 failed, 15 ignored) and all 12 suites
  passed on `aff6878`. With the limit in the suites, a stand-in test then
  failed because its millisecond jobs ran on a busy Mac. Codex removed the
  limit from stand-in suites and added a test for the checked-in values.
  All checks passed again (116 passed, 0 failed, 15 ignored), in Codex's
  run also under added CPU load.
- **Quiet calibration (real tier).** FLUX.2 Klein
  (`fecc2e48fcc714ae5196f35c1be7637b`) and FLUX 3
  (`634e885ff2c2c4acf14604a1890d166b`) at 512 × 512 with Engine 0.4.0 and
  0.5.0. In 40 trials (32 images and 8 process starts), other programs mostly used 15–80% of one logical CPU,
  with single peaks up to 244%. No reading was unavailable.
- **Live check with load added on purpose (real tier).** FLUX.2 Klein run
  `16a247a5f2150bc26f7e4d5b28bb104b` with a test limit of 300%. For trials
  fully under load, 2, 4, 8 and 12 busy processes gave about 240, 510, 840
  and 1225%. All 10 trials above the limit were left out, and no others.
  With 2 processes the time per image did not visibly change. With 8 it rose
  by about 6% and with 12 by about 8% against neighboring quiet trials.
- **Limit.** The five `suites/engine-*.toml` suites set 250%, just above the
  highest quiet reading and the load without a visible effect. The two
  `klein-4b-*` suites only record the load, since their external providers
  were not calibrated. The Z-Image safety checks are unchanged.
- **Known limits.** Z-Image, Qwen Turbo and FLUX 3 at 1024 × 1024 use the
  same limit without their own calibration. The value is an average over
  the trial, so a short burst in a long trial can stay below the limit.
  Work that macOS attributes to kernel or driver processes for benchmark GPU
  jobs counts as other load. Process starts last about 60 ms, and their
  readings are coarse.

### M19 — Engine 0.6

- **Status:** review.
- **Approval and role.** The decision owner requested M19 on 2026-12-30.
  Codex implemented on `m/M19-engine-0.6`. Claude owns independent review.
- **Candidate:** working tree on `9689442`. The sandbox denied writes to
  the worktree Git index.
- **Outcome.** Engine 0.1.x through 0.6.x are accepted, with Qwen Turbo
  starting at 0.5.x and FLUX 3 at 0.4.x. Stand-ins cover refusal before
  daemon startup for 0.0.9, 0.7.0, 0.50.0, 0.60.0 and 1.5.0. For FLUX 3,
  daemon memory ratios are withheld across 0.4.x and 0.6.x. The 0.5.x
  and 0.6.x pairing uses the same process accounting.
- **Z-Image.** The 0.5.0 and 0.6.0 stand-ins both reported nine effective
  steps, with nine and eight denoiser evaluations respectively. Both
  generation phases kept their wall-time and MLX peak samples. Stage
  timings stay outside Z-Image comparisons.
- **Contracts.** All 21 revision 1 schemas and 20 of 21 JSON fixtures
  matched the Engine 0.6.0 candidate byte for byte. The IPC request
  fixture retains its prior examples to honor the absolute path
  restriction. Evidence bundle schemas and fixtures match.
  [Adapter contract](docs/adapters/engine.md) ·
  [Session provenance](docs/provenance/sessions.md#2026-12-30--m19-implementation)
- **Checks (sandboxed stand-in tier, Rust 1.99.1).** `cargo fmt --check`,
  `cargo clippy --locked --workspace --all-targets -- -D warnings` and
  `cargo test --locked --workspace` passed (118 passed, 0 failed, 15 ignored).
  All 12 checked-in suites and both mock suite fixtures validated. Both
  vendor checksum manifests verified. The revision 1 conformance test
  covered 109 cases in 21 files. `cargo tree --locked --workspace` showed
  no Engine crate. Cargo used four build jobs. The sandbox denied the
  `nice` priority change.
- **Known limits.** Verification was CPU-only with Benchmark stand-ins.
  Engine 0.6.0 measurements are pending.

### Engine 0.7 — Swift builds

- **Status:** in-progress. Compare all five models across Engine versions,
  pin Swift resources and withhold incompatible memory ratios.
- **Verification:** CPU tier passed formatting, Clippy with warnings denied and
  workspace tests (121 passed, 15 ignored). Live measurements pending.

### Next action

Record the Engine 0.7 candidate after commit for independent review.

Review the M19 candidate and its stand-in checks. Record live Engine 0.6.0
measurements separately after the decision owner's confirmation.

Use `suites/thresholds/engine-flux3.toml` for the next FLUX 3 run that needs
a verdict. Add later Engine versions to
[Improvements by Engine version](docs/improvements.md).

The decision owner approved the M18 merge and push on 2026-12-30.

Engine 8-bit comparisons use the stored M12 results. Any real Z-Image
benchmark run requires the decision owner's direct confirmation in the
reviewer session.

The G8a build-versus-build run ran on 2026-12-08 with the
user's direct confirmation (real tier, ABBA, keep-awake, GPU lock, measurement
lease held and released in all 8 blocks; Engine baseline `4bc95a1`, candidate
`0c9cf48`). Klein 512², 4 steps: compare verdict `improved` (warm median
3.248 → 2.957 s, warm daemon footprint 14.93 → 9.03 GiB, peak 9.11 GiB). Z-Image
512², 9 steps ran as an observation study, without a verdict: warm median
7.602 → 6.927 s, footprint 20.63 → 20.61 GiB, all blocks qualified under the U3
replay. Evidence is in ignored `build/g8a/`. M9 found no-go for a managed Siliconed adapter
until Siliconed documents an ownership-safe quit and exclusive queue use; no
adapter work starts without the decision owner's separate approval. Other open
follow-ups: the non-blocking items recorded under M5, M6 and M10.

## Retained local inputs (ignored by Git)

- Current BF16 Engine suites use pinned Hugging Face snapshots with Engine
  0.3 or later. Older builds use an explicitly configured BF16 store.
  MFLUX and Diffusers use their pinned snapshots and locked environments.
- Read-only replay uses the retained Benchmark run stores and their
  immutable suite copies. Engine 8-bit and 4-bit model stores are no longer
  required by Benchmark suites, tests or tools. Existing stores are left
  in place for the decision owner.
