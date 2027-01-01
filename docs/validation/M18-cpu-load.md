# M18: notice other CPU load during timed trials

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
