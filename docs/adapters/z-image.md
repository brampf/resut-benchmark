# Z-Image Turbo adapters

The M12 benchmark suites add Engine and MFLUX 8-bit modes with the pinned
Z-Image Turbo workload and U3 host policy. The runner continues to request
nine steps from Engine and eight from MFLUX. MFLUX's 8-bit mode quantizes a
broader set of components than Engine's denoiser-only mode.
The [comparison documentation](../reports.md#8-bit-and-cross-precision-comparisons)
links both suites.

The M7 suites pin publisher revision
`f332072aa78be7aecdf3ee76d5c247082da564a6`, 512 × 512, seed 42 and the G2
mug prompt. All three paths keep BF16 and use their supported default
scheduling paths. Settings describe recovery workloads. Timing and memory
baseline reports are gated until U3.

| Provider | Requested settings and BEN-007 differences |
| --- | --- |
| MFLUX 0.24.0 | Eight steps as in G2. Guidance is unset and exported as null. Requested scheduler is provider default. Metadata exports the seed and omits the resolved scheduler, timesteps and RNG identity. |
| Diffusers 0.43.0 | Nine steps, guidance 0.0, `ZImagePipeline` on MPS with the pinned snapshot's `FlowMatchEulerDiscreteScheduler`. A CPU Torch generator initializes noise. Timesteps, sigmas and component dtypes appear in the benchmark-owned revision 2 result. |
| Resut Engine | Nine steps, explicit guidance 0.0 and the `reference` profile, if accepted by public capabilities. The probe checks the publisher ID for the `z-image-turbo` model and resolves the sole advertised scheduler for its pinned revision. The chosen scheduler is retained in the identity and generation records. RNG and scheduler parity across providers is unverified. |

MFLUX uses `mflux-generate-z-image-turbo --model SNAPSHOT --base-model
z-image-turbo --metadata`. The adapter verifies its launcher SHA-256
`a78e4e3215643eeeb37c640e89fa3229faeb9d8f623a4626bf7caf1195e803ea` and uses
the M6 Python interpreter and freeze. Diffusers uses
`adapters/python/z_image.py`, SHA-256
`badc687e9b9b5d90ac322b3316de76d4fae8858a28e267754fa415f3cbc39ba3`, with its
M6 interpreter and freeze. Revision 2 JSON follows the Klein field layout,
with `pipeline = "ZImagePipeline"` and the Z-Image snapshot revision.
Both paths use offline variables, per-invocation scratch, PNG decoding and
preflight/teardown entry point and venv checks, as in Klein.

The external preflight verifies the 19 G2 inventory entries for the exact
snapshot path and revision. It uses Git blob IDs for regular Hub files and
SHA-256 for the weight blobs. No Hub client runs to provision a model. Engine
uses the U5 converted store and its normal public capabilities, model
residency and artifact checks. Those checks use Engine's published model
revision and format, separate from the publisher snapshot's file hashes.

Interface inputs were the G2 report and captured public MFLUX CLI help and
Diffusers pipeline signature (G2 2026-12-05/06, consulted 2026-12-08), the
Benchmark-owned M6 adapter, and the vendored Engine schemas.
[External adapter lifecycle](klein.md) · [Engine adapter](engine.md) ·
[G2 smoke](../validation/G2-providers.md#z-image-turbo-smoke) ·
[M7 provenance](../provenance/sessions.md#2026-12-08--m7-implementation)
