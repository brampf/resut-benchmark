# 0002 Measurement and provider design

Collected from the plan on 2027-01-01. Decided on 2026-12-07, before the first milestone, with later changes noted.

## Rules for every milestone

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

## Technical decisions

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

## Decisions (decided by the user on 2026-12-07)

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
  [M7 proposal and evidence limits](../validation/M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3)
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
