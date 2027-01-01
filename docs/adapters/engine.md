# Resut Engine adapter

The adapter supports Engine 0.1.x through 0.7.x with discovery revision 1,
CLI machine revision 1 (inclusive range 1–1), and revision 1 requests,
results and IPC reply documents. The pinned Qwen Turbo workload requires
Engine 0.5.x through 0.7.x. The pinned FLUX 3 workload requires Engine 0.4.x
through 0.7.x. The published revision 1 schemas match the Engine 0.6.0
candidate and are copied into
[`schemas/engine/v1/`](../../schemas/engine/v1/). The
[source revision](../../schemas/engine/v1/SOURCE_COMMIT) and
[SHA-256 manifest](../../schemas/engine/v1/SHA256SUMS) cover its provenance.
The loader validates Engine documents with an independent, offline
Draft 2020-12 validator and requires unique JSON members.

## Published interface inputs

The original adapter inputs were accessed 2026-12-07. Engine README describes the
two-binary layout, private data and runtime overrides, the model-store
override, generation and managed PNG paths. Engine ADR 0001 specifies exit
codes and machine stdout. ADRs 0002 and 0004 specify path and revision
handling. ADR 0006 and `schemas/README.md` describe schema and fixture
validation. ADRs 0009, 0011, 0012 and 0015 and the G5c/G6c validation results
describe the store, daemon lifetime, residency and allocator scopes.
The [session record](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-07--m4-implementation)
lists the exact permitted inputs.
The 2026-12-08 G7a refresh uses the Engine README, schema README and ADRs 0007
and 0008. [M10 session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-08--m10-implementation)
The 2026-12-14 M12 changes use the Engine README's 8-bit conversion and
generation section and three published revision 1 schemas.
[M12 session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-14--m12-implementation)
M13 uses the v0.4.0 README, changelog, schemas and ADR 0031 for Hugging Face
cache selection, precedence and per-precision inventory.
[M13 session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-29--m13-implementation)
M15 uses the v0.5.0 README, changelog, release notes, schemas and ADR 0035
for BF16-only serving and retired private inventory.
[M15 session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-29--m15-implementation)
M19 checks the Engine 0.6.0 candidate README, changelog, schemas and P8
validation. [M19 session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-30--m19-implementation)

## Workload admission and teardown

New trials use BF16. The runner refuses suites requesting u8 before
provider discovery. 8-bit comparisons require stored runs.
[Historical reports](../reports.md#8-bit-and-cross-precision-comparisons)

- Each suite instance specifies an executable named `resut` and its sibling
  `settings.daemon` named `resutd`. The suite also
  specifies the workload profile and the cooperating lock path.
  FLUX.2 Klein and Z-Image specify guidance. Qwen Turbo and FLUX 3 omit it.
  Relative Engine and lock paths resolve from the original suite
  directory. Omit `settings.model_store` for BF16 on Engine 0.3 or later.
  Each probe and measured block starts with an empty private store and
  uses `HF_HUB_CACHE`, `HF_HOME/hub` or `~/.cache/huggingface/hub`, in that
  order. The Engine verifies complete pinned snapshots and can write
  verification receipts or private clones in scratch. The adapter sets
  both offline environment flags and issues no download commands.
- With `settings.model_store`, the Engine uses the selected conversion for
  generation and the Benchmark supplies an empty private Hub directory to
  prevent a cache fallback. The setting is required for Engine builds older
  than 0.3. Engine 0.5.x and 0.6.x list old private u8 and u4 versions as
  `optimized` rows in state `error` with source `engine_store`. These
  versions cannot serve generation. A ready BF16 row can serve alongside
  them. For a store with only retired versions, supply the pinned BF16
  conversion in the configured store or use the pinned Hugging Face snapshot
  and omit `settings.model_store`.
- Before the measured schedule, `--version --json` reads each configured
  CLI's build identity. The runner starts a short-lived probe daemon in
  private scratch and reads its negotiated `capabilities --json`. It validates
  the revision, model revision, task, profile, precision, scheduler, geometry,
  steps and guidance, then stops the probe and verifies termination.
  Probes submit zero generation jobs and contribute zero trials. A probe
  whose termination cannot be verified refuses the run as `compromised`.
  An incompatible revision returns `incompatible_version` with exit 3 before
  any measured block or job. An unsupported workload is recorded in the
  provider's `admission_failure` and its slots are omitted from the measured
  schedule. The remaining slots keep their planned round and position.
- For a cache-backed run or resume, the first admission probe starts with a
  fresh data root and lets the Engine verify the cache. After the probe stops,
  the Benchmark copies its `model-verification` directory into the otherwise
  fresh private data roots of later cache probes and measured blocks. Later
  probes can add receipts for additional pins. The Benchmark copies only
  regular files and directories, with private modes, and tolerates a missing
  receipt directory. The directory name is an observed Engine 0.3/0.4 layout
  detail. Live Engine 0.5.0 runs reused the receipts as well. The Benchmark
  writes these copies only to its own scratch roots.
- The Engine checks each receipt against the pin, paths and file identities
  and rehashes on a miss. A stale copy can cost time without weakening
  verification. Cache probe capabilities and preflight each allow at least
  120 seconds. Measured phases and explicit-store probes use their suite
  deadlines. The measured CLI commands expose no documented rehash signal,
  so a cache miss during a block can affect timing and host observations
  without a distinct rehash marker in the report.
- Build labels include the
  reported commit, dirty state, variant, version, profile and features, and
  both measured SHA-256 digests. Dirty builds carry a
  `dirty, not reproducible` label. Engine 0.7.x also pins a SHA-256 inventory of
  relative paths and file contents in the four `Resut_Resut` bundles
  (Metal, Models, Engine and Contracts). Matching daemon and resource digests require
  `aa_control = true`.
  All pins are rechecked before and after each
  block. A mismatch invalidates the run and changed pins refuse resume.
- Each probe and each measured block gets a unique private scratch
  directory outside the Benchmark store, with its own
  `RESUT_DATA_ROOT` and `RESUT_RUNTIME_ROOT`.
- `start --json` measures process-cold startup through ready status.
  On cache-capable builds, `model list --json` must show a ready row for
  the requested precision and profile in the unmeasured probe. Before each
  generate for Klein or Z-Image, that row must be available for the first
  load or resident for a warm trial. The adapter checks the reported source against the configured
  source. Legacy replies use model-level residency and the isolated explicit
  store. Run evidence and reports record the source of each admitted Engine
  instance without adding a path.
  `generate --request FILE --json` blocks until a terminal result. The
  model-cold trial includes first model load. The runner records the job
  ID and the full reported effective settings. For BF16, effective precision uses
  the shared `weights` value when every reported component agrees. Mixed
  or empty lists are retained as the effective value and produce a mismatch
  against a requested precision label. Dimensions and steps compare as
  mathematical integers. Prompt is retained as immutable requested input
  because the result does not echo it.
- Successful trials match the result descriptor against
  `artifact inspect ID --json`. The runner reads the managed PNG below
  the private object's directory, verifies its byte count, SHA-256 and
  IHDR dimensions, and imports the verified bytes. The cap for one store
  object is 20 MiB and the default total remains 256 MiB. Engine refusals
  are stored using stable codes. `resource_refused` is a failed trial,
  `unsupported_*` is unsupported, and `incompatible_version` is a
  compatibility failure. A refused generate is never resubmitted.
- `stop --json` precedes process verification and any process-group
  signals. The runner verifies the observed launcher tree and checks for
  new processes at the pinned daemon executable. Signals target only
  observed, identity-checked members of the owned process group. A
  surviving escaped daemon or an unverified stop compromises the block.
  CLI stderr is retained for diagnosis and never used to interpret a result.

## Qwen-Image-2.1-Turbo

The Engine-only benchmark workload pins `Qwen/Qwen-Image-2.1-Turbo` at
`fc13ba1986fcb905854dc8de2f52eee395f49b5b`, BF16, `reference`,
`qwen_image_euler`, and eight steps. Prompt and seed are suite inputs, and
the live capabilities bound width, height, dimension multiples and image
area. The request omits guidance. The raw effective settings retain the
Engine's reported value. Zero matches the guidance-free request. A nonzero
value fails the settings check. The precision label requires BF16 stored
weights for `text_encoder`, `denoiser`, `scheduler` and `vae`. The
optional `pixels` post-processing entry is omitted from this label check.
Unknown, duplicate or missing required components fail the settings check.

The inventory must report `available` before the first job and
`resident` before each follow-up. For this workload those states describe
the verified model handle. Follow-up jobs reuse the handle and tokenizer.
Each job reads its stage weights. When present, `model_cache_hit` must be a
measured count of 0 on the first job and 1 on follow-up jobs. A conflicting
count fails the trial and the recorded observation remains available for
diagnosis. The stage called `model_load` in the first result measures handle
setup. Stage timings retain that original label in raw evidence.

These semantics use Engine v0.5.0 ADRs 0036 and 0037, the P7 validation and
release notes, and two captured jobs.
[Session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-29--m16-implementation)

## FLUX 3 Image Klein

The Engine-only benchmark workload pins `black-forest-labs/flux-3-image-klein`
at `3b767ff9b5261d71645e2ec49d87d298d955238d`, BF16, `reference`,
`flux3_flow_map` and exactly 16 steps. Omit guidance. The raw settings retain
the reported zero. The BF16 label requires BF16 stored text encoder and
denoiser weights and FP32 scheduler, VAE and pixels entries. The raw
precision list preserves the reported arithmetic and accumulator types.
The live capabilities bound each side to 256–2560 in multiples of 16 and
the area to 4,194,304 pixels on the observed releases.

The first-job and follow-up handle checks are the same as for Turbo. Each
job reads weights per stage. Engine 0.4.x maps file pages. Engine 0.5.x
and 0.6.x read directly into buffers and can report
`accelerated_fp32_products: true` in effective optimizations. Process RSS
and physical footprint use different accounting across these versions.
Use MLX peak only between MLX builds. Engine 0.7.x reports
`apple_metal_mpsgraph` and can use `split_bf16_products` above 2,088,960
pixels or `accelerated_fp32_products` below. Arithmetic may differ. Apply
the same limits. The runner records the reported flags.
The reports retain the process observations.
[Setup and suites](../comparisons.md#compare-flux-3-image-klein-across-engine-versions) ·
[Session inputs](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md#2026-12-30--m17-implementation)

## Z-Image Turbo schedule

The pinned suite requests nine steps. Engine 0.6 skips the terminal
zero-length step and reports eight evaluations in progress and timings.
The terminal result still reports nine effective steps. The adapter
requests the terminal JSON result and compares the effective schedule.
Whole-job wall time includes the evaluations that ran. Benchmark stage
metrics are reserved for the staged Qwen Turbo and FLUX 3 workloads.

## Measurements and interruption

After the process-cold start, the runner recognizes G7a from the
`measurement_lease` member of the daemon status or an
`admissible_max_square` member in live capabilities. These optional fields
also allow older replies to validate. If neither field is present, the
block records `unsupported` and uses the existing binary pins.

On a detected build, the runner starts
`resut measurement lock HOLDER --ttl-seconds 3600 --json` on the block's
private runtime endpoint. It validates the grant against the pinned daemon
and the requested holder, then runs generation through separate connections.
The acquisition is outside the trial timing. Run revision 5 and later record the
holder and its acquisition and expiry timestamps. A refusal fails the
block before generation. The holder is checked around each generation and
at teardown. An early exit or expiry compromises the block. The runner
terminates and reaps the holder before stopping the daemon, including during
error and signal cleanup. If the worker itself is forcibly killed, the
published TTL bounds the Engine lease.

For generation, the host monotonic interval starts at the generate CLI
spawn and ends after the separate `artifact inspect` CLI invocation and
local PNG verification. Inventory checks precede this interval. The generate CLI
lifetime RSS and footprint are recorded as `cli_memory`. The daemon's
`memory` field uses M3's sampled peaks, including the sample count and target
interval. The block records any available daemon lifetime footprint.
Process-cold `memory` covers the start CLI. macOS wait4 lifetime RSS is
unavailable for a daemon outside the Benchmark's direct children.

The block records `daemon_identification` as `tree` when the start CLI's
observed process tree contains the pinned daemon. If the tree missed it,
the runner uses `census` when exactly one PID and start-time identity at
the pinned executable path is new since the pre-start census. That
identity is used only for read-only sampling and lifetime footprint
collection. A census with zero or multiple new identities leaves both
daemon measurements unavailable with the count as the reason. Termination
still uses `resut stop`, owned-tree verification and a final census.

For FLUX.2 Klein and Z-Image, the `engine` measurement list retains allocator observations, including
`mlx_peak_bytes`, `mlx_model_load_peak_bytes`, end-of-job active and cached
bytes, and the admission estimate when supplied. Each carries source
`engine_result`, scope, and the reported Engine source, stage and observation.
Estimates retain their reported reason and method. The OS counters cover
process memory, while the allocator reports its own tracked allocations.
Turbo and FLUX 3 also retain `stage_duration_ns` with its Engine source and stage
and records a reported `model_cache_hit` count. End-of-job
`mlx_active_bytes` includes measured zero. The first job's zero
`mlx_model_load_peak_bytes` pertains to handle setup, and the admission
estimate is a conservative budget charge. The projection for these two models omits both
from its memory evidence.
[Turbo report metrics](../reports.md#qwen-image-21-turbo-and-flux-3-image-klein)

The worker syncs a pending provider record to the Benchmark data root before
each probe or block starts. It clears this record only after verified cleanup.
A worker SIGKILL can leave a provider running. The next `run` or `resume` in
that data root reports `compromised` (exit 4). If a measured block was active,
the runner marks it compromised and excludes it from statistics. The pending record
and its scratch path remain available for diagnosis and documented provider
shutdown. After independently establishing termination, the operator can
archive `pending-provider.json` while the data root is idle and start a
fresh run. Keep the compromised run as evidence. This fallback requires
no signalling from recovered PID data.

The [pure tests](../../crates/runner/tests/m4_engine.rs) drive temporary
stand-in executables using the vendored fixtures. The real tier is reserved
for the reviewer after the decision owner confirms.
