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
records use revision 6, and the runner also reads revisions 2 through 5. The
SQLite store uses revision 3.
[Compatibility, storage limits and exit codes](docs/adr/0001-benchmark-contracts-v1.md)

## Workload precision

New benchmark trials use full BF16 models. Validation, new runs and resumed
measurements refuse u8 suites, including provider-level precision overrides.
8-bit comparisons require stored runs, which can be reported and compared
offline. Engine 0.5.x and 0.6.x list old private 8-bit and 4-bit versions as retired
and serves full weights only.
[Historical 8-bit results](docs/reports.md#8-bit-and-cross-precision-comparisons)

## Pair two Resut Engine builds

The opt-in real tier uses the reference Apple Silicon Mac with 64 GB in an
unsandboxed reviewer session after the decision owner confirms. Apply the
[real-run host preparation](#run-the-real-klein-tier) before each run. Prepare two
compatible Engine builds before starting. The adapter accepts 0.1.x through
0.7.x with revision 1 machine interfaces. Set
`BASELINE_ENGINE_RELEASE_DIR` and `CANDIDATE_ENGINE_RELEASE_DIR` to the
directories containing the two built pairs. From the Benchmark checkout root,
copy each pair into a fresh directory before rebuilding. Keep Swift resource
bundles beside the binaries. The runner pins their contents with the build.

```sh
mkdir -p build/engines/baseline build/engines/candidate
for side in baseline candidate; do
  src=$BASELINE_ENGINE_RELEASE_DIR
  if [ "$side" = candidate ]; then src=$CANDIDATE_ENGINE_RELEASE_DIR; fi
  cp "$src/resut" "$src/resutd" "build/engines/$side/"
  if [ -f "$src/mlx.metallib" ]; then cp "$src/mlx.metallib" "build/engines/$side/"; fi
  if [ -d "$src/Resut_ResutMetal.bundle" ]; then
    cp -R "$src"/Resut_Resut*.bundle "build/engines/$side/"
  fi
done
```

For an A/A control with one build, use the same release directory for both
copies and set `aa_control = true` in the suite. To use directories named by
commit, set `executable` and `settings.daemon` for both instances. The checked-in
suite resolves paths from its own directory. BF16 uses the complete pinned
Hugging Face snapshot with Engine 0.3.x through 0.7.x. The cache is selected by
`HF_HUB_CACHE`, then `HF_HOME/hub`, then `~/.cache/huggingface/hub`.
Populate it explicitly before the run. For Engine builds older than 0.3,
prepare a converted store yourself and set `settings.model_store` in the
suite. Set `cooperating_lock` to the shared GPU lock if preparing a
different layout.
The first cache probe verifies the snapshots before the measured schedule
and seeds later probes and blocks with verification receipts.
[Engine adapter](docs/adapters/engine.md)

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

## Compare Klein 4B across providers

The external-only suite runs MFLUX and Diffusers in ABBA order and works
without an Engine installation. The three-provider suite uses Engine,
MFLUX and Diffusers in a three-round Latin square. Each block contains an
excluded warmup and five measured generations. The Engine also records its
process-cold and model-cold phases. The workload is the pinned Klein 4B
snapshot, 512 × 512 pixels, four steps, seed 42, guidance 1.0 and the G2 mug
prompt. The comparison category is practical performance. RNG and scheduler
equivalence remain unestablished. [Adapter contracts](docs/adapters/klein.md)

### Recreate the G2 Klein environments

Environment recreation and real runs take place in the unsandboxed reviewer
session on the reference Mac after the decision owner confirms. Start at the
Benchmark checkout root. G2 used the arm64 macOS wheel for uv 0.13.13,
downloaded separately to `build/g2/uv-0.13.13.whl`. Verify and extract that
wheel into the project. [uv 0.13.13 files](https://pypi.org/project/uv/0.13.13/#files)

```sh
mkdir -p build/g2/tools
printf '%s  %s\n' \
  c2fb77e3002ee32e993f964a0f5edb2df289bf4e20ca0cc4f0b82e0668910c02 \
  build/g2/uv-0.13.13.whl | shasum -a 256 -c && \
  unzip -p build/g2/uv-0.13.13.whl '*/scripts/uv' > build/g2/tools/uv && \
  chmod u+x build/g2/tools/uv
printf '%s  %s\n' \
  e3884223f0cef50c8691167411c9607bc9f4dbf62f936a783abc8a5a250cde80 \
  build/g2/tools/uv | shasum -a 256 -c
```

Use the G2 setup commands in this order.

```sh
export UV_CACHE_DIR="$PWD/build/g2/uv-cache"
export UV_PYTHON_INSTALL_DIR="$PWD/build/g2/python"
uv="$PWD/build/g2/tools/uv"
"$uv" python install --no-bin 3.12.16
"$uv" venv --python 3.12.16 build/venvs/mflux
"$uv" pip install --only-binary :all: --python build/venvs/mflux/bin/python 'mflux==0.24.0'
"$uv" venv --python 3.12.16 build/venvs/diffusers
"$uv" pip install --only-binary :all: --python build/venvs/diffusers/bin/python \
  'diffusers==0.43.0' 'torch==2.15.0' 'transformers==5.26.0' \
  'accelerate==1.16.0' 'huggingface-hub==2.6.0' 'pillow==13.0.0'
```

After the installs, sync the environments to the exact G2 freezes. The
resolver can select newer transitive releases during the initial installs.

```sh
for provider in mflux diffusers; do
  python="build/venvs/$provider/bin/python"
  freeze="schemas/providers/$provider-g2.freeze.txt"
  "$uv" pip sync --only-binary :all: --python "$python" "$freeze"
  "$uv" pip check --python "$python"
  "$uv" pip freeze --python "$python" | diff -u "$freeze" -
done
```

The runner rechecks the live freeze, the interpreter and the MFLUX launcher
against G2. The generated launcher contains its interpreter path, so
recreating G2 in its original checkout location matters for the launcher hash.
[G2 provisioning](docs/validation/G2-providers.md#reproduction-and-evidence)

### Run the real Klein tier

Use the retained Hub snapshot from G2. It contains about 16 GB of verified
inference files. If provisioning is needed, use the authorized Klein-only
download command from G2 with the pinned revision and include filters.
The runner hashes the 18 files before timing, which can affect filesystem
cache state. Before **every real run**, confirm that there are no Siliconed
(`silicontrol`) jobs or other benchmark workloads running for other projects.
Start with the display awake. Every real Klein suite sets `keep_awake = true`.
The run worker holds temporary display and system idle-sleep assertions with
the same semantics as `/usr/bin/caffeinate -d -i`. The assertions end with the
worker and leave system settings intact. The activity screen still monitors
screen saver processes at block boundaries. Keep the reference workspace's cooperating lock
(`logs/gpu.lock`) configured. Prepare one compatible Engine executable pair
under `build/engines/baseline/` for the three-provider run and keep the complete
pinned snapshot available in the Hugging Face cache for Engine BF16. [G2 snapshot setup](docs/validation/G2-providers.md#model-pins-and-download-estimate)
[Engine preparation](#pair-two-resut-engine-builds)

From the repository root, copy the suites to `build/` with the snapshot
path filled in. The other relative paths keep the same meaning there. Set
`hub` to the actual cache location if it differs.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --release -p resut-bench
bench="$PWD/build/target/release/resut-bench"
revision=e7b7dc27f91deacad38e78976d1f2b499d76a294
hub="$HOME/.cache/huggingface/hub"
snapshot="$hub/models--black-forest-labs--FLUX.2-klein-4B/snapshots/$revision"
for suite in klein-4b-external klein-4b-practical; do
  sed "s|../build/klein-snapshot/$revision|$snapshot|g" \
    "suites/$suite.toml" > "build/$suite.toml"
  "$bench" validate --suite "build/$suite.toml"
done

export RESUT_BENCH_DATA_ROOT="$(mktemp -d "$PWD/build/klein-data.XXXXXX")"
(
  export PATH=/usr/bin:/bin
  if command -v resut || command -v resutd; then exit 1; fi
  RESUT_BENCH_REAL=1 "$bench" run --suite build/klein-4b-external.toml
) > build/klein-external-run.json
cat build/klein-external-run.json
RESUT_BENCH_REAL=1 "$bench" run --suite build/klein-4b-practical.toml \
  > build/klein-practical-run.json
cat build/klein-practical-run.json

for name in external practical; do
  run_id=$(jq -er .run_id "build/klein-$name-run.json")
  "$bench" runs show "$run_id" > "build/klein-$name-record.json"
  "$bench" report "$run_id" --format json > "build/klein-$name-report.json"
  "$bench" report "$run_id" --format html > "build/klein-$name-report.html"
  jq '{g2_comparison_context, g2_comparison}' "build/klein-$name-report.json"
done
```

Check both run statuses, the recorded schedules and host recovery. The G2
section in each report compares the external providers' wall time, maximum
RSS and physical footprint medians and ranges with G2. It gives median
percentage deltas using the G2 medians as denominators. Interpret changes
with the recorded host state, counterbalanced block order and the inclusion
of PNG decode in the timed interval. Engine resident phases have their own
measurement scope and no G2 counterpart. [Original G2 measurements](docs/validation/G2-providers.md#klein-results)

## Compare Z-Image Turbo builds

Use `suites/engine-z-image-builds.toml` for two prepared Engine builds, following
the [Klein build setup](#pair-two-resut-engine-builds). Configure the same
cooperating lock used by other GPU work (`$RESUT_GPU_LOCK`). The ABBA suite
uses the pinned G2 mug prompt, seed 42, 512 × 512 pixels, nine steps, BF16,
guidance 0.0 and the Engine's advertised Z-Image scheduler. Benchmark
admission requires the [adopted U3 host policy](docs/validation/M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3)
or stricter limits. Engine 0.6.x still reports nine configured steps and
runs eight denoiser evaluations. Comparisons use whole-job wall time and
memory for the same workload.

```sh
"$bench" validate --suite suites/engine-z-image-builds.toml
thresholds=suites/thresholds/engine-z-image.toml
```

In the confirmed reference reviewer session, use `run --suite` with that
suite and `--thresholds "$thresholds"`. Pass the same thresholds to
`compare --run` with the returned run ID. The proposed budgets cover
process-cold, model-cold and warm observations.
[Report and comparison contracts](docs/reports.md)

## Measure Qwen-Image-2.1-Turbo

The pinned model is for **research and evaluation use only** under the
[Qwen Research License Agreement](https://huggingface.co/Qwen/Qwen-Image-2.1-Turbo/blob/fc13ba1986fcb905854dc8de2f52eee395f49b5b/LICENSE).
Review the agreement and provision the snapshot before the run.

```sh
hf download Qwen/Qwen-Image-2.1-Turbo --revision fc13ba1986fcb905854dc8de2f52eee395f49b5b --exclude 'assets/*'
```

[Prepare the Engine build pairs and shared GPU lock](#pair-two-resut-engine-builds).
Use Engine 0.5.x through 0.7.x with compatible machine interfaces.
The suite runs ABBA at 640 × 640 with BF16 and eight fixed steps. Run the
real tier in the confirmed reference reviewer session.

```sh
suite=suites/engine-qwen-turbo-builds.toml
"$bench" validate --suite "$suite"
thresholds=suites/thresholds/engine-qwen-turbo.toml
export RESUT_BENCH_DATA_ROOT="$PWD/build/engine-qwen-turbo-data"
RESUT_BENCH_REAL=1 "$bench" run --suite "$suite" --thresholds "$thresholds"
"$bench" report "$run_id" --format html > build/qwen-turbo-report.html
"$bench" compare --run "$run_id" --baseline-instance baseline \
  --candidate-instance candidate --thresholds "$thresholds"
```

Set `run_id` to the ID returned by `run`. Each block measures daemon
startup, the first job and four follow-up jobs. Each generation includes
weight reads. Follow-up jobs save only model handle setup. Reports show
stage timing and memory by phase. The run took about six minutes on the
reference Mac. The frozen budgets allow 10% on job time, since identical
builds differed by up to 7% there. [Report
details](docs/reports.md#qwen-image-21-turbo)

## Compare Engine versions

When both selected Engine instances have run revision 6 or later,
comparisons show the Engine versions, effective optimizations, PNG
repeatability and descriptive channel differences. Use `--descriptive`
to compare recorded generation phases before choosing performance budgets.
Inspect the PNGs in the HTML report before recording the image result.
[Engine comparison contract](docs/reports.md#engine-comparisons-in-revision-2)

### Compare FLUX 3 Image Klein across Engine versions

Review the [FLUX Kommunity License v1.0](https://huggingface.co/black-forest-labs/flux-3-image-klein/blob/3b767ff9b5261d71645e2ec49d87d298d955238d/LICENSE.md)
and obtain access at the [publisher's gate](https://huggingface.co/black-forest-labs/flux-3-image-klein).
Use an authenticated Hugging Face client to download the complete pinned snapshot.

```sh
hf download black-forest-labs/flux-3-image-klein --revision 3b767ff9b5261d71645e2ec49d87d298d955238d
```

[Prepare the Engine build pairs and shared GPU lock](#pair-two-resut-engine-builds).
The suites accept Engine 0.4.x through 0.7.x. Place the baseline pair under
`build/engines/baseline/` and the candidate pair under
`build/engines/candidate/`. The 512 × 512 smoke suite runs one
follow-up per block. The 1024 × 1024 version suite runs two. Both use ABBA
order, 16 steps, the same prompt and seed, a 600-second generation deadline
and a 50% minimum free-memory screen.

```sh
suite=suites/engine-flux3-versions.toml
"$bench" validate --suite "$suite"
export RESUT_BENCH_DATA_ROOT="$PWD/build/engine-flux3-data"
RESUT_BENCH_REAL=1 "$bench" run --suite "$suite"
"$bench" report "$run_id" --format html > build/flux3-report.html
"$bench" compare --run "$run_id" --baseline-instance baseline \
  --candidate-instance candidate --descriptive
```

Set `run_id` to the ID returned by `run`. Run the real tier in the reference
reviewer session. Inspect the images in the HTML report. Use MLX peak only
between MLX builds. Engine 0.7.x uses MPSGraph and maps weights per job.
Comparisons with older builds omit daemon memory and MLX ratios. Arithmetic
may differ. The same limits apply. For a verdict, pass
`--thresholds suites/thresholds/engine-flux3.toml` to a new `run` and to
`compare` instead of `--descriptive`. The frozen budgets allow 10% on job
time and 5% on MLX peak.
[Comparison details](docs/reports.md#engine-comparisons-in-revision-2) ·
[Improvements by Engine version](docs/improvements.md)

## Z-Image recovery observation study

The five suites in `suites/m7/` record system swap, free memory and pressure
throughout each provider block and the bounded post-teardown recovery window.
They use the G2 pins and include provider-order variation, FLUX/Z-Image controls
and both standalone and alternating Engine daemon epochs. Study runs are
labelled **observation study: no timing baseline**. `compare` refuses them.
Use `study` across one or more run IDs, or `report RUN_ID --format json` for
a single run's host tables. `runs show RUN_ID` includes the full host series.

```sh
resut-bench study RUN_ID [RUN_ID ...]
resut-bench study --policy suites/m7/policy/z-image-replay.toml RUN_ID [RUN_ID ...]
```

The optional policy TOML declares the swap increase limit, free-memory floor
and recovery timeout for replay against the recorded samples. Unknown
outcomes stay visible when polling ended before a proposed threshold could
be evaluated. An interrupted study requires a fresh run to preserve the
meaning of provider order and carryover.
[Reference-Mac commands and method](docs/validation/M7-z-image-recovery.md) ·
[Z-Image adapter contracts](docs/adapters/z-image.md)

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

## Siliconed qualification

The M9 reviewer generated one valid Z-Image Turbo PNG with Siliconed 0.35
(734) on the reference Mac. The recommendation is no-go for a managed resident
adapter because the documented interface has no ownership-safe app teardown
and Siliconed shares its queue with Lamadu.
[Validation and reviewer command](docs/validation/M9-siliconed.md)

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
[Evidence bundle contract](docs/export.md)

## Measurement and host policy

On Engine builds that advertise the G7a fields, the runner holds a measurement
lease from daemon readiness through warmups and measured generations. The
run record captures lease acquisition and release. Older builds record
`unsupported` for the lease. Both paths check CLI and daemon digests before
and after the block. [Engine adapter contract](docs/adapters/engine.md)

`runs show` includes wall time in nanoseconds from provider spawn or request
to verified output, using the monotonic host clock. A phase that completes
after its deadline keeps `deadline_exceeded` and the actual elapsed time.
For a failed exchange, elapsed time ends when the exchange fails, before
forced teardown.

Run revision 7 records other CPU load over each trial's wall-time window,
as a percent of one logical CPU. The runner subtracts its own CPU time and
that of owned provider processes from system busy time. Kernel and driver
work for the benchmark's GPU jobs can count as other load because macOS
cannot attribute it separately. The optional `maximum_other_cpu_percent`
accepts 0–10,000. It excludes a trial from statistics and evidence selection
if the measured load exceeds the limit or the reading is unavailable.
The five Engine suites use 250%. Quiet FLUX.2 Klein and FLUX 3 trials at
512 × 512 peaked at 244%. In the loaded Klein check, about 240% had no
visible effect on image times. With 8 to 12 busy processes, readings of
about 840–1225% accompanied image times about 6–8% longer. The two external
Klein suites and observation studies only record the load. A run on a busy
Mac can finish with too few eligible trials for a comparison result.
Reports and comparisons show exclusion counts and the highest reading by
instance and phase.
[Calibration and live check](PLAN.md#m18--notice-other-cpu-load-during-timed-trials)
[Report and comparison contracts](docs/reports.md#other-cpu-load-in-revision-7)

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
keep_awake = false
recovery_timeout_ms = 5000
on_recovery_failure = "refuse"
# competing_process_names = ["name-checked-on-presence"]
# active_competing_process_names = ["name-checked-for-cpu-activity"]
active_competitor_min_cpu_percent = 10
active_competitor_window_ms = 250
# maximum_other_cpu_percent is optional
```

The runner records memory pressure, free memory, swap, thermal state and
matching process names before each block and after teardown. Swap growth
uses the stored run baseline, including on resume. The matcher uses exact
macOS process names and excludes identified processes from the owned tree.
The presence list catches processes such as an idle `resutd` that can hold
model memory. The activity list samples the change in each matching process's
CPU time and records its PID, name and percent of one logical CPU. A process
at or above the threshold triggers a violation. Real Klein suites use 10%
over 250 ms, which allows idle wallpaper helpers and catches sustained CPU
work. macOS exposes no public per-process GPU counter. CPU activity serves as
the proxy. A missing CPU sample is recorded as unavailable with its reason.
Both name lists default to empty. The integral threshold accepts 1–10,000%
and the window accepts 1–1,000 ms. Recovery retries reserve time for CPU
sampling within the configured recovery window. With `refuse`, a check that
still fails stops the run before the next block starts and returns
`host_refused` with exit code 7. A completed block keeps its result and
teardown evidence. If teardown follows the final block, the run completes
with the violation recorded. With `compromised`, the run can continue
while marking the affected block and its trials for exclusion.
Unavailable checks remain visible as gaps in screening. They do not
establish a pass or clear a violation during recovery.

With `keep_awake = true`, the worker acquires both IOKit assertions before
provider discovery. The baseline and each block boundary store
`power_assertions`, with the system-wide display assertion and the worker's
own display and idle-system assertions. Missing or unreadable assertions
refuse a new run at baseline with exit code 7. The record keeps the refusal
and the available observations. An interrupted run requires fresh assertions
on resume. A missing assertion at a block boundary enters the host recovery
policy. The check uses IOKit state and the screen saver activity screen
continues to provide an independent observation.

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
Evidence bundle fixtures and verification tests run with
`cargo test --locked -p resut-bench --lib evidence::tests`. The paired M4
stand-in test also exercises the export and verify CLI.
The Klein pure-tier checks run with
`cargo test --locked -p resut-bench --lib klein_tests`. They replay sanitized
outputs through stand-in processes and temporary data, snapshot and lock paths.
They cover both recorded schedules, external-provider pins, PNG decoding and
hashing, and numerical-equivalence refusal. The full dependency tree contains
no Engine crate.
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
- [Run schema](schemas/benchmark/v7/run.schema.json)
- [G2 validation report](docs/validation/G2-providers.md)
- [Repository workflow](AGENTS.md)

## License

MIT for original code. [LICENSE](LICENSE)
