# M9 Siliconed resident-provider qualification

**Recommendation — no-go for a managed resident-provider adapter with the
current interface.** Siliconed generated and exported one valid Z-Image Turbo
PNG. The app and worker stayed resident, and the documented interface provides
neither ownership of the shared queue nor a way to stop the app and verify its
termination. [Milestone and U4 decision](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/PLAN.md#m9--siliconed-resident-provider-qualification-conditional)

## Scope and reviewer command

Claude approved probe candidate `9b3f083` without blocking findings and ran it
unsandboxed on 2026-12-08 on the reference Mac17,16 (M5 Pro, 64 GiB, macOS
27.2.1 build 26B131). The reviewer received direct confirmation that Lamadu
was idle and then authorization to generate once with app-state writes in the
reported `~/Library/Application Support/Siliconed` folder. This is the U4
meaning of Siliconed's own container for this attempt. The survey found no
Siliconed sandbox-container entry under `~/Library/Containers`. The user had
already accepted the model license. The trial involved no installation, model
download, license acceptance or settings change by the agents.

From the repository root, the reviewer used the following invocation with a
fresh evidence directory. Any repeat requires direct confirmation and a quiet
Lamadu window.

```sh
RESUT_BENCH_REAL=1 /bin/sh drafts/m9/probe-siliconed.sh "artifacts/m9/reference-$(date -u +%Y%m%dT%H%M%SZ)"
```

This run chose `artifacts/m9/reference-20261208T080410Z`. The probe timestamp
was `2026-12-08T08:04:18Z`. Raw evidence stays in the ignored directory.
Verify the files used here from the repository root with the
[SHA-256 manifest](M9-siliconed.SHA256SUMS).

```sh
(cd artifacts/m9/reference-20261208T080410Z &&
  shasum -a 256 -c ../../../docs/validation/M9-siliconed.SHA256SUMS)
```

## Method and preflight

The probe acquired the shared `../logs/gpu.lock`. It sampled processes three
times at one-second intervals before contact and again before submission,
using a 10% worker CPU threshold. The initial and final queue replies were
identical. Both reported `queue: []`, `running: null`,
`waiting_for_license: []`, `computing_on: null` (local compute) and
`history_images: 0`. The worker peaked at 2.5% in the pre-submission screen.
The reviewer confirmed the idle response and selected `size-seed` after
checking the current help because the installed identity had changed.

The core survey started before first contact. The reported-directory survey
started after bare `library` returned a reachable same-Mac library and the
reviewer supplied its path. Both surveys compared path, size and mtime.
Process snapshots bracketed generation and included a two-second follow-up.

## Identity

Siliconed changed from G2 0.34 (567) to 0.35 (734). Both executable digests
changed. The evidence establishes version drift. The update mechanism was
unobserved, and the reviewer installed nothing. The bundle identifier was
`dev.gwenn-ha.siliconed`. The helper has the enclosing app version and its
own SHA-256 identity. [G2 validation](G2-providers.md)

| Binary | M9 SHA-256 | G2 SHA-256 |
|---|---|---|
| Siliconed | `bd1cfdae604ca9392d6439957059a88a857e8fe4648d22ed20b0ca38df7afd08` | `cef569439facc091f572722b1c9b575ccc469f63dcb6f8a571965e71095c22a9` |
| silicontrol | `b01d8409a64b86d7ec5bce2216c5fc9baa657d8d5c3f9e61bd2a07bb06fb61a5` | `4184646bb1bc685eef21f7c2311c5c280d7806a4ec59aaaa1ebc77828845ef1f` |

## Inventory, license state and readiness

`models` reported Z-Image Turbo as `z-image`, `ready: true`, with Apache
2.0 and `license_accepted: true`. The active `compact` variant was installed.
The `standard` variant was absent. The publisher model-card URL in the license
record references revision `f332072aa78be7aecdf3ee76d5c247082da564a6`, which
matches the Benchmark pin. The license record also lists Compact-component
references. The probe did not verify installed weight hashes.
[Benchmark Z-Image inventory](../../schemas/providers/z-image-turbo-g2-inventory.json)

## Generation and host observations

The reviewer submitted one request using the bundled helper and the following
arguments. The probe supplied the absolute form of the output path.

```sh
/Applications/Siliconed.app/Contents/Helpers/silicontrol add --wait \
  --out "$PWD/artifacts/m9/reference-20261208T080410Z/images" \
  --model z-image --batch 1 \
  'A blue ceramic mug on a wooden table in morning light.' 512x512 42
```

The `added` event identified job `t1`. Its `image` event identified `i1` and
reported 512 × 512 pixels, seed 42, eight steps, eight evaluations,
`seconds: 9.06` and `neural_engine: 0.474`. The final JSON verdict was
`ok: true` with job outcome `done`, and the helper exited 0. The output
`images/z-image-512x512-42.png` decoded at 512 × 512 as 8-bit RGB. Its
SHA-256 was
`a34e1d51fda6242d9e4aaf02e65432218ef4d32f8de57302e145313e98d51ee4`.

| Host observation | Before | After |
|---|---:|---:|
| System-wide free memory | 90% | 89% |
| Swap used | 897.25 MiB | 897.25 MiB |
| Raw memory pressure level | 1 | 1 |
| Meets M7's 55% free-memory threshold | Yes | Yes |

The free-memory admission check passed. The post-generation sample was
taken with the app and worker still resident. The two samples provide smoke
probe context. They do not establish repeatable U3 recovery.
[Adopted Z-Image policy](M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3)

## Capabilities and BEN-007 differences

| Capability | Documented or observed result |
|---|---|
| Model coverage | The live inventory included Z-Image Turbo and did not list Klein. |
| Size, seed and steps | The live inventory listed 512 × 512 and an eight-step default. The request exercised size and seed. Both events reported eight steps, and the image event reported eight evaluations. Help documents a step override. |
| Weight precision | Help defines Compact as 8-bit weights and Standard as publisher BF16. The active Compact variant differs from the BF16 M7 runs on Engine, MFLUX and Diffusers, despite the shared publisher revision. |
| Solver | Live help identifies Euler as the default and says the `solver` field appears for non-Euler jobs and images. That field was absent in both events and `more_solvers` was false, so Euler is inferred from the documented response. The effective schedule and its equivalence to the other providers were unverified. |
| Compute and reproducibility | Status reported that Neural Engine was enabled and the image event reported `neural_engine: 0.474`. The probe did not establish the field's units or the contribution of individual components. Live help allows pixel variation with Neural Engine enabled. RNG equivalence and initial-noise injection were unverified. |
| Output | Blocking generation returned JSON Lines and exported one decodable PNG. Metadata exposed job and image identifiers, prompt, size, seed, steps, evaluations, app-reported duration and Neural Engine telemetry. |

Any future comparison using Compact would need to record the quantized
variant, compute configuration, solver and evaluation count as BEN-007
differences. An identical nominal seed does not establish numerical parity.
[M7 settings by provider](../adapters/z-image.md)

## Lifecycle mapping

| Benchmark phase | Documented interface and observed behavior |
|---|---|
| Discover | The bundled helper, macOS bundle metadata and public help establish identity. The probe recorded both executable digests for this trial. |
| Capabilities | `models`, `help add` and `help contract` expose the model list, controls and output format. |
| Preflight | `status` exposed the shared queue. `models` supplied installation, license and readiness. `library` reported the state location. |
| Start | First contact through `status` launched the app. No matching process was visible before contact. Before submission, Siliconed PID 94796 had parent PID 1 and worker PID 94813 was its child. G2 documents an explicit `open` command that waits for the app. This trial did not exercise it. |
| Generate | `add --wait` submitted one job and emitted the session-local `t1` identifier. Helper PID 94994 was visible during generation. |
| Collect | `--out` exported the PNG and the image event linked its path to job `t1` and image `i1`. The final JSON verdict confirmed completion. |
| Stop | The captured help documents `cancel tN` for a specific job. Cancellation was not exercised. The captured help has no documented app quit command. Closing the window is documented to affect the shared queue and leave the app open. |
| Verify termination | The helper exited 0 and was absent from both post-generation samples. The same app and worker PIDs remained visible immediately afterward and after two seconds. The reviewer left the shared app running. The captured interface provides no verified resident-app termination path. |

## Observed app-state writes

All four observed metadata changes were in the user-approved
`~/Library/Application Support/Siliconed` tree. No paths were added or removed
between the compared snapshots.

| Path relative to the reported root | Change | Size before → after (bytes) |
|---|---|---:|
| `.` | mtime | 256 → 256 |
| `engine/` | mtime | 128 → 128 |
| `engine/this-mac.json` | size and mtime | 46918 → 49631 |
| `kept-settings.json` | size and mtime | 473 → 468 |

The core survey saw unchanged bundle-ID-matching cache and preference entries
and no sandbox-container entry. The reported tree also contained
`accepted-licenses.json`, `silicontrol.sock` and `store/`, with no recorded
metadata change in those entries or the surveyed descendants of `store/`.
The two queue replies with `history_images: 0` predate generation. The image
event establishes the session-local history ID `i1`, and the captured contract
describes history as app-held. The probe did not issue a post-generation
history query or establish whether history persisted to disk.

The helper exited successfully. The probe returned 1 solely because the
reported-location diff returned 3, its signal for changes outside
`~/Library/Containers/<bundle-id>`. All four changes fall inside the folder
the user approved under U4 for this run. The reported tree had no baseline
before first contact. The snapshots cannot detect transient writes or changes
that preserve size and mtime, and the coarse survey covered bundle-ID-matching
top-level entries only.

## Limits and conditions for reconsideration

This record covers one generation on a build that drifted from G2. The
9.06-second value is reported by the app. It is not a Benchmark timing
measurement. The workspace lock excludes cooperating runs, while Siliconed
still exposes one queue shared with Lamadu. Queue checks and sampled CPU
activity cannot reserve it. Residency was observed, but controlled cold
startup, owned teardown and repeatable recovery remain unqualified.

Reconsider a managed adapter after Siliconed provides a documented,
ownership-safe lifecycle with quit and verification of app and worker
termination, and runs can reserve exclusive use. Pin the app and helper
digests and the model variant. If BF16 weight parity is required, the user
would need to provision Standard and its component identity would then need
verification. The successful Compact smoke test supports CLI feasibility.
Adapter work requires a go and separate approval from the decision owner.
