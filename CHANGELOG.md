# Changelog

## 0.7.1 (January 2027)

[Release notes](docs/validation/0.7.1-release-notes.md) · Source only.

- A block no longer counts when the Mac fails the check after it. Its data stays in the record. This also applies to runs
  recorded earlier. The published comparisons are not affected.

## 0.7.0 (January 2027)

[Release notes](docs/validation/0.7.0-release-notes.md) · Source only.

- Advance the workspace from 0.2.0 to 0.7.0 to match the Engine. Record and
  report revisions are unchanged.

- Correct the measurement and sharing instructions and the link in Python setup errors.
- Shorten the plan, decisions, adapter pages and session log to what applies today. Trial scripts and older records
  stay in the Git history.
- Add [third-party notices](THIRD_PARTY_NOTICES.md) for all packages.
- The README explains what Benchmark is for and shows an example result. The
  manual moved to [its own pages](docs/README.md), with the method in plain words.
- Compare Swift Engine 0.7.x with earlier builds across four supported models.
  Benchmark does not support the 40-step Qwen model.
  Pin the four resource bundles and flag incompatible memory measurements.

- Support Engine 0.6.x with the existing revision 1 adapter interfaces.
  Compare the same nine-step Z-Image workload across 0.5.x and 0.6.x
  using whole-job measurements. Apply the staged process-memory
  comparability rule when pairing 0.4.x with 0.6.x.

- Record CPU load outside the runner and owned providers for every timed trial
  in run revision 7. An optional host-policy limit excludes individual trials
  with excess load or unavailable readings. Reports and comparisons show the
  counts and peaks and withhold conclusions when too few clean samples remain.
  The five Engine suites use the calibrated 250% limit. The two external
  Klein suites record load without filtering.

- Add comparison revision 2 for Engine pairs with run revision 6 or later.
  Report versions, effective optimizations and descriptive PNG differences.
  Support threshold-free comparisons of recorded generation phases.
- Measure pinned FLUX 3 Image Klein on Engine 0.4.x and 0.5.x with two
  ABBA suites. Keep daemon memory observations and use MLX peak to compare
  memory for models that read weights per job across those series. Track
  reviewer-confirmed measurements by Engine version. Add the approved
  FLUX 3 performance budgets.

- Record the Engine's end-of-job allocator cache in benchmark runs and
  publish it under the existing `mlx_cached_bytes` metric.

- Add an Engine build comparison suite for the pinned eight-step
  Qwen-Image-2.1-Turbo workload. Record first and follow-up jobs and
  descriptive stage timings in run revision 6. Preserve legacy replay and
  use revision 2 for evidence bundles. Add frozen Turbo budgets derived
  from identical builds.

- Support Engine 0.5.x and refresh the revision 1 fixtures from v0.5.0.
  BF16 runs can use the Hugging Face cache or an explicit store, including
  a store that also lists retired private versions.
- Restrict new trials to BF16. Remove the Engine and MFLUX u8 execution
  paths and the active precision trade-off suites. Stored u8 runs retain
  their offline replay, report and comparison behavior, with the original
  comparison thresholds available as historical inputs.
- Support Engine 0.1.x through 0.4.x and refresh the revision 1 schemas.
  Checked-in BF16 Engine suites use pinned Hugging Face snapshots on Engine
  0.3 or later. Explicit BF16 stores remain available.
  New evidence and reports identify each Engine instance's model source.
  Cache-backed runs reuse admission verification receipts in each private
  block root.
- Admit the pinned Z-Image Turbo workload to benchmark mode under U3.
  Add an ABBA Engine build suite and proposed phase-specific verdict budgets.
- Export revision 2 evidence bundles for Engine, MFLUX and Diffusers.
  Verify both published bundle revisions. External PNG exports remove
  text and EXIF metadata while preserving image data.
- Refresh the Engine schemas to G7a and record Engine measurement lease
  outcomes in run revision 5. Older Engine builds use digest pinning, and
  older run records remain readable.

- Record the M9 Siliconed probe and reviewer-confirmed Z-Image Turbo smoke
  result. Recommend deferring a managed resident adapter until documented
  teardown and exclusive use are available.
- Add offline pinned Z-Image Turbo study workloads for Engine, MFLUX and
  Diffusers, including cold daemon epochs and alternating model epochs.
- Record in-block host observations and post-teardown recovery polling in run
  revision 4. Study runs preserve failed recovery, support host-policy replay,
  and are ineligible for timing comparisons. Older run records remain readable.
- Preserve partial process census results as estimated observations, including
  empty match lists. Record the M7 reference study and the U3 policy proposal.
- Add the macOS Rust workspace and `resut-bench engines discover --json` and
  `resut-bench probe --provider mock`.
- Exercise per-invocation and resident provider lifecycles with an external
  development mock, per-phase deadlines, structured failures, and verified
  cleanup after failure or runner interruption.
- Add revision 1 TOML suites, provider instances, exact-byte digest pinning
  and persisted cyclic Latin-square schedules.
- Add a bundled SQLite run store with atomic content-addressed artifacts,
  quota enforcement, an exclusive runner lock and compatible resume.
- Add `validate`, `run`, `resume` and `runs list|show` for the development
  mock, with versioned suite and run schemas and fixtures.
- Move provider scratch away from installed binaries. Keep the writer lock
  and verified teardown active when the run CLI is interrupted.
- Record interrupted resident block attempts and restart them with fresh
  trial IDs, preserving the earlier trials and their exclusion status.
- Measure monotonic generation time and separate child RSS and physical
  footprint high-water counters. Record resident trial sampled peaks and
  resident block lifetime counters.
- Screen the host at block boundaries with configurable recovery and an
  optional cooperating `flock`. Persist host refusals and compromised
  blocks alongside trial evidence.
- Advance the workspace to 0.2.0, run records to revision 2 and the SQLite
  store to revision 3. Older stores are refused without writes or migration.
- Add the optional Resut Engine CLI provider and a counterbalanced Klein
  suite for comparing two pinned Engine builds. Record process-cold,
  model-cold and warm observations with separate CLI, daemon and allocator
  metrics.
- Publish run record revision 3 and preserve reads of revision 2 records.
  Report an unfinished provider teardown after a worker crash before
  starting another block in that data root.
- Render read-only JSON and self-contained HTML reports with aligned cases,
  recorded build identities, and phase-specific performance summaries.
- Add within-run and cross-run comparison verdicts, including dirty labels
  and same-commit instrumentation pairs. Commit threshold hashes and file
  timestamps at run creation and report deterministic bootstrap intervals.
- Add offline MFLUX 0.24.0 and Diffusers 0.43.0 Klein adapters with
  verified G2 snapshot files, environment and executable pins, and decoded
  PNG artifacts. Record provider-specific scheduler, RNG and noise evidence.
- Add position-balanced Klein suites for the two external providers and the
  three-provider baseline with Engine. Add descriptive G2 median and range
  comparisons to offline reports and screen aerial wallpaper in real Klein suites.
- Screen real Klein competitors by CPU activity while preserving the
  presence screen for idle daemons that can hold model memory. Record matched
  processes and their CPU observations at host boundaries.
- Hold temporary IOKit display and idle-system sleep assertions during real
  Klein runs, with baseline refusal and recorded state at block boundaries.
- Export portable revision 1 evidence bundles for Engine generation trials
  from the read-only run store, with separate CLI, daemon and allocator
  measurements. Verify bundles offline against the published schema, path
  rules, file lengths and SHA-256 digests.
