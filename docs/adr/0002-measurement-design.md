# 0002 Measurement design

The rules behind every comparison. [In plain words](../method.md) · [Formats and storage](0001-benchmark-contracts-v1.md)

## Independence

- No part of Resut Engine is linked, and none is needed to build or test. Copies of its public formats are data, with origin and checksum.
- An adapter acts only on exit status, documented output, declared files and its own observation of the process. Error output
  is stored and never interpreted.
- The stand-in program for tests is a real process. Tests can only then cover crashes, hangs and signals.

## Order and repetition

- All candidates run in blocks. The order rotates each round, so each candidate takes each position equally often. For
  two candidates this gives A, B, B, A. This balances a drift of the Mac, not every effect of one program on the next.
- Rounds default to the number of candidates. Engine blocks measure startup and the first picture
  before warm-ups. Each block defaults to one excluded warm-up and five measured repetitions per
  prompt and seed pair. Qwen Turbo and FLUX 3 suites set warm-ups to zero.
- The order is fixed and stored before the first measurement.
- A comparison in only one order is labelled and cannot serve as a baseline.

## What is measured

- **Time** from starting the program or sending the request until the image is checked, on the host's monotonic clock.
- **Starting cold and continuing warm** are separate phases. An adapter says which phases its program has.
- **Memory** has several meanings: largest resident size, physical footprint, counters of the program itself. They are
  reported separately with their source, and never added or exchanged.
- A missing value is `unavailable` with a reason.

## Keeping it clean

- **Before and after each block** the tool records memory pressure, free memory, swap, temperature warnings and competing programs.
  If the Mac does not recover after a block, that block is excluded from statistics, comparisons and exports. Its data stays stored.
  By default (`refuse`) the run also stops there. After the last block it finishes with the failure recorded. With `compromised` the
  run goes on. The rule also applies when older runs are read. Their stored data is not changed.
- **Defaults:** 15% free memory, at most 512 MiB more swap than at the start, no temperature warning.
- **Z-Image benchmarks** require at least 55% free memory, at most 512 MiB extra swap, no thermal
  warning and at most 30 seconds for recovery. Set `on_recovery_failure = "refuse"`, `keep_awake = true`
  and a nonempty `cooperating_lock`. Include `resutd` in `competing_process_names`.
  Include `WallpaperAerialsExtension`, `ScreenSaverEngine`, `legacyScreenSaver`, `Siliconed` and
  `silicore-worker` in `active_competing_process_names`. Set the activity threshold to at most
  10% of one CPU core over exactly 250 ms.
- **Other processor load** is measured for each image. The Engine suites exclude trials above 250% of one core or without a reading. Quiet runs
  reached at most 244%, and a load of about 240% had no visible effect. Loads of 840 to 1225% cost 6 to 8% time. This was calibrated with
  FLUX.2 klein and FLUX 3 at 512 × 512 only.
- **A lock file** keeps apart only jobs that lock the same file.
- **Programs are fingerprinted** before and after each block. A change makes the block invalid.
- Only processes the tool started itself are stopped, first politely, then by force, and the end is verified.

## Verdicts

- Limits are in a file whose checksum is recorded before the first measurement.
- For each metric the report shows both medians, the change, and a 95% bootstrap interval for the ratio, with a fixed seed.
- `regressed` or `improved` means that the whole interval is outside the limit, `within_budget` that it is inside. Otherwise the
  verdict is `inconclusive`.

## Decisions by the owner

| Date | Decision |
|---|---|
| 2026-12-07 | Real runs, host defaults and the order of milestones |
| 2026-12-08 | The Z-Image rules above |
| 2026-12-08 | **No adapter for Siliconed.** It drew a test image, but offers no safe way to quit it or to keep its queue for a measurement |
| 2026-12-29 | Engine models come from the Hugging Face cache. Engines before 0.3 need a converted store in `settings.model_store` |
| 2026-12-29 | New runs use full models only. Old 8-bit runs can still be read |
| 2026-12-30 | With a CPU limit, trials over it or missing a reading are excluded and counted in the report |
