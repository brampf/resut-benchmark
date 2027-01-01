# M7 — Z-Image Turbo swap recovery observation study

**Status** · Reference study complete. The decision owner adopted the proposed
Z-Image host policy under U3 on 2026-12-08.

On 2026-12-08, the reviewer ran the five suites after direct user confirmation
on the reference Mac (M5 Pro, 64 GB, macOS 27.2.1).
The Benchmark release build was `43efe3d`. Engine reported commit
`a08c410bf636529ecba313d2d1e8c87a97876235` and scheduler `z_image_euler`.

## Conditions

All suites use one 512 × 512 image per invocation or job, the same G2 mug
prompt, seed 42, and BF16 weights. Z-Image uses publisher revision
`f332072aa78be7aecdf3ee76d5c247082da564a6`. FLUX is the existing Klein 4B
control at its G2 revision with four steps. The external adapters start a new
process for every image. Engine blocks each start one daemon with private
roots and finish with verified shutdown.

| Suite | Conditions and block order | Estimated GPU-active workload |
| --- | --- | ---: |
| `01-z-image-provider-order` | Three Z-Image blocks per provider. Engine/MFLUX/Diffusers cyclic Latin square. | 8 min |
| `02-mflux-model-order` | Four Z-Image and four Klein blocks. Z/K, K/Z, Z/K, K/Z. | 5 min |
| `03-diffusers-model-order` | Four Z-Image and four Klein blocks. Z/K, K/Z, Z/K, K/Z. | 6 min |
| `04-engine-z-image-epochs` | Three Z-only daemon epochs. First generation is model-cold, then one warm generation. | 4 min |
| `05-engine-model-switch-epochs` | Six daemon epochs with four jobs each. Z/K/Z/K and K/Z/K/Z start orders each repeat three times. | 16 min |

The cross-provider suite also runs one model-cold and one warm Z-Image
generation in each Engine block. Each mixed Engine epoch checks residency
via `model list --json` before every request. It records process-cold once,
model-cold on the first job for each model, and warm or model reload on
revisits, based on the reported residency. The mixed external suites vary
order across fresh processes. Adjacent blocks can use the same model at
round boundaries as in ABBA. Position is counterbalanced. Carryover is
visible in the ordered records and is not fully balanced.

The 39-minute GPU workload estimate is a planning allowance based on G2
smoke durations for the external providers and allowance for unmeasured
Engine Z-Image loads and model switches. These are estimates. Budget up to
102 minutes of additional wall time if all 34 blocks wait the full recovery
window, plus preflight and teardown.
[Provider settings and BEN-007 differences](../adapters/z-image.md)

## Host method

- Capture a run baseline before preflight with the display awake and both
  idle-sleep assertions held. Retain the M6 `resutd` presence check and the
  250 ms activity screen for `WallpaperAerialsExtension`, screen savers,
  Siliconed, and its worker. Retain the cooperating GPU lock for each whole run.
- Keep the before-block and after-teardown host checks. A host sampling
  thread records system swap used, free-memory percentage and pressure from
  before provider work through verified cleanup, targeting one second
  between samples. Store both wall timestamps and monotonic offsets. Sampled
  peaks can miss short spikes. The preflight inventory reads can affect the
  filesystem cache and the run-baseline delta.
- At teardown, take an immediate memory sample and retain the subsequent
  polling series. Compute the first observed time within 512 MiB above the
  run baseline with at least 15% free memory. Record a 180-second expiration
  if that condition stays unmet. The one-second target avoids high-frequency
  polling through a multi-minute window. The window is long enough to look
  for delayed reclamation relative to the 5-second Klein screen, and bounds
  waiting if swap persists. The existing screen criteria provide a common
  observation lens on the G2 excursions. These settings are study parameters
  pending U3.
- Retain violations even when the study continues through swap, free-memory,
  or pressure failures. Competing work, a thermal warning, missing verified
  power assertions, or unverified provider cleanup can still stop generation.
  A failed or unsupported provider can yield fewer than three completed
  observations. Keep its failure details and raw evidence.
- `runs show` exposes the full series. `study` and the JSON report show host
  tables without timing statistics, timing verdicts or provider memory
  baselines. Repeatability is descriptive. Three completed clean-control
  blocks with the same measured outcome are required for a repeated result.
  Unobserved replay outcomes remain unknown when the original run stopped
  polling sooner than a proposed policy requires.

## Reference reviewer commands

The reviewer ran the following sequence on the reference Mac after direct user
confirmation. The retained inputs were the M6 Engine pair at
`build/engines/baseline/{resut,resutd}`, the U5 store, the pinned G2/M6 venvs,
and both retained Hub snapshots. The
resolved suite copies, summaries, stderr, status codes, store and study
tables are in `build/m7-review.zOsCrT`, the ignored build directory created by
`mktemp` below. The separate 30-second monitor is in
`build/m7-host-monitor.log`, also ignored.
[Setup and installed pins](../comparisons.md#recreate-the-g2-klein-environments)

From the repository root, run the following in a POSIX shell. The commands
bind the two retained snapshot paths into immutable run inputs and retain
per-suite exit codes even when a run refuses.

```sh
set -eu
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --release -p resut-bench
bench="$CARGO_TARGET_DIR/release/resut-bench"
m7="$(mktemp -d "$PWD/build/m7-review.XXXXXX")"
export RESUT_BENCH_DATA_ROOT="$m7/data"
export HF_HUB_OFFLINE=1 TRANSFORMERS_OFFLINE=1

hub="$HOME/.cache/huggingface/hub"
zrev=f332072aa78be7aecdf3ee76d5c247082da564a6
krev=e7b7dc27f91deacad38e78976d1f2b499d76a294
z="$hub/models--Tongyi-MAI--Z-Image-Turbo/snapshots/$zrev"
k="$hub/models--black-forest-labs--FLUX.2-klein-4B/snapshots/$krev"
test -x build/engines/baseline/resut
test -x build/engines/baseline/resutd
test -d "$z"
test -d "$k"
command -v jq >/dev/null

for suite in \
  01-z-image-provider-order \
  02-mflux-model-order \
  03-diffusers-model-order \
  04-engine-z-image-epochs \
  05-engine-model-switch-epochs
do
  sed -e "s|../../build/z-image-snapshot/$zrev|$z|g" \
      -e "s|../../build/klein-snapshot/$krev|$k|g" \
      "suites/m7/$suite.toml" > "$m7/$suite.toml"
  "$bench" validate --suite "$m7/$suite.toml" > "$m7/$suite.schedule.json"
done

for suite in \
  01-z-image-provider-order \
  02-mflux-model-order \
  03-diffusers-model-order \
  04-engine-z-image-epochs \
  05-engine-model-switch-epochs
do
  status=0
  RESUT_BENCH_REAL=1 "$bench" run --suite "$m7/$suite.toml" \
    > "$m7/$suite.summary.json" 2> "$m7/$suite.stderr" || status=$?
  printf '%s\n' "$status" > "$m7/$suite.exit"
  id="$(jq -r '.run_id // empty' "$m7/$suite.summary.json")"
  if test -n "$id"; then
    "$bench" runs show "$id" > "$m7/$suite.record.json"
  fi
  if test -f "$RESUT_BENCH_DATA_ROOT/pending-provider.json"; then
    printf '%s\n' 'Provider cleanup is unverified. Preserve the run and stop.' >&2
    break
  fi
  case "$status" in
    4|130|143) break ;;
  esac
done
"$bench" runs list > "$m7/runs.json"
run_ids="$(jq -r '.runs[].run_id' "$m7/runs.json")"
set --
for id in $run_ids; do
  "$bench" runs show "$id" > "$m7/$id.record.json"
  set -- "$@" "$id"
done
if test "$#" -gt 0; then
  "$bench" study "$@" > "$m7/study.json"
fi
printf '%s\n' "$m7"
```

## Recorded observations

All five suites returned exit 0 with status `complete`. The table counts
process-cold startup trials in the Engine totals. Together the records contain
34 completed blocks and 70 successful trials, of which 58 generated images.

| Suite | Run ID | Completed blocks | Successful trials |
| --- | --- | ---: | --- |
| 01 Provider order | `7ed975871cd379803f18d3f2bbb017ae` | 9 | Engine 9, MFLUX 3, Diffusers 3 |
| 02 MFLUX model order | `468a0d09b061d5fc4828cb35a6dbf213` | 8 | Z-Image 4, Klein 4 |
| 03 Diffusers model order | `7e4ce170b8126f1819b2447ea76cf2a1` | 8 | Z-Image 4, Klein 4 |
| 04 Engine Z-only epochs | `4200f33644090fe0665e7ca39144b8ee` | 3 | Engine 9 |
| 05 Engine model-switch epochs | `92b729f702234ad39cc044588481fa78` | 6 | Engine 30 |

Ranges below are across each condition's individual block measurements.
Z denotes Z-Image Turbo and K denotes Klein 4B. Swap deltas are in bytes
and the post-teardown delta is relative to each run's baseline.

| Suite | Provider and condition | Recovered | Peak swap growth | Post-teardown swap delta | Minimum free memory | Maximum pressure | Recovery time |
| --- | --- | ---: | ---: | ---: | ---: | --- | ---: |
| 01 | Engine Z-only, varied provider order | 3/3 | 0 | 0 | 61–67% | Normal | 3–4 ms |
| 01 | MFLUX Z, varied provider order | 3/3 | 0 | 0 | 50–52% | Normal | 3–4 ms |
| 01 | Diffusers Z, varied provider order | 3/3 | 0 | 0 | 59–60% | Normal | 3 ms |
| 02 | MFLUX Z, alternating model blocks | 4/4 | 0 | 0 | 50–51% | Normal | 3 ms |
| 02 | MFLUX K, alternating model blocks | 4/4 | 0 | 0 | 72–76% | Normal | 3–4 ms |
| 03 | Diffusers Z, alternating model blocks | 4/4 | 0 | 0 | 53–58% | Normal | 2–6 ms |
| 03 | Diffusers K, alternating model blocks | 4/4 | 0 | 0 | 61–63% | Normal | 3–4 ms |
| 04 | Engine Z-only epochs | 3/3 | 0 | 0 | 58–69% | Normal | 4 ms |
| 05 | Engine Z/K/Z/K in one daemon | 3/3 | 0 | 0 | 59–70% | Normal | 4–5 ms |
| 05 | Engine K/Z/K/Z in one daemon | 3/3 | 0 | 0 | 60–63% | Normal | 4–5 ms |

All ten conditions reached `repeated_recovery`. The 916 in-block samples
(6–56 per block) showed no swap growth. Every block qualified at its first
post-teardown memory sample, 2–6 ms after verified teardown. These offsets
measure the first qualifying observation. Each block also retained the
full boundary check as a second sample. The 32 monitor readings at roughly
30-second intervals all show 897.25 MiB swap used, consistent with the
940,834,816 B recorded baseline in every run. Exact run baselines were
88–90% free, with 88% in suite 02.

The reviewer described G2's host state as roughly 33–38% free, with
existing swap during the provisioning session. The G2 smoke report gives
3,502.81 MiB at MFLUX's start and 3,652.38 MiB at Diffusers' start, then
increases of 1,439.19 MiB and 544.06 MiB respectively. M7 began with more
free memory and less existing swap, and observed zero growth. The records
establish a host-state difference. The effect of Hub download activity on
the Z-Image smoke observations remains unverified.
[G2 smoke evidence](G2-providers.md#z-image-turbo-smoke)

### Coverage limits

- All five runs used one lightly loaded host state. There is no preloaded-host
  condition, and the proposed 55% admission boundary was not exercised near
  that threshold. The one-second sampling cadence can miss shorter peaks.
- IOKit reported `IOPMGetThermalWarningLevel returned 0xe00002f0` on all
  baselines and block boundaries. The thermal state is unavailable.
- The process-name census was partial, including `proc_name(59849):
  Operation not permitted` at several baselines. Empty visible matches
  cannot establish the absence of a competitor. N1 now records such a
  result as estimated with its empty match list and reason. A partial list
  with a visible match still triggers the screen. The historical records
  preserve their original unavailable observations.
- The 250 ms activity screen is a CPU proxy for competing GPU work.
  With the light host and observed orders, the data support recovery across
  all tested orders. Carryover at higher load remains unobserved.

### Evidence manifest

SHA-256 of the original suite-named records and study output, relative to
the repository root. The implementation replay used a copy of the store.

```text
eb743280ac6239b1196515033acad5978ccec1d5715723417ded7b1f931d0b0c  build/m7-review.zOsCrT/01-z-image-provider-order.record.json
9d682bd6cd14cd3debed13d7f731aa32eeee70cc1a13c52a536d05271d7d97d0  build/m7-review.zOsCrT/02-mflux-model-order.record.json
750e0fbb0502b726c007e40140511b18c952cc54a26b65c8ca25fe6668294236  build/m7-review.zOsCrT/03-diffusers-model-order.record.json
d057252d8b5045614af1eb38b047313f3c457860b7f8eabd0a5ff5fa49645b3a  build/m7-review.zOsCrT/04-engine-z-image-epochs.record.json
66d63e254cd984a59734f4a32dc41066eca56806c7b62482ba80f62c3fe056a3  build/m7-review.zOsCrT/05-engine-model-switch-epochs.record.json
17e520f346ca84fda23e5add1605452e4de42452843e76976635a3b1697994c9  build/m7-review.zOsCrT/study.json
```

## Proposed Z-Image host policy for U3

Use **55% free memory at admission and at the recovery boundary**. In the
largest observed drawdown, MFLUX fell from 90% before the block to 50% in
block 9 of run `7ed975871cd379803f18d3f2bbb017ae`. Adding the measured
40 percentage points to the 15% study floor gives a 55% boundary threshold.
Requiring the same floor at recovery restores that headroom ahead of the
next block. This calculation assumes a comparable drawdown at lower
admission levels. The current evidence cannot establish that assumption.

Retain the **512 MiB** cap on swap growth over the run baseline. The M7
runs exercised zero growth, so they cannot establish a larger tolerance.
Use a **30-second** bounded window as an operational limit. Every recorded
block qualified in milliseconds, and the data contain no delayed recovery
from which to estimate a timeout. Keep normal memory pressure and refuse
after failed recovery. Keep the existing activity screen, power assertions
and cooperating GPU lock. Require no reported thermal warning, with
unavailable thermal readings explicitly visible as an evidence gap. Add
no provider-order or daemon-epoch restriction under this proposed policy.
Keep the counterbalanced scheduling rule.

| Provider | Recommendation |
| --- | --- |
| Engine | Apply the common gate to standalone daemon epochs and alternating Z/K epochs. Z-only recovered in 6/6 blocks, and both alternating directions recovered in 3/3 epochs each. |
| MFLUX | Apply the common gate and retain the activity screen. All 7 Z blocks recovered, and MFLUX supplied the largest observed free-memory drawdown and lowest sampled free memory. |
| Diffusers | Apply the common gate to the independent invocations. All 7 Z blocks recovered, including four in the mixed-model order. |

### Example and replay

The [M11 Engine suite](../../suites/engine-z-image-builds.toml) uses the
adopted settings below. Configure its cooperating lock to match
`$RESUT_GPU_LOCK`. The study suites retain their original observation
parameters. The benchmark validator also permits a higher free-memory
floor, lower swap cap, shorter recovery deadline, lower CPU threshold
and additional process names. It retains the 250 ms activity window
because changing the averaging window changes sensitivity to bursts.

```toml
[host_policy]
minimum_free_memory_percent = 55
maximum_swap_increase_bytes = 536870912
recovery_timeout_ms = 30000
on_recovery_failure = "refuse"
require_no_thermal_warning = true
keep_awake = true
competing_process_names = ["resutd"]
active_competing_process_names = [
    "WallpaperAerialsExtension", "ScreenSaverEngine", "legacyScreenSaver",
    "Siliconed", "silicore-worker",
]
active_competitor_min_cpu_percent = 10
active_competitor_window_ms = 250
```

The proposed recovery replay passed **34/34 blocks** in **2–6 ms**, with
zero unknown or excluded outcomes. All 34 admissions passed the proposed
memory and swap thresholds, observed normal pressure, verified the three
power readings and contained no recorded control violation. The first
post-teardown memory sample showed 80–91% free and the full post-teardown
check showed 88–90% free. The replay evaluates the recorded controls and
cannot resolve unavailable thermal or process information.

From the repository root, copy the stored study data for replay and check
the original admission snapshots against the same settings. The command
reads only saved observations and artifacts.

```sh
set -eu
evidence="$PWD/build/m7-review.zOsCrT"
out="$(mktemp -d "$PWD/build/m7-u3-replay.XXXXXX")"
cargo build --locked -p resut-bench
cp -R "$evidence/data" "$out/data"
set --
for id in $(jq -r '.runs[].run_id' "$evidence/runs.json"); do
  set -- "$@" "$id"
done
RESUT_BENCH_DATA_ROOT="$out/data" build/target/debug/resut-bench study \
  --policy suites/m7/policy/z-image-replay.toml "$@" > "$out/replay.json"
jq -e '[.tables[].blocks[]] | length == 34 and all(.[];
  .replay.recovered == true and (.boundary_control_violation | not))' "$out/replay.json"
jq '[.tables[].blocks[].replay.time_to_recovery_ms] | {min: min, max: max}' "$out/replay.json"
jq -es '
  [.[] as $r | $r.block_results[] | .host_before[] |
    {free: .initial.free_memory.observation.value,
     swap_delta: (.initial.swap_used.observation.value - $r.host_baseline.swap_used.observation.value),
     pressure: .initial.pressure.observation.value,
     awake: ([.initial.power_assertions[].value] | all),
     violations: .violations}]
  | length == 34 and all(.[]; .free >= 55 and .swap_delta <= 536870912 and
                               .pressure == "normal" and .awake and .violations == [])
' "$evidence"/0*.record.json
```

The G8a Z-Image study run `ecf8259560938fb32114fff5e9a8d60a` supplies
four additional blocks for replay with the same policy file. Both studies
remain observation records.
