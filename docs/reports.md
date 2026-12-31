# Reports and comparisons

## Reports

`resut-bench report RUN_ID --format json|html` reads the existing store with
SQLite in read-only mode. It verifies the recorded suite and artifact hashes
through the run store and uses the immutable suite copy to resolve scheduled
prompts and seeds. Both formats show the recorded plan, block attempts, host
observations, trial settings, build identity and evidence. Engine PNGs embed
as data URIs in HTML. JSON gives their SHA-256 and length. Mock text artifacts
remain in the raw trial record. The HTML has inline CSS, no script and a
content security policy that permits only inline styles and embedded images.
The HTML file can be copied without the store.

Summaries group by instance, prompt and seed, phase and metric. Process startup
has no prompt or seed. Engine process-cold startup has its own rows. For Klein
and Z-Image, model-cold and verified resident warm generation each have
their own rows. Startup CLI
high-water memory, generation CLI high-water memory, sampled daemon trial
peaks and Engine allocator observations retain their own definitions. Block
lifetime high-water is available in the block evidence. Raw observations
include sampling count, target interval and any unavailable or estimated
value and reason.

Statistics use successful measured observations from eligible trials.
Warmups, failures, settings mismatches, compromised host state, excluded
block attempts, invalidated runs and unverified Engine phases stay in the
raw evidence with exclusion labels. A statistic is withheld when measurement
definitions differ. Eligible trials without a measured value count as missing
and include their reason. The optional CPU policy uses independently measured
host load to determine eligibility. Median and min–max
appear for any nonempty group. IQR starts at four samples. p95 starts at 100
samples, corresponding to five expected samples in the top five percent.
Quantiles use linear interpolation between adjacent order statistics.

## Other CPU load in revision 7

Every committed revision 7 trial stores `metrics.other_cpu_percent` as a
measured or unavailable observation, with its source, system scope, percent
unit and subtraction method. A value of 100 means one logical CPU was fully
occupied on average over the trial wall-time window. The measure includes
kernel or driver work for the benchmark's own GPU jobs where macOS cannot
attribute that work to an owned process.

With `maximum_other_cpu_percent` set, a value strictly above it or a missing
measured value excludes that trial. The trial, output and measurement remain
in the run record with no change to the block's status. Report revision 2 adds
`other_cpu` rows for each recorded instance and phase. The rows count each CPU
exclusion reason and give the highest measured value, or null when none was
measured. The counts and peak cover every recorded trial in the phase,
including warmups and trials that already have a different exclusion. HTML
shows the same rows and labels the affected trials. With the policy unset the
exclusion counts are zero. The five Engine suites use the calibrated 250%
limit. The two external Klein suites record load without applying a limit.
Study revision 2 also records load without exclusions. A busy Mac can leave
a completed run with too few eligible trials for a comparison result.

Comparison revision 3 applies when either run is revision 7 or later. Each
revision 7 side includes its own `other_cpu` rows. The comparison uses the
eligible timing, memory and PNG evidence. Where CPU exclusions leave fewer
than two eligible measured samples on a side, the row shows the remaining
sample counts with a reason and no relative change or interval. Budgeted rows
are inconclusive and the usual aggregate verdict rules apply. This also covers
threshold-free and cross-precision estimates, and the G2 reference deltas in
reports. Earlier comparisons keep their
revision 1 or 2 layouts and behavior.

For position balance, losing every otherwise eligible trial in a scheduled
block removes that block from the usable balance calculation. The check also
applies within each compared phase. An otherwise balanced multi-instance
comparison whose usable blocks lose position balance reports the problem and
withholds the affected relative results. A single excluded trial can still
leave a block represented. Block-wide footprint evidence requires clean
coverage across the entire block, since a lifetime maximum or a maximum over
every generation can include a disturbed trial.

<a name="qwen-image-21-turbo"></a>

## Qwen-Image-2.1-Turbo and FLUX 3 Image Klein

Run revision 6 adds `first_job` and `follow_up_job`. The former is the
first job after daemon start. Both totals include reading weights. A
follow-up saves only model handle setup. Process startup remains a
separate observation. The JSON and HTML reports group these cases by
instance and phase.

The stage rows are descriptive. They summarize text encoding, the first
denoising step, the later-step mean rounded to the nearest nanosecond,
decoding and the Engine's `run` duration. The later-step mean uses steps
2–8 for Turbo and 2–16 for FLUX 3. It requires a measured observation for
each step with the same measurement definition. Text encoding, the first
denoising step and decoding include the cost of accessing that stage's
weights. The Engine times the whole stage. Missing stages are unavailable.
Raw observations retain the original Engine source, stage and measurement
method.

A measured zero for `mlx_active_bytes` is a valid end-of-job observation.
The allocator job peak and sampled daemon memory are reported
separately. The model-load peak and admission estimate are omitted for
these models because neither measures peak memory during the staged reads.
Revision 1 threshold files accept `[budgets.first_job]` and
`[budgets.follow_up_job]` for total wall time and comparable peak memory
metrics. Stage timings and end-of-job counters are descriptive only.
A zero baseline median yields no ratio or per-metric verdict. A budgeted
metric without a verdict makes the aggregate comparison inconclusive
unless another metric regresses. The
[frozen Turbo budgets](../suites/thresholds/engine-qwen-turbo.toml) come
from the spread within one A/A run. Their 10% limit on
job time cannot reveal smaller changes.

## Comparison revision 1

Create or copy a revision 1 thresholds TOML before starting the candidate.
`run --suite FILE --thresholds FILE` records the SHA-256 of exact file bytes,
filesystem timestamps, and a recording timestamp atomically with the new run.
Resume carries the original commitment. For `compare`, supply a file with
the same SHA-256. The recorded creation, modification, metadata change and
commitment times establish that the thresholds predate the candidate's
earliest recorded non-warmup trial. A byte-identical copy or fresh checkout
works with newer filesystem timestamps. The JSON shows the supplied file
under `thresholds` and the record used for validation under `commitment`.
A run without a commitment still renders normally and comparison returns
`thresholds_not_recorded`.
The commitment uses an additive table in store revision 3. Older stores read
without migration and the raw run record schema is unchanged.

A budget is a fraction in `[0, 1)` keyed by phase and metric, such as
`[budgets.warm]` with `wall_time = 0.05`. Every declared budget gets a result
for each scheduled case of its phase. An unsupported or unrecorded metric
can make the result inconclusive. The [Klein example](../suites/thresholds/engine-klein.toml)
documents its relation to the M4 A/A noise floor.

The [Z-Image Engine suite](../suites/engine-z-image-builds.toml) supports the
same comparison forms for new benchmark runs admitted under
[U3](validation/M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3).
The [proposed Z-Image budgets](../suites/thresholds/engine-z-image.toml) use
the largest within-build, within-condition spreads across G8a and the
standalone M7 Engine conditions. G8a measured two different builds. The
spread calculation uses each build's samples separately, and the difference
between their medians estimates neither repeatability nor a noise floor.
Study runs remain ineligible for `compare`. Use `study --policy` to replay
their recovery evidence.

Within-run comparison selects distinct provider instances. Cross-run
comparison selects the sole instance in a single-instance run or the
`baseline` and `candidate` instances on their respective sides. Use the
instance flags to select other IDs. Cross-run comparisons require matching
suite bytes, workload, comparison category, host policy, hardware identity
and OS build. Runner digests are shown for attribution. The cross-run flag
`--allow-incompatible` records the mismatches and sets
`comparability_override` when used to admit them. A multi-instance baseline
must retain position balance across eligible completed blocks. Carryover
effects remain unverified. Same-commit Engine instrumentation pairs
record the shared commit, dependency lock, toolchain and build settings and
show the variant or feature change. Dirty identities stay visible on either
side.

The JSON output includes per-case medians, sample counts, the baseline
median denominator, and `(candidate - baseline) / baseline`. All budgeted
metrics use lower-is-better semantics. The 95% percentile bootstrap
independently resamples each side's measured trials with replacement at its
observed size. It uses 10,000 resamples and seed 20261207. The interval spans
the interpolated 2.5th and 97.5th percentiles of candidate-to-baseline median
ratios. At least two measured samples per side and a positive baseline on
every possible resample are required. The interval assumes independent
trials within a case. Shared block and host effects fall outside the model.

| Metric outcome | Interval for budget `b` | Exit |
| --- | --- | ---: |
| `regressed` | Entirely above `1 + b` | 9 |
| `improved` | Entirely below `1 - b` | 8 |
| `within_budget` | Entirely inside inclusive bounds | 0 |
| `inconclusive` | Crosses a bound or has insufficient comparable evidence | 10 |

The aggregate exit status uses the precedence regressed, inconclusive,
improved, then within budget. Inspect individual metrics for mixed changes.
Rejected comparisons return a structured error with exit 1. CLI syntax
errors return 2.

## Engine comparisons in revision 2

When both selected instances are Resut Engine and both runs use run
revision 6 or later, `compare` reports each side's Engine version and
effective optimizations under `engine`. For records through revision 6,
eligible Engine pairs use comparison revision 2 and other pairs use
comparison revision 1. Optimizations may differ across
sides. Inconsistent values among one side's eligible generation trials
return `inconsistent_optimizations`.

Every prompt and seed case shows the eligible PNG hashes, whether each side
produced a single hash and whether the two sides match. The evidence covers
model-cold and warm generation for resident models and first-job and
follow-up generation for models that read weights per job. A match requires
one shared hash across both sides. When hashes differ, the comparison
decodes a differing pair and reports maximum and mean
absolute 8-bit sRGB channel differences and peak signal-to-noise ratio
(PSNR, dB). When a side varies, all its hashes are listed and the result
identifies the deterministic pair used for the channel statistics. A
`null` match indicates missing evidence. A `null` PSNR for a decoded pair
indicates identical pixels despite different PNG bytes. If image sizes
differ in an overridden comparison, the output reports the hash mismatch
and why channel differences are unavailable. These measurements are
descriptive. A person must inspect the images to assess quality. Use the
HTML report to see each trial's image.

Use `--descriptive` for an initial Engine comparison without a threshold
commitment. It reports total wall time, MLX peak, daemon RSS and daemon
physical footprint for the generation phases recorded by the selected
instances. Use the report for full per-phase distributions, including
min–max. For a budgeted comparison, use `--thresholds FILE` and commit the
same file before the candidate run. Image evidence has no effect on a
performance verdict. Stored cross-precision trade-offs keep descriptive
estimates and their trade-off label.

Daemon RSS and physical footprint stay visible. For models that read
weights per job, Engine 0.4.x maps file pages and Engine 0.5.x and 0.6.x
read into buffers. Comparisons across these loading methods withhold
daemon memory ratios and mark any such budget inconclusive. Use MLX
peak for those pairs.

Engine 0.7.x maps weights per job. Comparisons with earlier builds retain
daemon RSS and footprint observations but omit ratios. MLX counters miss
MPSGraph allocations, so any MLX budget involving 0.7.x is inconclusive.
Arithmetic may differ. Image review and performance limits stay unchanged.

Z-Image Turbo uses the same nine-step workload on Engine 0.5.x and 0.6.x.
The 0.6 series skips a zero-length step and performs eight evaluations.
Compare whole-job measurements for the workload.

## 8-bit and cross-precision comparisons

8-bit comparisons require stored runs from before the 2026-12-29 BF16-only
decision. The runner reads the verified immutable suite from the run store
for offline replay. Run and validate commands now require BF16 for model
workloads. Resuming a stored u8 run for new measurement is refused.
Engine 0.5.x and 0.6.x list retired private u8 and u4 versions in their
inventory and serve full weights only.

New run records include `engine_model_source` for admitted Engine instances
and in their trial provenance. Reports and comparisons show either
`hugging_face_cache` or `engine_store`. Older records omit the field and
retain their original replay and comparison output.

Use `compare --run RUN_ID --baseline-instance baseline --candidate-instance
candidate --thresholds FILE` for the historical paired runs. Supply threshold
bytes matching the saved commitment. The table lists the original inputs.
The four u8-specific files are retained at their original paths as historical
inputs because replay must match the committed bytes. The two BF16 files
also serve the active Engine build suites.

| Workload | Engine BF16 versus Engine 8-bit | Engine versus MFLUX, both 8-bit |
| --- | --- | --- |
| Klein | [Metric selection](../suites/thresholds/engine-klein.toml) | [Paired thresholds](../suites/thresholds/engine-mflux-klein-u8-pairings.toml) · [Warm-only thresholds](../suites/thresholds/engine-mflux-klein-u8.toml) |
| Z-Image Turbo | [Metric selection](../suites/thresholds/engine-z-image.toml) | [Paired thresholds](../suites/thresholds/engine-mflux-z-image-u8-pairings.toml) · [Warm-only thresholds](../suites/thresholds/engine-mflux-z-image-u8.toml) |

When the selected precisions differ, `compare` labels the result
`Cross-precision trade-off · descriptive results only` and returns exit 0
on success. It shows each side's requested precision, estimates and
bootstrap intervals with the usual eligibility and compatibility checks.
The threshold commitment fixes the metric selection, and the output omits
budgets and verdicts. A report for a mixed-precision run carries the same
label in JSON and HTML.

Both same-precision wall-time pairings record the origin phase and coverage
on each side. Their thresholds are keyed by pairing.

| Threshold pairing | Engine wall time | MFLUX wall time |
| --- | --- | --- |
| `practical_generation` | Generate CLI startup, generation with resident weights, artifact inspection and PNG verification. Daemon startup, model load and quantization fall outside the interval. | Process startup, model load, on-load quantization from the pinned snapshot, generation, process exit and PNG verification. |
| `practical_model_cold` | Generate CLI startup, first load of preconverted 8-bit weights, generation, artifact inspection and PNG verification. Daemon startup and weight conversion fall outside the interval. | The same full invocations used in `practical_generation`. |

`practical_block.peak_physical_footprint` compares one value per eligible
block. Engine uses the daemon's process lifetime maximum read just before
stop. MFLUX uses the largest process lifetime maximum among all invocations
in the block, including warmups. Each side reports its measurement source
and method. When Engine lifetime maxima are insufficient, the comparison
can show the largest daemon sampled peak from each block's generation
windows alongside MFLUX's lifetime maxima. The method difference is
explicit and the memory verdict is inconclusive. The raw run report keeps
the individual memory scopes and methods.

The paired threshold files cover all three metrics. To judge Engine
relative to MFLUX in the paired runs, select
`--baseline-instance candidate --candidate-instance baseline`. Comparison
labels record that MFLUX quantizes more components than Engine's eligible
denoiser weights. These workloads measure practical performance.

## M4 read-only replay

The existing run `2cb3022b1d7679ff69d50650ab2b6bc1` rendered from
`build/engine-klein-data` into `build/m5-review/m4.json` and
`build/m5-review/m4.html`. The output contains 32 trials, four excluded
warmups and 28 embedded images. Both warm allocator medians were
16,462,658,390 bytes. A copy at `build/m5-review/offline/report.html`
parsed with `xmllint --html --nonet` and had zero external image
sources, links or scripts. The stand-in test also decodes every embedded PNG
from its copied HTML and verifies the bytes. A graphical browser check
remains pending. The SQLite index and both object hashes matched before and
after the replay.

The command used `RESUT_BENCH_DATA_ROOT="$PWD/build/engine-klein-data"`.

```sh
build/target/debug/resut-bench compare --run 2cb3022b1d7679ff69d50650ab2b6bc1 \
  --baseline-instance baseline --candidate-instance candidate \
  --thresholds suites/thresholds/engine-klein.toml
```

The revised candidate exited 1 with this JSON when replayed after B1.

```json
{"detail":"candidate run has no pre-measurement threshold commitment","status":"thresholds_not_recorded"}
```
