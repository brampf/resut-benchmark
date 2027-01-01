# Evidence bundles

`resut-bench export RUN_ID --format evidence-bundle --trial ID --output DIR`
writes one revision 2 bundle. Use `runs show RUN_ID` to find numeric
trial IDs. `--all-eligible` writes a collection with one `trial-ID/` subdirectory
per eligible trial. Each subdirectory is a bundle verified on its own. Both
forms return JSON with the run ID, selected trial IDs and relative bundle
directories. For a single bundle the relative directory is `.`.

An eligible Engine, MFLUX or Diffusers trial has a successful generation,
recorded producer identity and verified PNG reference. Engine trials also
require a recorded daemon job ID. Warmups with outputs qualify. Collection
mode skips process-cold starts and other ineligible trials. An explicit
ineligible selection, including a mock trial, or a collection with no
eligible trials returns exit 3 with `status: "unsupported"`. Export eligibility
describes the availability of exchange evidence. Consult reports for
benchmark exclusions, host qualification and comparison policy.

For run revision 7 or later, a configured `maximum_other_cpu_percent` also
applies to both export selections. A trial above the limit or with an
unavailable reading is skipped by `--all-eligible`. Selecting it by ID
returns exit 3 with the CPU exclusion reason. Study runs record the metric
without applying this filter. The published revision 2 bundle keeps its
existing measurement vocabulary. Consult the run record for the CPU
observation.


## Publication and contents

Use a new destination directory under an existing parent outside the run
data root. Export reads the committed store snapshot and checks the stored
suite and each selected PNG against its exact length and SHA-256. It stages
beneath the destination parent, syncs its files and directories, publishes
with macOS exclusive rename, and syncs the parent. Either the complete
bundle or collection appears at the destination. An existing destination,
including an empty directory, yields `destination_exists`. The store and
its retention policy have no role in the published files. As with other
directories, a crash can leave an unpublished staging directory in the
parent. A parent sync failure is reported after rename and may leave a
complete destination.

The root `bundle.json` identifies the recorded run, trial and producer.
Benchmark suite TOML has no suite name, so `suite` is the SHA-256 of its
exact bytes and `suite_revision` is the suite format revision as a string.
Model and dimensions come from effective settings. The environment's
`os_version` uses the recorded macOS build number.

- Engine exports also default to revision 2. `producer.kind` is `engine`.
  `producer.build` is the recorded build document, checked against the
  trial's CLI pin. `producer.job_id` is the daemon's recorded job ID. The
  run record also retains the separately verified daemon digest.
- For MFLUX and Diffusers, `producer.kind` is `external`. The provider
  version comes from the trial's recorded build ID. The digest map
  includes the recorded executable pin and any present Python, entry point,
  MFLUX CLI, venv freeze and snapshot-inventory digest fields. The external
  producer has no job ID.

`outputs/image.png` preserves the stored Engine PNG bytes. For external
PNGs the exporter removes text and EXIF chunks (`tEXt`, `zTXt`, `iTXt`,
`eXIf`) after verifying the stored file. The image data chunks are copied
unchanged. The manifest's artifact ID, SHA-256 and length describe the
published bytes. The original stored artifact and its digest remain
available in the run store.

The projection excludes prompt text, suite bytes, provider settings, process
and host diagnostics, machine and runner digests, and local paths. Engine
build identity fields, including `compiler_flags`, are exported as recorded.
If a flag contains private text, export returns `private_metadata` naming
`engine.compiler_flags` and publishes no destination. The private-text
check conservatively treats path, assignment and recognizable credential
syntax as private. It redacts matching observation reason text and refuses
such text in other retained metadata. Engine export refuses PNG metadata
chunks. Both producer kinds refuse other unapproved chunks and data after
IEND. Export omits private diagnostics.

## Measurements

Bundles include the trial measurements below. Other CPU load (`other_cpu_percent`),
block lifetime counters and host snapshots stay in the run record.

| Metric | Recorded scope and method |
| --- | --- |
| `wall_time` | Generation duration on the host monotonic clock |
| `process_rss`, `process_physical_footprint` | Lifetime high-water counters of the external provider process |
| `daemon_rss`, `daemon_physical_footprint` | Per-trial sampled peaks of the owned daemon, with the original count and interval converted from milliseconds to nanoseconds |
| `cli_rss`, `cli_physical_footprint` | Lifetime high-water counters of the generation CLI process |
| `mlx_peak_bytes` | Engine allocator high-water across the job |
| `mlx_model_load_peak_bytes` | Engine allocator high-water during model load |
| `mlx_active_bytes`, `mlx_cached_bytes` | Engine allocator observations at end of job |
| `estimated_peak_bytes` | Engine admission estimate |
| `stage_duration_ns` | Turbo and FLUX 3 Engine duration observations with the original stage, source and clock |
| `model_cache_hit` | Turbo and FLUX 3 Engine count indicating reuse of the verified model handle |

External metrics retain the instrument source, units, value and observation
availability. Engine measurements retain their sources, stages, values,
methods and clocks. The Engine's end-of-job `mlx_cache_bytes` maps to
`mlx_cached_bytes` in reports, comparisons and evidence bundles. Threshold files
reject `mlx_cached_bytes`. Unavailable observations carry null and a reason. Both schemas
omit a method for unavailable observations. Bundles for Turbo and FLUX 3 carry the
recorded stage observations and optional handle count in the existing revision 2
measurement array. The derived mean of later denoising steps and the
Benchmark's phase labels belong to reports.

## Verification

Run `resut-bench verify-bundle DIR` on any bundle directory. The verifier
uses the bundled [revision 1 schema](../schemas/engine/v1/evidence-bundle.schema.json)
and [revision 2 schema](../schemas/engine/v2/evidence-bundle.schema.json),
dispatches on the manifest revision before shape validation, rejects
duplicate JSON members, and applies the Engine ADR 0007 portable path
rules. It checks duplicate artifact IDs, case-insensitive path and
directory spelling collisions, file/directory conflicts, Windows device
basenames and self-references to `bundle.json`. It opens declared files
relative to the opened bundle using non-symlink components. It checks
regular-file type, byte lengths and SHA-256 by streaming. The manifest
limit is 8 MiB. The result covers the manifest and declared outputs.
Digest verification establishes byte integrity. Producer authentication
requires an independent trust path.

| Exit | Status | Meaning |
| --- | --- | --- |
| 0 | `ok` | Export published or all declared outputs verified |
| 1 | `invalid_bundle` | Invalid JSON, closed shape, duplicate members or nonportable manifest paths |
| 1 | `integrity_failed` | Missing, substituted, unreadable or altered manifest file or declared output |
| 1 | `destination_exists`, `invalid_destination`, `private_metadata` | Destination conflict, invalid location or privacy refusal during export |
| 3 | `unsupported_bundle_revision` | Verifier lacks a reader for the declared revision |
| 3 | `unsupported` | Trial or selection lacks eligible evidence |
| 2 | | Invalid CLI syntax |

Store lookup and ordinary I/O failures use the Benchmark's existing
structured errors. A verification failure reports the first detected
problem.

For FLUX 3, Engine 0.4.x process RSS and footprint include mapped file
pages, while 0.5.x and 0.6.x account for buffers. Use MLX peak when
comparing the two loading methods. Z-Image bundles carry whole-job wall
time across Engine 0.5.x and 0.6.x. The effective nine-step setting is
available in the run store. Image comparisons come from the run store
through `compare`. The evidence bundle remains a single trial projection.
