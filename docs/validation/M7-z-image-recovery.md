# M7 — Z-Image Turbo swap recovery observation study

**Status** · Tooling ready for review. Reference-Mac runs and observations
await direct user confirmation in the reviewer session.

G2's single MFLUX smoke run reached 17.44 GiB RSS and 27.35 GiB peak physical
footprint, with swap up 1,439.19 MiB after exit. Diffusers left swap up
544.06 MiB after its separate smoke run. Both exceeded the 512 MiB G2 screen.
These were separate smoke observations. [G2 evidence](G2-providers.md#z-image-turbo-smoke)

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
window, plus preflight and teardown. Reference measurements will establish
actual elapsed time.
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

Run this section on the reference Mac only after direct user confirmation.
Use the retained M6 Engine pair at `build/engines/baseline/{resut,resutd}`,
the U5 store, the pinned G2/M6 venvs, and both retained Hub snapshots.
Keep the display awake and confirm there are no other GPU workloads or
Siliconed jobs. Preserve pin refusals. Use the existing M6 setup record for
any needed repair after the decision owner authorizes it.
[Setup and installed pins](../../README.md#recreate-the-g2-klein-environments)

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

Preserve the five resolved suites, run records, exit statuses, stderr and
study tables, and retain the data root for policy replay. Record the candidate
and Engine commit, host identity, refused conditions and any deviations.
A later analysis can pass a TOML file containing
`maximum_swap_increase_bytes`, `minimum_free_memory_percent`, and
`recovery_timeout_ms` to `resut-bench study --policy FILE RUN_ID...`.
Use the recorded predecessor, round and model sequence to document any
order restrictions. The tables expose how many blocks support each policy
and which observations are censored by the original polling horizon.

## Observations

Pending reviewer records. Fill in the run IDs, completed block counts,
admission or teardown failures, sample coverage and the per-condition
tables from `study`. Evaluate Z-only, model switches and predecessor effects
from the actual ordering. Record any unavailable host counters.

## Proposed Z-Image host policy for U3

| Policy decision | Evidence and proposal |
| --- | --- |
| Swap increase tolerance | Pending recorded evidence |
| Recovery window | Pending recorded evidence |
| Minimum free-memory percentage | Pending recorded evidence |
| Block-order or epoch constraints | Pending recorded evidence |
| Engine recommendation | Pending recorded evidence |
| MFLUX recommendation | Pending recorded evidence |
| Diffusers recommendation | Pending recorded evidence |

Record the supporting run IDs and exact replay policy file and command
with the findings. After independent review of the real runs and analysis,
M7 moves to `needs-user` for the decision owner's U3 policy freeze.
