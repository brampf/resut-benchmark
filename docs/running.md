# Build and run

[Documentation](README.md) · [Comparisons](comparisons.md) · [Method](method.md) · [Reports](reports.md)

## Build and probe

Use the stable Rust toolchain from `rust-toolchain.toml`.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --workspace
bench="$CARGO_TARGET_DIR/debug/resut-bench"

"$bench" engines discover --json
"$bench" probe --provider mock
"$bench" probe --provider mock --mode resident
```

Discovery and probe look for the development mock beside the CLI. Probe
prints a JSON lifecycle report and forwards provider diagnostics to stderr.
It writes to private temporary scratch. The default deadline is two seconds
per phase. [Mock adapter contract](adapters/mock.md)

## Validate, run and resume

The example suite exercises two mock instances with different build IDs.
From the repository root, copy it with the local executable and scenario
paths.

```sh
fixtures="$PWD/schemas/benchmark/v1/fixtures"
mkdir -p build
work=$(mktemp -d "$PWD/build/mock-run.XXXXXX")
sed -e "s|/example/mock-provider|$CARGO_TARGET_DIR/debug/mock-provider|" \
    -e "s|/example/|$fixtures/|" \
    "$fixtures/suite.toml" > "$work/suite.toml"
export RESUT_BENCH_DATA_ROOT="$work/data"

"$bench" validate --suite "$work/suite.toml"
"$bench" run --suite "$work/suite.toml"
"$bench" runs list
```

Copy a run ID from the output to inspect its JSON record or resume it.

```sh
run_id='<run ID from the output>'
"$bench" runs show "$run_id"
"$bench" resume "$run_id"
```

`validate` prints the SHA-256 of the exact TOML bytes and the schedule.
`validate` and `run` accept `--sha256 DIGEST` to pin those bytes. The sample
runs baseline, candidate, candidate, baseline. `runs show` includes the
schedule, trial settings, build IDs, statuses and verified artifact hashes.
Resume keeps finished trials and checks suite, executable, scenario and
environment identities. Use `resume RUN_ID --suite FILE` to check a
specific suite copy. An interrupted resident block restarts as a recorded
attempt with fresh trial IDs. Its earlier trials stay visible and are
excluded from statistics by default. The worker keeps the run lock while
it cleans up after an interruption. A concurrent run or resume returns `busy` with exit code 5.

The normal data root is
`~/Library/Application Support/de.brampf.resut.benchmark/`. The absolute
`RESUT_BENCH_DATA_ROOT` override isolates examples and tests. The store
refuses writes beyond its quota and retains committed evidence. New run
records use revision 6, and the runner also reads revisions 2 through 5. The
SQLite store uses revision 3.
[Compatibility, storage limits and exit codes](adr/0001-benchmark-contracts-v1.md)

## Workload precision

New benchmark trials use full BF16 models. Validation, new runs and resumed
measurements refuse u8 suites, including provider-level precision overrides.
8-bit comparisons require stored runs, which can be reported and compared
offline. Engine 0.5.x and 0.6.x list old private 8-bit and 4-bit versions as retired
and serves full weights only.
[Historical 8-bit results](reports.md#8-bit-and-cross-precision-comparisons)

## Offline reports and build verdicts

Point `RESUT_BENCH_DATA_ROOT` at the run's store before rendering.

```sh
"$bench" report "$run_id" --format json > run-report.json
"$bench" report "$run_id" --format html > run-report.html
```

Open the HTML file locally, or copy it to another directory with no assets
beside it. The reports align prompts, seeds and generated images and show
statistics, failures, exclusions, schedules, host checks and provenance.

Supply a thresholds file to `run` before measuring a candidate. Use either
comparison form with a file whose bytes match the recorded SHA-256. A fresh
checkout or copy works because the run's stored commitment supplies the
pre-measurement timestamps.

```sh
"$bench" compare --run "$run_id" \
  --baseline-instance baseline --candidate-instance candidate --thresholds "$thresholds"
"$bench" compare --baseline "$baseline_run_id" --candidate "$candidate_run_id" \
  --thresholds "$thresholds"
```

Cross-run compatibility differences require the labelled
`--allow-incompatible` override. The aggregate verdict exits 0 for
`within_budget`, 8 for `improved`, 9 for `regressed` and 10 for `inconclusive`.
Per-metric verdicts are in the JSON. [Report and comparison contracts](reports.md)

### Pending real A/A verdict check

After the decision owner confirms, run the following in the unsandboxed
reviewer session on the reference Mac from the Benchmark checkout root.
It assumes the existing M4 A/A suite at `build/engine-klein-aa.toml`, which
points at the two copies of the same pinned build and the cooperating GPU lock.
Use a fresh store and copy the thresholds before running the suite.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --release -p resut-bench
bench="$CARGO_TARGET_DIR/release/resut-bench"
check=$(mktemp -d "$PWD/build/m5-aa.XXXXXX")
thresholds="$check/engine-klein.toml"
cp suites/thresholds/engine-klein.toml "$thresholds"
export RESUT_BENCH_DATA_ROOT="$check/data"

"$bench" validate --suite build/engine-klein-aa.toml
RESUT_BENCH_REAL=1 "$bench" run --suite build/engine-klein-aa.toml \
  --thresholds "$thresholds" > "$check/run.json"
run_id=$(jq -er 'select(.status == "complete") | .run_id' "$check/run.json")
"$bench" report "$run_id" --format json > "$check/report.json"
"$bench" report "$run_id" --format html > "$check/report.html"
compare_status=0
"$bench" compare --run "$run_id" --baseline-instance baseline \
  --candidate-instance candidate --thresholds "$thresholds" \
  > "$check/compare.json" || compare_status=$?
printf 'Compare exit %s\n' "$compare_status"
```

Review each phase and metric. In particular, short startup samples can
produce an inconclusive verdict even in an A/A control.

## Export and verify evidence

Select an Engine, MFLUX or Diffusers generation trial by its numeric ID from
`runs show`, or export all eligible trials as a collection. Exports use
evidence bundle revision 2. The output directory must be new and its parent
must exist outside the run store.

```sh
"$bench" export "$run_id" --format evidence-bundle --trial "$trial_id" --output ./trial-bundle
"$bench" verify-bundle ./trial-bundle

"$bench" export "$run_id" --format evidence-bundle --all-eligible --output ./run-bundles
for bundle in ./run-bundles/trial-*; do "$bench" verify-bundle "$bundle"; done
```

Verification reads revisions 1 and 2 and works on a copied directory
independently of the run store or an Engine installation. Mock trials and
other ineligible selections return `unsupported`.
[Evidence bundle contract](export.md)

## Update or remove

Benchmark is released as source only. To update, get the newer tag in your checkout and build again
with the same commands. Your runs stay in place, and newer versions can read them.

Runs are stored in `~/Library/Application Support/de.brampf.resut.benchmark/`, or in the folder you
set with `RESUT_BENCH_DATA_ROOT`. To remove Benchmark, delete the checkout. Delete the folder with the
runs too if you no longer need the results.
