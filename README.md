# Resut Benchmark

`resut-bench` is a standalone Rust CLI for controlled, sequential comparisons
of local image-generation providers. It owns its methodology, adapters and
evidence. It runs offline on macOS with a development mock and an optional
Resut Engine CLI adapter. [PLAN.md](PLAN.md) tracks milestone acceptance.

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
per phase. [Mock adapter contract](docs/adapters/mock.md)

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
records use revision 3. The SQLite store remains at revision 3 and the
runner can read earlier revision 2 records from it.
[Compatibility, storage limits and exit codes](docs/adr/0001-benchmark-contracts-v1.md)

## Pair two Resut Engine builds

The opt-in real tier uses the reference Apple Silicon Mac with 64 GB in an
unsandboxed reviewer session after the decision owner confirms. Prepare two
compatible release builds before starting. Set
`BASELINE_ENGINE_RELEASE_DIR` and `CANDIDATE_ENGINE_RELEASE_DIR` to the
directories containing the two built pairs. From the Benchmark checkout root,
copy each pair together before rebuilding either source location.

```sh
mkdir -p build/engines/baseline build/engines/candidate
cp "$BASELINE_ENGINE_RELEASE_DIR/resut" "$BASELINE_ENGINE_RELEASE_DIR/resutd" build/engines/baseline/
cp "$CANDIDATE_ENGINE_RELEASE_DIR/resut" "$CANDIDATE_ENGINE_RELEASE_DIR/resutd" build/engines/candidate/
```

For an A/A control with one build, use the same release directory for both
copies and set `aa_control = true` in the suite. To use directories named by
commit, set `executable` and `settings.daemon` for both instances. The checked-in
suite resolves paths from its own directory. In the reference workspace,
`settings.model_store` points to the sibling Engine's retained
`build/g6a-model-store` for generation, and `cooperating_lock` points to the
workspace `logs/gpu.lock`. Set these paths in the suite if preparing a
different layout.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --release -p resut-bench
bench="$CARGO_TARGET_DIR/release/resut-bench"
"$bench" validate --suite suites/engine-klein-builds.toml
RESUT_BENCH_DATA_ROOT="$PWD/build/engine-klein-data" RESUT_BENCH_REAL=1 \
  "$bench" run --suite suites/engine-klein-builds.toml
RESUT_BENCH_DATA_ROOT="$PWD/build/engine-klein-data" "$bench" runs show "$run_id"
```

Set `run_id` to the ID returned by `run` before using `runs show`. The two
rounds run baseline, candidate, candidate, baseline. Each block records
daemon startup, first generation and resident generations. CLI memory,
sampled daemon memory and Engine allocator observations are separate fields.
The runner pins both executables and holds the cooperating lock through
teardown and recovery. [Engine adapter contract](docs/adapters/engine.md)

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
Per-metric verdicts are in the JSON. [Report and comparison contracts](docs/reports.md)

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

## Measurement and host policy

`runs show` includes wall time in nanoseconds from provider spawn or request
to verified output, using the monotonic host clock. A phase that completes
after its deadline keeps `deadline_exceeded` and the actual elapsed time.
For a failed exchange, elapsed time ends when the exchange fails, before
forced teardown.

A per-invocation trial records the child's maximum RSS and lifetime peak
physical footprint in bytes. A resident trial records a sampled peak for
each counter, the number of live samples and the target interval. A
resident block also records its own lifetime high-water counters. The
counters cover the provider process and can differ. Each value carries
its unit, source, scope, method and observation status. An unavailable
value is null with a reason.

The following suite fields are optional. Place the root fields before any
TOML table. Use an absolute cooperating lock path on a filesystem that
supports `flock`, and have other holders keep the same file with `lockf -k`.
A held lock returns `busy` with exit code 5.

```toml
sample_interval_ms = 10
# cooperating_lock = "/absolute/path/to/benchmark.lock"

[host_policy]
minimum_free_memory_percent = 15
maximum_swap_increase_bytes = 536870912
require_no_thermal_warning = true
recovery_timeout_ms = 5000
on_recovery_failure = "refuse"
# competing_process_names = ["configured-process-name"]
```

The runner records memory pressure, free memory, swap, thermal state and
matching process names before each block and after teardown. Swap growth
uses the stored run baseline, including on resume. The matcher uses exact
macOS process names and excludes identified processes from the owned tree.
Recovery polls up to the configured window. With `refuse`, a check that
still fails stops the run before the next block starts and returns
`host_refused` with exit code 7. A completed block keeps its result and
teardown evidence. If teardown follows the final block, the run completes
with the violation recorded. With `compromised`, the run can continue
while marking the affected block and its trials for exclusion.
Unavailable checks remain visible as gaps in screening. They do not
establish a pass or clear a violation during recovery.

## Verify

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
mkdir -p build
export RESUT_BENCH_DATA_ROOT="$(mktemp -d "$PWD/build/verify.XXXXXX")"

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo tree --locked --workspace
```

The full suite builds both binaries and runs the pure tier with the
external mock. For focused CLI tests after a workspace build, use
`cargo test --locked -p resut-bench --test m2_contract`. For focused mock
lifecycle tests, use `cargo test --locked -p mock-provider --test lifecycle`.
The Engine contract and lifecycle checks use stand-ins, temporary data roots
and local lock files. Run them with
`cargo test --locked -p resut-bench-adapters engine::contract` and
`cargo test --locked -p resut-bench --test m4_engine`.
The reported comparison goldens and read-only report tests run with
`cargo test --locked -p resut-bench --test m5_reporting`.
Distribution tests run with `cargo test --locked -p resut-bench-reporting`.
SIGKILL and disk-full tests use test-owned subprocesses and temporary
stores. Disk exhaustion is simulated with the object quota.

### Collector calibration and independent counter check

The mock overhead calibration compares the generation path with collectors
enabled and disabled. Run it in isolation to observe the medians on the
current host.

```sh
CARGO_TARGET_DIR="$PWD/build/target" cargo test --locked -p mock-provider --test lifecycle collector_overhead -- --ignored --nocapture
```

After the user confirms the unsandboxed reference-Mac check, run this from
the repository root. The test uses a workspace-local temporary store.
It compares the two child high-water counters separately against
`/usr/bin/time -l` with the same mock options and a fresh output directory.
For each counter it prints both values and accepts an absolute difference
up to the larger of 2 MiB or 10% of the reference value.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --workspace
RESUT_BENCH_HOST_COUNTERS=1 cargo test --locked -p resut-bench --test m3_measurement reference_mac_counters_match_time_l -- --ignored --nocapture
```

## Documents

- [Requirements](docs/requirements/Resut_Benchmark_Requirements.md)
- [Suite schema](schemas/benchmark/v1/suite.schema.json)
- [Run schema](schemas/benchmark/v2/run.schema.json)
- [G2 validation report](docs/validation/G2-providers.md)
- [Repository workflow](AGENTS.md)

## License

MIT for original code. [LICENSE](LICENSE)
