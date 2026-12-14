# MFLUX and Diffusers Klein adapters

Both adapters use fresh processes for generation, including warmups. Each
launch includes model load, inference and process exit. The runner owns the
process group, retains stderr as a diagnostic artifact, verifies termination,
decodes the PNG and imports the verified bytes by SHA-256. It measures elapsed
monotonic time through decode. The child's maximum RSS and lifetime peak
physical footprint are recorded independently with the M3 collectors.
Engine residency and allocator observations remain described by the Engine
adapter. [Engine contract](engine.md)

## Provisioning and pin checks

The suite explicitly configures the executable, `settings.entry_point` and
`settings.snapshot`. MFLUX also configures `settings.python`. Relative paths are
resolved from the suite file. The snapshot's directory name is the pinned
Klein revision. Admission verifies every filename, length and content hash in
the checked-in G2 inventory before any generation or Engine probe. It reads
each distinct configured snapshot once per run or resume. It accepts the Hub
cache's snapshot symlinks. Non-LFS files use the Git blob SHA-1 recorded by the
Hub, including the blob header. LFS files use SHA-256 over the file bytes.
[Inventory](../../schemas/providers/klein-4b-g2-inventory.json)

Discovery and block boundaries verify SHA-256 for the venv interpreter, the
Benchmark entry point, and the MFLUX launcher where applicable. The Benchmark
entry point is pinned to the bytes built into the runner. The Python standard
library enumerates installed distribution metadata inside the pinned,
isolated interpreter, then emits sorted `name==version` lines with normalized
distribution names. The runner compares that live output's SHA-256 with G2's
freeze and verifies the provider version explicitly. This verifies versions
and paths covered by the pins. It does not hash every installed Python module.
A changed teardown pin invalidates the block. Resume rechecks the installation
and snapshot under the same pins. [Setup](../../README.md#recreate-the-g2-klein-environments)

Both adapters use a local snapshot with `HF_HUB_OFFLINE=1`,
`TRANSFORMERS_OFFLINE=1`, `HF_HUB_DISABLE_TELEMETRY=1`, and
`HF_HUB_DISABLE_IMPLICIT_TOKEN=1`. The process gets a cleared inherited
environment, a system command path and scratch-local temporary and cache
directories. Diffusers also uses `local_files_only=True` and disables MPS
fallback. The runner does not provision environments or models.

## MFLUX 0.24.0

For a pinned `u8` workload the adapter also passes `--quantize 8`. It
requires numeric `quantize = 8` and BF16 compute precision in the metadata.
The reported fields are preserved in the trial, and missing or different
settings fail the trial. MFLUX quantizes more components than Engine's
denoiser-only mode. The comparison labels identify this difference in scope.
M12 consulted the published CLI documentation on
2026-12-14. [MFLUX quantization documentation](https://github.com/mflux-community/mflux/blob/main/src/mflux/models/common/README.md#quantization) · [MFLUX 0.24.0](https://pypi.org/project/mflux/0.24.0/)

The pinned venv interpreter executes the provider's published
`mflux-generate-flux2` launcher with the local `--model` path,
`--base-model flux2-klein-4b`, prompt, dimensions, steps, seed, `--metadata` and
an explicit `--output` PNG path. G2's defaults yielded guidance 1.0, BF16 and
no quantization. The adapter verifies the sidecar `image.metadata.json` for
model path, provider version, prompt, seed, dimensions, steps, guidance,
precision and quantization. Other sidecar fields can be present. CLI stdout
and stderr have no settings semantics. The qualified CLI exports the seed and
uses its default scheduler. It exposes neither resolved timesteps or RNG
identity nor a documented initial-noise injection route for this workload.
[Sources observed December 5–6, 2026](../validation/G2-providers.md#capability-matrix)

## Diffusers 0.43.0 result revision 1

The Benchmark-owned entry point loads `Flux2KleinPipeline` in BF16 from the
snapshot, moves it to MPS, and requests one PNG with guidance 1.0 and a seeded
CPU Torch generator. It synchronizes MPS before saving the image. One JSON
object on stdout declares the generation result. Additional stdout documents
or fields are rejected. Provider messages sent through Python's stdout are
redirected to stderr during inference. A successful process must also leave
the requested PNG at the configured scratch output path.
[Entry point](../../adapters/python/klein.py)
[API observed December 5–6, 2026](../validation/G2-providers.md#capability-matrix)

| Required fields | Type and meaning |
| --- | --- |
| `result_revision`, `diffusers_version` | Integer `1` and installed version string `0.43.0` |
| `pipeline`, `device`, `snapshot_revision` | Strings identifying the pipeline, MPS device and local snapshot revision |
| `prompt`, `seed`, `width`, `height` | Prompt string, integer seed and decoded image dimensions |
| `requested_steps`, `guidance_scale` | Integer requested step count and numeric guidance |
| `scheduler`, `rng` | Scheduler class and `torch.Generator(cpu)` strings |
| `timesteps`, `sigmas` | Numeric arrays from the resolved schedule, with one timestep per step and one extra terminal sigma |
| `component_dtypes` | String map for `text_encoder`, `transformer` and `vae` |

The pipeline API accepts custom sigmas and latents. This baseline uses its
snapshot scheduler and generator-produced initial noise. MFLUX and Diffusers
can request the same seed while using different RNG paths. Neither scheduler
nor RNG equivalence has been established across providers. Klein suites with
these adapters must use `practical_performance`. Numerical-equivalence
requests are refused before generation (AT-11). Trial settings retain
provider-specific evidence beneath `reported`, along with any mismatch
against requested settings. [G2 observations](../validation/G2-providers.md#workload-and-measurement-protocol)
