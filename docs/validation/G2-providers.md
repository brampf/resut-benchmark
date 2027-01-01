# G2 — External provider feasibility

G2 met the comparison criterion with five accepted Klein 4B observations per
provider. Both providers also generated Z-Image Turbo smoke images. Independent
review is pending.

## Session chronology

The initial sandboxed run on the reference Mac mini could not see a Metal
device. Process enumeration and swap inspection were also denied. It ended
before weight provisioning. The candidate preserving that gate stop is
`a705dc07dc793c5da11f507e6c64eb8d163d83a3`.

On December 5–6, 2026 local time, the decision owner enabled an unsandboxed
continuation on the same native arm64 Mac mini with an Apple M5 Pro, 64 GB and
macOS 27.2.1 (26B131). Swift Metal saw the
16-core Apple GPU. MLX 0.32.5 and PyTorch 2.15.0 each ran a BF16 sum on the
GPU. Both MFLUX CLI help commands, both Diffusers pipeline imports, and the
Hugging Face CLI version probe succeeded. The before/after probe logs are
retained under `artifacts/g2/`.

Provisioning completed on the reference host. The host preflight deferred
generation while separate oracle processes were active. The harness keeps
provider trials out of these known periods of contention.

## Capability matrix

Documented capabilities come from public help, API signatures or vendor
documentation. Local observations are identified in the matrix and trial results.

| Provider | Identity and model availability | Precision | Lifecycle and output | Scheduler, RNG and initial noise |
|---|---|---|---|---|
| Siliconed | Installed 0.34 (567). The bundled helper lists Z-Image Turbo in its supported catalog and does not list FLUX.2 Klein 4B. Model readiness and license state were unverified. Querying the helper can launch the GUI and write to the user's application state, outside this run's authorized write scope. | Public docs describe Standard (publisher BF16 weights) and Compact (8-bit weights). Arithmetic also depends on the Neural Engine setting. The installed model variant is unknown. | Bundled `silicontrol` documents a resident GUI app, a single queue, JSON Lines with a final verdict, and blocking PNG export through `add --wait --out`. Documented automation after model provisioning and any interactive license acceptance. App connection was untested. | Explicit seed and steps, Euler default and a gated solver override. RNG implementation and noise-tensor injection are unverified. Documented image input is img2img. |
| MFLUX | Installed 0.24.0. Generated Klein 4B and Z-Image Turbo from the pinned snapshots. | CLI exposes quantization and compute-precision controls. Both runs reported BF16 and no quantization. | Per-invocation unattended CLI produced PNG and JSON metadata locally. The published Z-Image API also describes a caller-owned resident model. | Published generation options include seed and scheduler control. RNG parity is unverified. No initial-noise injection contract was identified in the two CLI interfaces. |
| Diffusers | Installed 0.43.0. `Flux2KleinPipeline` and `ZImagePipeline` imported locally. Generated Klein 4B and Z-Image Turbo locally on MPS. | Both runs reported BF16 for the text encoder, transformer and VAE. | Caller owns model lifetime. The reference wrapper produced PNG and JSON through a fresh process for each invocation. The API supports reuse of a loaded pipeline. | Both pipeline calls expose a generator, explicit sigmas and latents. Cross-provider RNG and effective scheduler parity are unverified. |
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
HF_HUB_DISABLE_IMPLICIT_TOKEN=1 HF_HUB_DISABLE_TELEMETRY=1 \
  HF_HUB_DISABLE_XET=1 HF_HUB_DOWNLOAD_TIMEOUT=60 \
  "$hf" download "$model" --revision "$revision" --cache-dir "$hub" --max-workers 4 \
    --include 'model_index.json' --include 'scheduler/*' --include 'text_encoder/*' \
    --include 'tokenizer/*' --include 'transformer/*' --include 'vae/*'
model=Tongyi-MAI/Z-Image-Turbo
revision=f332072aa78be7aecdf3ee76d5c247082da564a6
HF_HUB_DISABLE_IMPLICIT_TOKEN=1 HF_HUB_DISABLE_TELEMETRY=1 \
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
| MFLUX Klein entry point | `9682a0bfae58eb257d0c994c06023adb437779156c92e93fc56a2f0b0436c2b1` |
| MFLUX Z-Image entry point | `a78e4e3215643eeeb37c640e89fa3229faeb9d8f623a4626bf7caf1195e803ea` |
| Diffusers CPython 3.12.16 executable | `6520e7641f42d4a2922f3e3663f75a2049b38c5dc5d740a3e66ecbb2ebef13e7` |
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

The common workload uses the pinned distilled FLUX.2 Klein 4B
snapshot, one 512 × 512 PNG, four steps, seed 42, prompt “A blue ceramic mug on
a wooden table in morning light.” The two paths are MFLUX on MLX and Diffusers
on MPS. MFLUX uses its model's default arithmetic without a quantizer or
attention precision override. Diffusers requests BF16 and guidance 1.0, with
CPU torch RNG for initial sampling and MPS for inference. Both read the same
verified local snapshot. Seed equality does not align RNG or initial latents.

Both providers generated decodable 512 × 512 images in the Klein smoke. MFLUX
metadata reported four steps, guidance 1.0, BF16 and no quantization.
Diffusers reported BF16 for the text encoder, transformer and VAE on
`mps:0`. It recorded `FlowMatchEulerDiscreteScheduler` and timesteps approximately
`[1000.000, 958.085, 883.982, 717.497]`. MFLUX used its default scheduler and
did not export resolved timesteps. The §9.2 category is **practical
performance/quality**, using the same requested workload and publisher snapshot
with each provider's runtime defaults. Scheduler and RNG equivalence were not
established. No quality score or numerical-equivalence claim follows from the
duration or memory results.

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

# After the host is within the original recovery limit, run the remaining smoke.
"$reference" drafts/g2/run-workload.py z-image "$z_image" artifacts/g2/smoke-z-image-diffusers diffusers
```

## Klein results

Each provider had one excluded warmup and five accepted measured runs. No runs
failed or were excluded from the measured set. MFLUX ran first and Diffusers
second. The figures describe this provider order and single workload.

| Provider | Warmup (s) | Wall time median (min–max), s | Max RSS median (min–max), GiB | Peak footprint median (min–max), GiB |
|---|---:|---:|---:|---:|
| MFLUX | 5.56 | 5.29 (5.04–5.36) | 9.01 (9.01–9.08) | 11.11 (11.10–11.15) |
| Diffusers | 14.32 | 16.65 (15.99–20.16) | 0.68 (0.65–0.69) | 17.46 (17.46–17.47) |

Diffusers median wall time was 3.15× the MFLUX median. Diffusers' maximum RSS
was far below its reported peak footprint. Preserve the two counters as
distinct measurements. RSS alone cannot establish total memory use for an MPS
workload. With five observations per provider and one order, the comparison
gives observed ranges and no tail percentile or statistical-significance claim.

Host checks at every trial boundary found no matching competing processes or
reported thermal/performance warning. Displayed free memory was at least 33%.
Swap started at 3,886.81 MiB and ended at 3,502.81 MiB. The highest observed swap
at a trial boundary matched the baseline. Earlier, unrelated work had used
more swap while provisioning completed. The runner waited for those processes
to exit before collecting the smoke and comparison evidence.

Decoded RGB hashes matched across all five observations within each provider,
and differed between providers. MFLUX's PNG hashes differed even though its
decoded pixels were identical. Its PNG files include generation metadata.
Diffusers' PNG hashes were identical across its five measured observations.
Diffusers also emitted an ignored `force_upcast` configuration attribute warning,
retained in the logs.

- Machine-readable comparison summary (local file `artifacts/g2/klein-summary.json`)
- Klein output from MFLUX (local file `artifacts/g2/compare-klein/mflux-trial-1/image.png`)
- Klein output from Diffusers (local file `artifacts/g2/compare-klein/diffusers-trial-1/image.png`)

## Z-Image Turbo smoke

MFLUX generated and decoded a 512 × 512 PNG from the pinned Z-Image Turbo
snapshot in 30.69 seconds at eight steps. Its metadata reported BF16 with no
quantization, and macOS reported 17.44 GiB maximum RSS and 27.35 GiB peak
footprint. Swap increased from 3,502.81 to 4,942.00 MiB, a 1,439.19 MiB increase
at the post-run check. The harness therefore stopped before starting Diffusers
in the same block. The MFLUX image remains valid smoke evidence, and the host
recovery failure remains in the raw evidence.

- Z-Image Turbo output from MFLUX (local file `artifacts/g2/smoke-z-image/mflux-smoke/image.png`)

After recovery polling returned to 3,652.38 MiB swap, within 512 MiB of the
original baseline, Diffusers generated a decodable 512 × 512 Z-Image Turbo PNG
in 45.97 seconds with nine requested steps, guidance 0.0 and BF16 components on
MPS. Maximum RSS was 16.48 GiB and peak footprint was 24.17 GiB. Swap reached
4,196.44 MiB after exit, 544.06 MiB above the Diffusers smoke baseline. The
provider exited successfully and the image hash verified. The harness rejected
the post-run host state. These two smoke observations used different step counts
and each exceeded the recovery limit. No Z-Image timing or memory comparison
was accepted.

- Z-Image Turbo output from Diffusers (local file `artifacts/g2/smoke-z-image-diffusers/diffusers-smoke/image.png`)
- Local evidence manifest (local file `artifacts/g2/SHA256SUMS`)

## Recommendation

Proceed to independent G2 review with MFLUX and Diffusers as the demonstrated
per-invocation providers for Klein 4B. Use the pinned small Klein workload as
the first feasibility fixture. Keep Z-Image timing out of baseline decisions
until repeatable host recovery is established. Siliconed remains a candidate
for resident-provider qualification once its live model inventory and a
permitted generation path can be verified. Draw Things remains a later
capability candidate.

## Gate record

Moved verbatim from `PLAN.md` on 2026-12-07 (last full version at commit
`3377eaf`); only the heading level and relative links were adjusted. Scope,
authorization, candidate, checks and review wording are unchanged.

### G2 — External provider feasibility

- **Status:** done (Claude review 2026-12-06: approve, no blocking findings; merged to `main`)
- **Role:** Codex implementation session (black-box use only, no provider source
  reading) · **Branch:** `spike/g2`
- **Outcome:** a capability matrix of real installed providers and one honest comparison
  of two eligible providers on a common workload.
- **Candidates:** Siliconed (`/Applications/Siliconed.app`, installed), MFLUX (install with
  `uv` into `build/venvs/mflux`), Hugging Face Diffusers as the correctness reference
  (`build/venvs/diffusers`), Draw Things (`/Applications/Draw Things.app`, installed; later
  adapter, record capability only).
- **Setup authorized by the user:** installing `uv`, MFLUX, Diffusers and the Hugging Face
  CLI into project-local environments, and downloading the pinned
  `black-forest-labs/FLUX.2-klein-4B` and `Tongyi-MAI/Z-Image-Turbo` bundles into the
  user's normal Hugging Face cache. State the download size before downloading. No other
  installs, no system settings, no global config changes.
- **Do:** for each provider pin version/binary digest; discover supported models,
  precisions, lifecycle (per-invocation vs. resident server), scheduler/RNG control,
  initial-noise injection, machine-readable output, unattended operation; generate real
  images for both Resut models where supported; run one small controlled comparison
  (one warmup + five measured repetitions, sequential, one provider at a time, external
  wall time and process memory) between two eligible providers on a common model, with
  the comparison category from §9.2 of the requirements.
- **Deliver:** `docs/validation/G2-providers.md` (matrix, commands, versions, observed
  results, failures/unsupported, recommendation), scripts in `drafts/g2/`, raw results and
  images in `artifacts/g2/` with a manifest.
- **Acceptance:** at least two distinct providers measured on a common model, or a
  documented gate stop explaining why not; no invented compatibility; unsupported
  capabilities recorded as such.
- **Stop:** no Rust benchmark core yet; no reading of provider source code.

- **Gate finding:** [G2 provider validation](G2-providers.md).
  MFLUX and Diffusers completed five measured Klein 4B trials each on the
  reference Mac. Each provider also produced a valid Z-Image Turbo smoke image.
- **Candidate:** `fce52bce7a37a0247899c1e7e2f62979cdebcfe8`
- **Checks:** reference Mac real-provider tier (four smoke images, two Klein
  warmups and ten measured trials, with host boundary checks). Local evidence
  tier (pinned snapshots, PNG decode and hashes, 243 manifest entries, shell and
  Python syntax checks, and Git whitespace checks).
- **Limits:** one provider order and one measured workload. Z-Image exceeded
  the post-run swap limit for both providers. Siliconed and Draw Things
  generation remain unverified.
- **Next action:** Claude reviews the candidate against G2 acceptance and the
  decision owner decides whether to approve starting the headless runner.
- **Review:** candidate `fce52bc` (+ status commit `f44b3a9`). Reviewer verified all 243
  entries of `artifacts/g2/SHA256SUMS`, matched the summary JSON to the report, and
  inspected the Klein and Z-Image output images (valid, on-prompt). Acceptance met: MFLUX
  and Diffusers measured on the pinned Klein 4B workload (practical-performance category).
  Follow-ups for the benchmark core (not blocking the spike):
  1. BEN-008 needs counterbalanced provider order across rounds; G2 used one order.
  2. Report RSS and peak footprint as distinct metrics everywhere (Diffusers RSS 0.68 GiB
     vs. footprint 17.5 GiB on MPS).
  3. Z-Image runs exceeded the swap-recovery screen; establish repeatable recovery before
     any Z-Image timing baseline.
  4. Siliconed generation is unverified (querying its helper writes app state); qualify it
     as a resident provider with explicit authorization later. Draw Things untouched.
  5. Incidental MFLUX traceback lines were seen in the sandboxed run; keep adapters strictly
     interface-based.
