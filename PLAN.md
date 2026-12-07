# PLAN — Resut Benchmark

Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md).
Roles and review flow: [AGENTS.md](AGENTS.md). Development (the headless benchmark core)
starts after this gate is reported and the user approves continuing.

Status values: `todo` · `in-progress` · `review` · `needs-user` · `done` · `blocked` (reason).

## G2 — External provider feasibility

- **Status:** done (Claude review 2026-12-06: approve, no blocking findings; merged to `main`)
- **Role:** Codex implementation session (black-box use only, no provider source
  reading) · **Branch:** `spike/g2`
- **Outcome:** a capability matrix of real installed providers and one honest comparison
  of two eligible providers on a common workload.
- **Candidates:** Siliconed (`/Applications/Siliconed.app`, installed), MFLUX (install with
  `uv` into `build/venvs/mflux`), Hugging Face Diffusers as the correctness reference
  (`build/venvs/diffusers`), Draw Things (`/Applications/Draw Things.app`, installed; later
  adapter, record capability only).
- **Setup authorized by the user:** installing `uv`, MFLUX, Diffusers and the Hugging Face
  CLI into project-local environments, and downloading the pinned
  `black-forest-labs/FLUX.2-klein-4B` and `Tongyi-MAI/Z-Image-Turbo` bundles into the
  user's normal Hugging Face cache. State the download size before downloading. No other
  installs, no system settings, no global config changes.
- **Do:** for each provider pin version/binary digest; discover supported models,
  precisions, lifecycle (per-invocation vs. resident server), scheduler/RNG control,
  initial-noise injection, machine-readable output, unattended operation; generate real
  images for both Resut models where supported; run one small controlled comparison
  (one warmup + five measured repetitions, sequential, one provider at a time, external
  wall time and process memory) between two eligible providers on a common model, with
  the comparison category from §9.2 of the requirements.
- **Deliver:** `docs/validation/G2-providers.md` (matrix, commands, versions, observed
  results, failures/unsupported, recommendation), scripts in `drafts/g2/`, raw results and
  images in `artifacts/g2/` with a manifest.
- **Acceptance:** at least two distinct providers measured on a common model, or a
  documented gate stop explaining why not; no invented compatibility; unsupported
  capabilities recorded as such.
- **Stop:** no Rust benchmark core yet; no reading of provider source code.

- **Gate finding:** [G2 provider validation](docs/validation/G2-providers.md).
  MFLUX and Diffusers completed five measured Klein 4B trials each on the
  reference Mac. Each provider also produced a valid Z-Image Turbo smoke image.
- **Candidate:** `fce52bce7a37a0247899c1e7e2f62979cdebcfe8`
- **Checks:** reference Mac real-provider tier (four smoke images, two Klein
  warmups and ten measured trials, with host boundary checks). Local evidence
  tier (pinned snapshots, PNG decode and hashes, 243 manifest entries, shell and
  Python syntax checks, and Git whitespace checks).
- **Limits:** one provider order and one measured workload. Z-Image exceeded
  the post-run swap limit for both providers. Siliconed and Draw Things
  generation remain unverified.
- **Next action:** Claude reviews the candidate against G2 acceptance and the
  decision owner decides whether to approve starting the headless runner.
- **Review:** candidate `fce52bc` (+ status commit `f44b3a9`). Reviewer verified all 243
  entries of `artifacts/g2/SHA256SUMS`, matched the summary JSON to the report, and
  inspected the Klein and Z-Image output images (valid, on-prompt). Acceptance met: MFLUX
  and Diffusers measured on the pinned Klein 4B workload (practical-performance category).
  Follow-ups for the benchmark core (not blocking the spike):
  1. BEN-008 needs counterbalanced provider order across rounds; G2 used one order.
  2. Report RSS and peak footprint as distinct metrics everywhere (Diffusers RSS 0.68 GiB
     vs. footprint 17.5 GiB on MPS).
  3. Z-Image runs exceeded the swap-recovery screen; establish repeatable recovery before
     any Z-Image timing baseline.
  4. Siliconed generation is unverified (querying its helper writes app state); qualify it
     as a resident provider with explicit authorization later. Draw Things untouched.
  5. Incidental MFLUX traceback lines were seen in the sandboxed run; keep adapters strictly
     interface-based.


## Headless benchmark core (M1–M8)

Planned 2026-12-07 by Claude from the requirements, the G2 report and review, and
the Resut Engine's public interface at `c5b8643`. Nothing below is implemented.
M1 starts only after the decision owner approves it (decision U1).

Milestones use `M` IDs so they do not collide with the requirement gates. M2
delivers G4's suite and run contracts, and M8 completes G4's export conformance.
G9 distribution and release, BEN-014 quality judgments and Draw Things are later
work and are not planned here.

### Rules for every milestone

These carry the five G2 follow-ups into every milestone.

- **Engine independence (BEN-001, ARC-002).** No Cargo dependency, path,
  submodule or build step refers to `resut-engine`. The Engine provider is an
  external executable at an explicitly configured path. The workspace builds and
  its full suite passes on a machine with no Engine installed and no sibling
  checkout. Copied Engine schemas and fixtures are data under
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
- **Counterbalanced order (G2 follow-up 1, BEN-008).** Every multi-provider run
  uses the recorded schedule from M2. A single-order comparison is labelled as
  such and is not accepted as a baseline.
- **Z-Image gate (G2 follow-up 3).** No Z-Image timing or memory baseline before
  M6 is accepted and the decision owner has frozen its recovery policy (U3).
  Z-Image smoke generation is allowed and is not a baseline.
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
   `crates/reporting` (added in M7), following requirements §13. The mock
   provider is a separate unpublished workspace binary,
   `crates/mock-provider`, and is never part of a distributed artifact. This
   keeps the §13 layout. A test-only binary is the only way to exercise real
   process trees, signals and hangs.
2. **The mock is a real external process.** Tests drive the mock through the
   same spawn, pipe, signal and wait path as real providers. A scenario file or
   arguments select its behavior: per-invocation or resident lifecycle, hang in
   any phase, crash, nonzero exit, malformed or missing output, missing
   capability, slow start, child and grandchild processes, and memory growth.
   An in-process fake would not test BEN-004.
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
6. **Suites.** Suites are TOML with `suite_revision = 1`. Unknown keys are
   rejected. The digest is SHA-256 over the exact file bytes, and the run keeps
   an immutable copy. The JSON Schema for suites and run records is published
   under `schemas/benchmark/v1/`. Provider mappings carry the
   provider-specific requested settings. The runner stores both requested and
   effective settings and reports every mismatch (BEN-006, BEN-007).
7. **Counterbalanced schedule.** A run consists of `rounds` rounds. Each round
   runs every provider's full block once: start, cold trial where applicable,
   warmups, measured repetitions, teardown and recovery check. Block order
   follows a cyclic Latin square, so `rounds` must be a multiple of the number
   of providers. For two providers this gives the ABBA pattern. The default is
   one warmup and five measured repetitions per block (requirements §9.3), with
   `rounds` equal to the number of providers. The schedule is computed before the
   first trial and stored in the run. This balances position against drift. It
   does not claim carryover balance, and the report says so.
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
    exit codes and stable error codes only (Engine ADR 0001). Each run uses its
    own `RESUT_DATA_ROOT` and `RESUT_RUNTIME_ROOT`. The model store root is
    explicit configuration and is opened only for reading generation. The
    adapter never runs `model import`, `convert` or `remove` during a run.
12. **Engine provider phases.** Process-cold means a fresh `resut start`.
    Model-cold means the first generate in a daemon epoch for that model. Warm
    means a later generate with the model resident, confirmed by
    `model list --json` residency. Provider-internal values (`mlx_peak_bytes`
    and active, cached and estimated bytes) are imported with source
    `engine_result` and their published scope. They sit next to the external
    process metrics and never replace them.
13. **Binary pinning (REL-015).** Every provider entry point, Python
    interpreter and venv lock (`pip freeze` digest) is hashed at preflight and
    again at teardown. A change invalidates the block, and `resume` refuses
    incompatible trials. See U6 for the Engine measurement lock.

### M1 — Workspace, provider lifecycle and mock provider

- **Status:** todo (starts after U1)
- **Role:** Codex implementation session (sandboxed; no GPU) · **Branch:**
  `m/M1-workspace-mock`
- **Outcome:** a building Cargo workspace whose `resut-bench` binary drives the
  mock provider through every lifecycle phase as a real external process, with
  owned-process cleanup proven by tests.
- **Do:** create the workspace from technical decision 1. Define the provider
  trait, capability model and phase outcomes (decision 3), and the
  interface-only adapter contract (stdout, exit, declared files; stderr retained
  only). Implement process-group spawning, per-phase deadlines, cancellation on
  SIGINT/SIGTERM and verified termination (decision 4). Build the mock provider
  with per-invocation and resident modes and the failure scenarios from
  decision 2. Implement `resut-bench engines discover --json` and a minimal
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

- **Status:** todo
- **Role:** Codex implementation session (sandboxed) · **Branch:**
  `m/M2-suites-runs`
- **Outcome:** `validate`, `run`, `resume` and `runs list|show` work end to end
  with the mock. Trials persist incrementally and survive a kill.
- **Do:** implement suite revision 1 (decision 6), including model identity and
  revision, prompts, dimensions, seeds, steps, scheduler, precision,
  repetition and warmup policy, rounds, host policy, comparison category and
  provider mappings. Publish the suite and run JSON Schemas with fixtures. Build
  the run store (decision 5), the runner lock (decision 10, without the
  cooperating option), the counterbalanced schedule (decision 7) and per-trial
  records. Records include trial ID, provider job ID when available, schedule
  position, timestamps, warmup exclusion, status, failure reason, requested and
  effective settings, output hashes and provenance (DAT-001/002, BEN-008).
  Record the environment identity, and treat any environment change on resume as
  a new run or an explicit invalidation (BEN-010). Bound disk use, keep user
  exports, and handle unknown store revisions read-only (DAT-003). Record the
  M2 contract freeze, exit codes and compatibility policy in an ADR under
  `docs/adr/`.
- **Acceptance:** suite tests accept valid fixtures and reject unknown keys,
  wrong types, a digest mismatch and an unsupported revision. Schedule tests
  prove position balance for two and three providers and reject `rounds` that
  are not a multiple of the provider count. The same suite and seed reproduce the
  same schedule. Killing the runner mid-run (SIGKILL in a test) and then
  resuming keeps every finished trial, accepts no duplicate trial ID and leaves
  no orphan process (AT-10). Resume after a changed suite digest or provider
  digest is refused. A second runner instance gets a structured `busy` status
  and does not contend (BEN-003). Tests cover a disk-full write (simulated
  quota or injected error) and an atomic-commit crash window.
- **Stop:** no external memory collectors, host checks or real providers. Report
  output is JSON records only.

### M3 — External measurement and host controls

- **Status:** todo
- **Role:** Codex implementation session (sandboxed for the pure tier; one
  short unsandboxed check on the reference Mac for the macOS counters) ·
  **Branch:** `m/M3-measurement-host`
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

### M4 — MFLUX and Diffusers adapters and the Engine-absent Klein baseline

- **Status:** todo
- **Role:** Codex implementation session (unsandboxed on the reference Mac for
  the real tier) · **Branch:** `m/M4-mflux-diffusers`
- **Outcome:** `resut-bench` runs the pinned Klein 4B workload on MFLUX and
  Diffusers with the Engine absent. The result is a counterbalanced,
  practical-performance baseline that replaces the G2 single-order figures.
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
  `suites/klein-4b-practical.toml` (512 × 512, four steps, seed 42, the G2
  prompt, two rounds, one warmup and five measured trials per block).
- **Acceptance:** the pure tier runs adapter contract tests against recorded,
  sanitized fixture outputs of both providers (no weights). On the reference Mac
  with `RESUT_BENCH_REAL=1` and no `resut` executable available, the Klein suite
  completes both rounds in ABBA order (AT-09). It records RSS and footprint
  separately for both providers and decodes and hashes every PNG. It labels the
  comparison practical performance with RNG and scheduler equivalence not
  established. A numerical-equivalence claim for this pair is refused (AT-11).
  Host recovery passes at every block boundary, or the run records the refusal.
  The report compares medians and ranges with the G2 figures and explains any
  difference.
- **Stop:** no Z-Image timing. No Engine adapter. No new provider installs or
  version changes beyond those G2 authorized.

### M5 — Resut Engine CLI provider and three-provider Klein baseline

- **Status:** todo (needs U5 before the real tier)
- **Role:** Codex implementation session (unsandboxed on the reference Mac for
  the real tier) · **Branch:** `m/M5-engine-provider`
- **Outcome:** the Engine runs as one optional resident provider through its
  public CLI only. The Klein workload has a counterbalanced three-provider
  baseline.
- **Do:** copy the Engine's revision 1 schemas and conformance fixtures at a
  recorded Engine commit into `schemas/engine/v1/` with a SHA-256 manifest.
  Implement the Engine adapter (decisions 11–13): handshake and revision range,
  isolated data and runtime roots, `start`, blocking `generate --json`,
  `model list --json` residency, `artifact` verification, `stop`, and
  termination verification of `resutd`. Map cold, model-cold and warm phases as
  decision 12 defines them. Import the result's allocator counters as
  provider-internal metrics. Treat refusal codes (`resource_refused`,
  `unsupported_*`, `incompatible_version`) as structured unsupported or failed
  trials, never as retries. Add an Engine mapping to the Klein suite. FLUX
  accepts 512 × 512 and four steps; guidance is fixed at 1.0.
- **Acceptance:** contract tests validate every copied fixture and check
  compatible and incompatible version and capability documents. An out-of-range
  revision fails cleanly before work (AT-16). Tests run with a stand-in
  executable that replays fixture documents and need no Engine build. The full
  suite still passes with no Engine present (BEN-001). On the reference Mac,
  with the configured Engine binary and the store from U5, the three-provider
  Klein suite runs three rounds in Latin-square order. It reports external wall
  time, RSS and footprint for both the CLI and the sampled daemon. It reports
  Engine-internal allocator peaks separately, labels process-cold, model-cold and
  warm trials, and leaves no `resutd` running afterwards. Binary digests are
  unchanged at teardown.
- **Stop:** no Z-Image timing. Never mutate the Engine model store, link Engine
  crates, or read Engine source beyond its README, schemas, ADRs and validation
  results.

### M6 — Repeatable Z-Image swap recovery

- **Status:** todo
- **Role:** Codex implementation session (unsandboxed on the reference Mac) ·
  **Branch:** `m/M6-z-image-recovery`
- **Outcome:** evidence-based, repeatable host recovery for Z-Image on each
  provider that generates it. A proposed recovery policy goes to the decision
  owner before any Z-Image timing baseline.
- **Do:** with the runner's host controls, run repeated Z-Image Turbo blocks
  per provider (MFLUX, Diffusers, Engine) at the pinned revision. Each block runs
  a fixed small workload, separated by teardown and a bounded recovery window.
  Record swap, free memory and pressure before, during (sampled) and after each
  block. Record time-to-recovery and whether swap returns within tolerance. Vary
  the order of providers and of FLUX/Z-Image blocks to separate model, provider
  and carryover effects. For the Engine, include a standalone Z-Image daemon epoch
  and an alternating FLUX/Z-Image epoch, because G6c's CLI serving recovered but
  its combined replay did not. Report observations only. Do not tune providers
  to pass.
- **Deliver:** `docs/validation/M6-z-image-recovery.md` with commands,
  observations, which conditions recover repeatably, and a proposed Z-Image
  `host_policy`: tolerances, recovery window, minimum free memory and block
  order constraints. Include a recommendation for each provider.
- **Acceptance:** at least three repeated blocks per provider, or a documented
  reason why a provider cannot reach that number. Every block's host state is
  retained. The proposed policy is reproducible from the recorded runs. Status
  ends `needs-user` for U3.
- **Stop:** no Z-Image timing or memory baseline, and no change to G2 or Klein
  tolerances.

### M7 — Reports and comparisons

- **Status:** todo
- **Role:** Codex implementation session (sandboxed) · **Branch:**
  `m/M7-reports-compare`
- **Outcome:** offline JSON and self-contained HTML reports and a CI-usable
  baseline/candidate comparison.
- **Do:** add `crates/reporting`. Implement `report <run> --format json|html`
  with embedded assets and no network. The report shows aligned prompts, seeds
  and images; effective settings; raw trials; median, min–max and IQR where
  meaningful; counts, exclusions and failures; missing data with reasons;
  schedule order; host state; and comparability labels (BEN-011, AT-12).
  p95 appears only above a declared sample count. Implement
  `compare --baseline --candidate --json`. It rejects incompatible suites,
  categories or environments, applies thresholds declared before the candidate
  run, flags exceeded budgets with a CI-suitable exit status, and supports
  same-commit instrumentation pairs (BEN-012, GOV-005).
- **Acceptance:** golden tests on mock runs cover reports with missing metrics,
  failed trials, compromised blocks and mixed categories. The HTML report opens
  offline from a copied directory, with no external references found by a scan.
  Compare tests cover pass, budget exceeded, incompatible manifests and
  thresholds declared after the run (rejected). The M4 and M5 real runs render
  correctly.
- **Stop:** no evidence-bundle export, quality judgments or GUI.

### M8 — Evidence-bundle export (G4 completion)

- **Status:** todo (scope depends on U2)
- **Role:** Codex implementation session (sandboxed) · **Branch:**
  `m/M8-export`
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
  Engine-provider trials export. Other providers return a structured
  `unsupported` status naming the missing provider-neutral identity, and nothing
  is fabricated.
- **Acceptance:** every copied evidence fixture gives its labelled result. A real
  M5 Engine trial exports, verifies, still verifies after being copied to
  another root, and fails with `integrity_failed` after tampering or a missing
  file. A secret and absolute-path scan of the bundle is clean. Exporting an
  MFLUX trial gives the documented unsupported status. Fixture exchange with a
  compatible reader runs only if a released Engine MCP reader exists. Otherwise
  that check is recorded as not run.
- **Stop:** no Engine schema edits from this repository. Schema changes are the
  Engine's, through U2.

### M9 — Siliconed resident-provider qualification (conditional)

- **Status:** needs-user (U4). Not started without explicit authorization.
- **Role:** Codex implementation session (unsandboxed on the reference Mac) ·
  **Branch:** `spike/m9-siliconed`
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

### Decisions for the decision owner

- **U1 — Start development with M1.** M1 is sandboxed, uses no GPU, installs
  nothing outside Cargo dependencies and touches no provider.
  *Recommendation:* approve M1 now. Approve M2–M8 one at a time after each
  review, as with the Engine gates.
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
- **U3 — Freezing recovery tolerances (OD-07).** The G2 screening values (15%
  free-memory floor, 512 MiB swap increase, no thermal warning) stay as
  provisional Klein defaults. *Recommendation:* adopt them as the Klein host
  policy at M4. Freeze the Z-Image policy from M6's evidence before any Z-Image
  baseline.
- **U4 — Siliconed qualification.** Qualifying Siliconed launches its GUI app
  and writes to its own application state, and it may need interactive license
  acceptance. *Recommendation:* defer until M5 is accepted. Then authorize M9
  with writes limited to Siliconed's own container, no license acceptance by the
  agent, and no model downloads.
- **U5 — Engine model store for M5–M6.** A Benchmark-owned Engine store needs
  about 78 GiB for both models. The reference Mac had 58 GiB free on
  2026-12-07, and a FLUX-only store needs about 28 GiB. *Recommendation:* point
  the adapter at the Engine's retained verified store
  (`resut-engine/build/g6a-model-store`) as read-only configuration. The daemon
  gets run-owned data and runtime roots. Real runs hold the workspace GPU lock,
  so they never overlap an Engine session. This is a runtime path setting, not
  a build dependency.
- **U6 — Engine measurement lock (REL-015 / Engine REL-014).** The Engine's
  published maintenance lock grants an idle lease that stops new work, so it
  cannot protect a generating run. The Engine has no managed activation yet.
  *Recommendation:* accept digest pinning before and after each block as the
  interim REL-015 control (decision 13). Ask the Engine for a lease that is
  compatible with measurement before it ships managed installation.

### Next action

The decision owner answers U1–U6, or approves M1 and defers the others to their
milestones. Then a fresh Codex implementation session runs M1 from this plan.
