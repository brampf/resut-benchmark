# Reports and comparisons

## Report revision 1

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
has no prompt or seed. Engine process-cold startup, model-cold generation and
verified resident warm generation each have their own rows. Startup CLI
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
and include their reason. No outlier filter is applied. Median and min–max
appear for any nonempty group. IQR starts at four samples. p95 starts at 100
samples, corresponding to five expected samples in the top five percent.
Quantiles use linear interpolation between adjacent order statistics.

## Comparison revision 1

Create or copy a revision 1 thresholds TOML before starting the candidate.
`run --suite FILE --thresholds FILE` records the SHA-256 of exact file bytes,
filesystem timestamps, and a recording timestamp atomically with the new run.
Resume carries the original commitment. The thresholds file needs to be
available to `compare` with the same bytes and with timestamps no later than
the candidate's earliest recorded non-warmup trial. The check covers creation,
modification and filesystem metadata change time because APFS clones can
preserve creation and modification times. A changed or copied file after
measurement is ineligible. A run without a commitment still renders normally.
The commitment uses an additive table in store revision 3. Older stores read
without migration and the raw run record schema is unchanged.

A budget is a fraction in `[0, 1)` keyed by phase and metric, such as
`[budgets.warm]` with `wall_time = 0.05`. Every declared budget gets a result
for each scheduled case of its phase. An unsupported or unrecorded metric
can make the result inconclusive. The [Klein example](../suites/thresholds/engine-klein.toml)
documents its relation to the M4 A/A noise floor.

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

It exited 1 with this JSON.

```json
{"detail":"thresholds SHA-256 63374f0e5ae01b3a70e1a157f6096ae59043e765bdb311d623f6323e2c5b0a92 has creation 1796669264366, modification 1796669264367, and metadata change 1796669264367 (Unix ms). Candidate first measured trial started at 1796668772169","status":"late_thresholds"}
```
