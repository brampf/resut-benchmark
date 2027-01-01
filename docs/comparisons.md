# Run real comparisons

[Documentation](README.md) · [Build and run](running.md) · [Method](method.md) · [Results so far](improvements.md)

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
[Engine adapter](adapters/engine.md)

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --release -p resut-bench
bench="$CARGO_TARGET_DIR/release/resut-bench"
"$bench" validate --suite suites/engine-klein-builds.toml
RESUT_BENCH_DATA_ROOT="$PWD/build/engine-klein-data" RESUT_BENCH_REAL=1 \
  "$bench" run --suite suites/engine-klein-builds.toml
RESUT_BENCH_DATA_ROOT="$PWD/build/engine-klein-data" "$bench" runs show "$run_id"
```

Set `run_id` to the ID returned by `run` before using `runs show`. Check `providers[].admission_failure`
and `schedule` in the record. A run can succeed with one build if the other does not support
the job. For a pair, confirm the order is baseline, candidate, candidate, baseline. Each block records
daemon startup, first generation and resident generations. CLI memory,
sampled daemon memory and Engine allocator observations are separate fields.
The runner pins both executables and holds the cooperating lock through
teardown and recovery. [Engine adapter contract](adapters/engine.md)

## Compare Klein 4B across providers

The external suite runs MFLUX, Diffusers, Diffusers, MFLUX. The three-program suite adds
the Engine. Each program goes first, second and third once over three rounds. The Engine
measures service startup and its first picture separately. Each program then has one warm-up
that does not count and five timed pictures per block. All use the same Klein 4B model,
512 × 512 pixels, four steps, seed 42, guidance 1.0 and the mug prompt. Programs may generate
different starting noise or take different steps to turn it into a picture.
[Adapter contracts](adapters/klein.md)

### Recreate the G2 Klein environments

**G2** is our first trial of both programs, on 5 and 6 December 2026. Its exact versions are pinned, so that
results stay comparable.

Start at the root of the checkout. G2 used the arm64 macOS wheel for uv 0.13.13,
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
[G2 provisioning](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/G2-providers.md#reproduction-and-evidence)

### Run the real Klein tier

Use the retained Hub snapshot from G2. It contains about 16 GB of verified
inference files. If you do not have them, use the download command of that trial
with the pinned revision and filters.
The runner hashes the 18 files before timing, which can affect filesystem
cache state. Before **every real run**, confirm that no other
program is using the GPU.
Start with the display awake. Every real Klein suite sets `keep_awake = true`.
The run worker holds temporary display and system idle-sleep assertions with
the same semantics as `/usr/bin/caffeinate -d -i`. The assertions end with the
worker and leave system settings intact. The activity screen still monitors
screen saver processes at block boundaries. Only programs that lock the same file take turns.
Set `RESUT_GPU_LOCK` to the full path of that file for the copy step below. The runner reads
`cooperating_lock` from the suite and ignores the environment variable. Prepare one compatible Engine executable pair
under `build/engines/baseline/` for the three-provider run and keep the complete
pinned snapshot available in the Hugging Face cache for Engine BF16. [G2 snapshot setup](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/G2-providers.md#model-pins-and-download-estimate)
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
  sed -e "s|../build/klein-snapshot/$revision|$snapshot|g" \
      -e "s|^cooperating_lock = .*|cooperating_lock = \"${RESUT_GPU_LOCK:?Set the shared lock path}\"|" \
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

These examples produce reports only. You cannot add limits to a candidate after the run.
`--descriptive` requires two Engine instances. Comparing an Engine phase with a fresh MFLUX
start requires stored 8-bit runs.

Check both run statuses, the recorded schedules and host recovery. The G2
section in each report compares the external providers' wall time, maximum
RSS and physical footprint medians and ranges with G2. It gives median
percentage deltas using the G2 medians as denominators. Interpret changes
with the recorded host state, counterbalanced block order and the inclusion
of PNG decode in the timed interval. Engine resident phases have their own
measurement scope and no G2 counterpart. [Original G2 measurements](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/G2-providers.md#klein-results)

## Compare Z-Image Turbo builds

Use `suites/engine-z-image-builds.toml` for two prepared Engine builds, following
the [Klein build setup](#pair-two-resut-engine-builds). Configure the same
cooperating lock used by other GPU work (`$RESUT_GPU_LOCK`). The ABBA suite
uses the pinned G2 mug prompt, seed 42, 512 × 512 pixels, nine steps, BF16,
guidance 0.0 and the Engine's advertised Z-Image scheduler. Benchmark
admission requires the [Z-Image host rules](adr/0002-measurement-design.md#keeping-it-clean)
or stricter limits. Engine 0.6.x still reports nine configured steps and
runs eight denoiser evaluations. Comparisons use whole-job wall time and
memory for the same workload.

```sh
"$bench" validate --suite suites/engine-z-image-builds.toml
thresholds=suites/thresholds/engine-z-image.toml
```

Then use `run --suite` with that
suite and `--thresholds "$thresholds"`. Pass the same thresholds to
`compare --run` with the returned run ID. The proposed budgets cover
process-cold, model-cold and warm observations.
[Report and comparison contracts](reports.md)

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
details](reports.md#qwen-image-21-turbo-and-flux-3-image-klein)

## Compare Engine versions

When both selected Engine instances have run revision 6 or later,
comparisons show the Engine versions, effective optimizations, PNG
repeatability and descriptive channel differences. Use `--descriptive`
to compare recorded generation phases before choosing performance budgets.
Inspect the PNGs in the HTML report before recording the image result.
[Engine comparison contract](reports.md#engine-comparisons-in-revision-2)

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
Comparisons with older builds omit daemon memory and MLX ratios. For a verdict, pass
`--thresholds suites/thresholds/engine-flux3.toml` to a new `run` and to
`compare` instead of `--descriptive`. Both job phases allow 10% for time and 5% for peak
MLX memory. Swift Engine 0.7 cannot supply that memory figure. With these limits the overall
verdict is `inconclusive` unless another metric gives `regressed`. Check the time results separately.
[Comparison details](reports.md#engine-comparisons-in-revision-2) ·
[Improvements by Engine version](improvements.md)

## Z-Image recovery observation study

The folder `suites/m7/` holds five suites for the Z-Image recovery study. They track swap, free memory and pressure
throughout each provider block and the bounded post-teardown recovery window.
They use the same versions as the first trial (G2). They vary the program order, compare FLUX
with Z-Image and run the Engine with one model or switch models within a session. Study runs are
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
[Original study](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/M7-z-image-recovery.md) ·
[Z-Image adapter contracts](adapters/z-image.md)

## Siliconed

There is no adapter for Siliconed. It drew a correct test image, but offers no safe way to quit it or to keep its
queue for a measurement. [Findings](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/M9-siliconed.md)
