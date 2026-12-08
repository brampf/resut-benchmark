# Evidence bundles

`resut-bench export RUN_ID --format evidence-bundle --trial ID --output DIR`
writes one Engine revision 1 bundle. Use `runs show RUN_ID` to find numeric
trial IDs. `--all-eligible` writes a collection with one `trial-ID/` subdirectory
per eligible trial. Each subdirectory is a bundle verified on its own. Both
forms return JSON with the run ID, selected trial IDs and relative bundle
directories. For a single bundle the relative directory is `.`.

An eligible trial has a successful Engine generation, a recorded Engine job
and build identity, and a verified output reference. Warmups with outputs
qualify. Process-cold starts have no generation job and are skipped in
collection mode. Export eligibility describes the availability of exchange
evidence. Consult reports for benchmark exclusions, host qualification and
comparison policy. Explicit selections of MFLUX, Diffusers or mock trials
return exit 3 with `status: "unsupported"` and the missing provider-neutral
producer identity in `detail`. U2 in [PLAN.md](../PLAN.md) tracks that Engine
follow-up. Collection mode skips these providers and returns `unsupported`
if there are no eligible Engine trials.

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

The root `bundle.json` identifies the recorded run, trial and Engine job.
Benchmark suite TOML has no suite name, so `suite` is the SHA-256 of its
exact bytes and `suite_revision` is the suite format revision as a string.
Model and dimensions come from effective settings. The Engine identity is
the build document captured in that trial's provider provenance, checked
against the trial's CLI pin. Revision 1 has one binary digest slot. The
original run record also retains the separately verified daemon digest.
The environment's `os_version` uses the recorded macOS build number.
`outputs/image.png` is a byte-for-byte copy of the verified PNG. Its logical
ID is the content digest because the Benchmark store retains the output's
digest and size.

The projection excludes prompt text, suite bytes, provider settings, process
and host diagnostics, machine and runner digests, and local paths. Engine
build identity fields, including `compiler_flags`, are exported as recorded.
If a flag contains private text, export returns `private_metadata` naming
`engine.compiler_flags` and publishes no destination. The private-text
check conservatively treats path, assignment and recognizable credential
syntax as private. It redacts matching observation reason text and refuses
such text in other retained metadata. It refuses PNGs with optional metadata
chunks or data after IEND so the PNG can retain its original bytes and
digest. Revision 1 export offers no sensitive-diagnostics option.

## Measurements

Every stored trial measurement becomes one bundle entry. Block lifetime
counters and host snapshots remain with the run because they cover a
different scope.

| Metric | Recorded scope and method |
| --- | --- |
| `wall_time` | Generation duration on the host monotonic clock |
| `daemon_rss`, `daemon_physical_footprint` | Per-trial sampled peaks of the owned daemon, with the original count and interval converted from milliseconds to nanoseconds |
| `cli_rss`, `cli_physical_footprint` | Lifetime high-water counters of the generation CLI process |
| `mlx_peak_bytes` | Engine allocator high-water across the job |
| `mlx_model_load_peak_bytes` | Engine allocator high-water during model load |
| `mlx_active_bytes`, `mlx_cached_bytes` | Engine allocator observations at end of job |
| `estimated_peak_bytes` | Engine admission estimate |

External metrics retain the instrument source, units, value and observation
availability. Engine measurements retain their published metric names,
sources, stages, values, methods and clocks. Unavailable observations
carry null and a reason. The revision 1 schema omits a method for
unavailable observations.

## Verification

Run `resut-bench verify-bundle DIR` on any bundle directory. The verifier
uses the bundled [revision 1 schema](../schemas/engine/v1/evidence-bundle.schema.json),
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
| 3 | `unsupported` | Trial or selection lacks eligible Engine evidence |
| 2 | | Invalid CLI syntax |

Store lookup and ordinary I/O failures use the Benchmark's existing
structured errors. A verification failure reports the first detected
problem.
