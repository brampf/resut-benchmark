# G2 — External provider feasibility

## Session chronology

The initial sandboxed run on the reference Mac mini could not see a Metal
device. Process enumeration and swap inspection were also denied. It ended
before weight provisioning. The candidate preserving that gate stop is
`a705dc07dc793c5da11f507e6c64eb8d163d83a3`.

The decision owner enabled an unsandboxed continuation on the same Apple M5
Pro, 64 GB, native arm64 host with macOS 27.2.1 (26B131). Swift Metal saw the
16-core Apple GPU. MLX 0.32.5 and PyTorch 2.15.0 each ran a BF16 sum on the
GPU. Both MFLUX CLI help commands, both Diffusers pipeline imports, and the
Hugging Face CLI version probe succeeded. The before/after probe logs are
retained under `artifacts/g2/`.

Provisioning completed on the reference host. The host preflight deferred
generation while separate oracle processes were active. The harness keeps
provider trials out of these known periods of contention.

## Capability matrix

“Documented” indicates a vendor claim or a surface exposed by public help or
API signatures. Generation and effective settings remain unverified.

| Provider | Identity and model availability | Precision | Lifecycle and output | Scheduler, RNG and initial noise |
|---|---|---|---|---|
| Siliconed | Installed 0.34 (567). The bundled helper lists Z-Image Turbo in its supported catalog and does not list FLUX.2 Klein 4B. Model readiness and license state were unverified. Querying the helper can launch the GUI and write to the user's application state, outside this run's authorized write scope. | Public docs describe Standard (publisher BF16 weights) and Compact (8-bit weights). Arithmetic also depends on the Neural Engine setting. The installed model variant is unknown. | Bundled `silicontrol` documents a resident GUI app, a single queue, JSON Lines with a final verdict, and blocking PNG export through `add --wait --out`. Documented automation after model provisioning and any interactive license acceptance. App connection was untested. | Explicit seed and steps, Euler default and a gated solver override. RNG implementation and noise-tensor injection are unverified. Documented image input is img2img. |
| MFLUX | Installed 0.24.0. Published interfaces describe both `flux2-klein-4b` and Z-Image Turbo. Both local commands exposed help in the unsandboxed session. | Published CLI docs describe quantization and compute-precision controls. Effective settings were not exercised. | Documented per-invocation generation, image output and metadata. The published Z-Image interface also documents a caller-owned resident Python model. Runtime automation unverified. | Published generation options include seed and scheduler control. RNG parity is unverified. No initial-noise injection contract was identified in the two CLI interfaces. |
| Diffusers | Installed 0.43.0. `Flux2KleinPipeline` and `ZImagePipeline` imported locally. MPS was available in the unsandboxed session. | Public pipeline loading accepts requested dtype. The proposed reference uses BF16 on MPS. Effective component arithmetic was not measured. | Caller owns model lifetime and can use one process or reuse the loaded pipeline. The image result is structured in Python. A benchmark wrapper would own PNG and JSON output. | Both pipeline calls expose a generator, explicit sigmas and latents. Cross-provider RNG and effective scheduler parity are unverified. |
| Draw Things | Installed 26.1123.0 (261123.0), universal executable. The vendor release announcement describes both models. Local model availability was not checked. | Vendor offers multiple weight variants. Installed precision and effective arithmetic are unknown. | Vendor documents a separately distributed CLI/gRPC server. The installed app was identified from its bundle. No separate CLI was installed or connection attempted. Capability only for G2. | Scheduler/RNG controls, initial-noise injection and machine-readable output were not assessed for this installed app. |

The provider documentation describes these interfaces. [Siliconed 0.34 release](https://github.com/gwenn-ha-dev/Siliconed/releases/tag/v0.34),
[Siliconed engine documentation at the tagged revision](https://github.com/gwenn-ha-dev/Siliconed/blob/9570379d2924803dc10d0b9a1c28832d7260a669/docs/ENGINE.md),
[MFLUX 0.24.0](https://pypi.org/project/mflux/0.24.0/),
[MFLUX common options](https://github.com/mflux-community/mflux/blob/8a7fd0a486635f670ef90e02efe1c051ed3f133c/src/mflux/models/common/README.md),
[MFLUX Z-Image runtime and CLI](https://github.com/mflux-community/mflux/blob/8a7fd0a486635f670ef90e02efe1c051ed3f133c/src/mflux/models/z_image/README.md),
[Diffusers FLUX.2](https://huggingface.co/docs/diffusers/en/api/pipelines/flux2),
[Diffusers Z-Image](https://huggingface.co/docs/diffusers/api/pipelines/z_image),
[Draw Things model availability](https://releases.drawthings.ai/p/introducing-lightning-draft-interactive)
and [Draw Things CLI distribution](https://releases.drawthings.ai/p/draw-things-cli-local-media-generation).

## Model pins and download estimate

Hugging Face Hub public API metadata was fetched with `?blobs=true`. These
are remote file inventory sizes, before cache reuse or protocol overhead.
Both repos advertised Apache-2.0 and were ungated.

| Model | Revision | Inference snapshot subset | Entire repo |
|---|---|---:|---:|
| [FLUX.2 Klein 4B](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B/tree/e7b7dc27f91deacad38e78976d1f2b499d76a294) | `e7b7dc27f91deacad38e78976d1f2b499d76a294` | 15,980,131,745 B | 23,740,007,447 B |
| [Z-Image Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo/tree/f332072aa78be7aecdf3ee76d5c247082da564a6) | `f332072aa78be7aecdf3ee76d5c247082da564a6` | 32,848,305,533 B | 32,899,667,397 B |
| Total | | 48,828,437,278 B | 56,639,674,844 B |

The subset includes `model_index.json` and the scheduler, text encoder,
tokenizer, transformer and VAE directories. The full FLUX repo also contains a
separate single-file checkpoint. Verify each loader's requirements before choosing
the snapshot filters. Hub inventories and local verification records are
in `artifacts/g2/`.

Both snapshots were later verified from their standard Hub cache paths. All
18 Klein inference files and all 19 Z-Image inference files matched the pinned
sizes and content digests. The cache reused files completed by separate work
on the same host. The G2-owned transfers were stopped once
each complete snapshot had passed verification. Transfer timing is excluded
from provider observations.

Provisioning uses the local Hub CLI and the user's normal Hub cache. The
pinned revision and includes are explicit. The first Klein attempt used
default Xet. A second attempt set `HF_XET_FIXED_DOWNLOAD_CONCURRENCY=24`.
The Klein retry used standard HTTP with `HF_HUB_DISABLE_XET=1` after extended
cache lock waits and low transfer activity. No shared lock or partial download
was removed. Z-Image uses default Xet. The transfer logs are retained.
[Hugging Face Xet transfer settings](https://huggingface.co/docs/hub/xet/using-xet-storage).

```sh
hf=build/venvs/diffusers/bin/hf
hub="$HOME/.cache/huggingface/hub"
model=black-forest-labs/FLUX.2-klein-4B
revision=e7b7dc27f91deacad38e78976d1f2b499d76a294
HF_HUB_DISABLE_IMPLICIT_TOKEN=1 HF_HUB_DISABLE_XET=1 HF_HUB_DOWNLOAD_TIMEOUT=60 \
  "$hf" download "$model" --revision "$revision" --cache-dir "$hub" --max-workers 4 \
    --include 'model_index.json' --include 'scheduler/*' --include 'text_encoder/*' \
    --include 'tokenizer/*' --include 'transformer/*' --include 'vae/*'
model=Tongyi-MAI/Z-Image-Turbo
revision=f332072aa78be7aecdf3ee76d5c247082da564a6
HF_HUB_DISABLE_IMPLICIT_TOKEN=1 \
  "$hf" download "$model" --revision "$revision" --cache-dir "$hub" --max-workers 4 \
    --include 'model_index.json' --include 'scheduler/*' --include 'text_encoder/*' \
    --include 'tokenizer/*' --include 'transformer/*' --include 'vae/*'
```

## Reproduction and evidence

Run from the primary checkout, with project-local environments in `build/venvs`
and a fresh output directory for each probe. The host script captures an exit
code for each probe, including individual restrictions. The process name filter
returns 1 when no candidate process names match. The provider script
queries bundled help and installed public interfaces without loading weights.

```sh
drafts/g2/probe-macos.sh artifacts/g2/host-recheck build/g2/swift-cache
drafts/g2/probe-providers.sh artifacts/g2/providers-recheck build/venvs
```

Setup used a project-local uv 0.13.13 executable extracted from the SHA-256
verified [PyPI arm64 wheel](https://pypi.org/project/uv/0.13.13/). The managed
CPython 3.12.16 runtime is a dependency of the project-local provider environments.
uv's cache and interpreter installation directory were both under `build/g2/`.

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

The initial Diffusers install request used Hub 1.16.4 and failed dependency
resolution. Diffusers 0.43.0 requires Hub 1.32 or newer and below 3.0. The
retry used 2.6.0. Concurrent environment setup then hit uv's shared Torch cache
lock timeout. The commands above are ordered so that MFLUX setup finishes before
Diffusers setup starts. The sequential retry completed. Both environments
passed `uv pip check`. The two freeze files retain the exact installed versions,
including the separate Hub 1.33.0 dependency in the MFLUX environment and the
Hub CLI at 2.6.0 in the Diffusers environment.

Application bundle metadata and executable hashes establish installed identity.
The Siliconed helper's public help establishes its documented interface.

| Binary | SHA-256 |
|---|---|
| Siliconed | `cef569439facc091f572722b1c9b575ccc469f63dcb6f8a571965e71095c22a9` |
| silicontrol | `4184646bb1bc685eef21f7c2311c5c280d7806a4ec59aaaa1ebc77828845ef1f` |
| Draw Things | `d8cf1ce57af0f02b179ef5eb562a131611bd5a61fe8d6b76a4ad943ae03010c9` |
| MFLUX 0.24.0 published wheel | `682368f04a1b2b0871144a8d57b7f7866e84dd0fd2bc3a765d1d57918e21237e` |
| Diffusers 0.43.0 published wheel | `8afb8ff1b09d693854de0412d8bdc94fc9e6e4efefb2386c616f64a4dc9ac6` |

The wheel hashes are publisher metadata. Local executable hashes and runtime
versions belong to the probe evidence. The raw local bundle has a SHA-256 manifest
under `artifacts/g2/`. Files there are excluded from Git.

The shell syntax checks (`bash -n`), host and provider probes, and environment
dependency checks ran on the reference Mac. The scripts save individual command
statuses. Consult `host-unsandboxed/exit-codes.tsv` and
`providers-unsandboxed/exit-codes.tsv` for the continuation. The sandboxed MFLUX
tracebacks included incidental import lines. The report relies on the failure
message and public interfaces.

## Workload and measurement protocol

The candidate common workload is the pinned distilled FLUX.2 Klein 4B
snapshot, one 512 × 512 PNG, four steps, seed 42, prompt “A blue ceramic mug on
a wooden table in morning light.” The two paths are MFLUX on MLX and Diffusers
on MPS. MFLUX uses its model's default arithmetic without a quantizer or
attention precision override. Diffusers requests BF16 and guidance 1.0, with
CPU torch RNG for initial sampling and MPS for inference. Both read the same
verified local snapshot. Seed equality does not align RNG or initial latents.

The protocol uses one excluded warmup followed by five observations per
provider, in provider blocks. All six invocations per provider start a fresh
process. OS filesystem-cache state is uncontrolled. The harness records the
monotonic duration through provider exit and PNG creation, then independently
decodes the PNG and verifies its dimensions and content hash. It collects the
macOS `/usr/bin/time -lp` maximum RSS and peak footprint independently in bytes.
There is no polling sampler and no calibration of collector overhead. These
process resource counters do not measure device-only memory.

A cooperating lock prevents overlapping harness runs. The harness records
matching process names, memory free percentage, swap and thermal notifications
around every trial. The run is exploratory and uses a 15% free-memory display
floor, a 512 MiB maximum swap increase over the run baseline and no reported
thermal or performance throttling. These are screening and recovery criteria
for G2, with no change to G3's authority to freeze tolerances. Process-name
screening and macOS thermal notifications have limited coverage.

For Z-Image Turbo smoke runs, MFLUX requests eight steps and Diffusers requests
nine with guidance 0.0. These are separate generation checks. No Z-Image
performance comparison is specified.

```sh
reference=build/venvs/diffusers/bin/python
hub="$HOME/.cache/huggingface/hub"
klein="$hub/models--black-forest-labs--FLUX.2-klein-4B/snapshots/e7b7dc27f91deacad38e78976d1f2b499d76a294"
z_image="$hub/models--Tongyi-MAI--Z-Image-Turbo/snapshots/f332072aa78be7aecdf3ee76d5c247082da564a6"

"$reference" drafts/g2/check-snapshot.py artifacts/g2/FLUX.2-klein-4B.metadata.json "$klein"
"$reference" drafts/g2/check-snapshot.py artifacts/g2/Z-Image-Turbo.metadata.json "$z_image"
"$reference" drafts/g2/run-workload.py klein "$klein" artifacts/g2/smoke-klein mflux diffusers
"$reference" drafts/g2/run-workload.py klein "$klein" artifacts/g2/compare-klein mflux diffusers --compare
"$reference" drafts/g2/run-workload.py z-image "$z_image" artifacts/g2/smoke-z-image mflux diffusers
```
