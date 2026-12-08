# M9 Siliconed resident-provider qualification

Status is pending real evidence. This U4 spike qualifies the installed
Siliconed build on the reference M5 Pro Mac with 64 GB. It allows one local
Z-Image Turbo render using an already installed variant and an already accepted
license. Siliconed app-state writes are limited to its own container. The
Benchmark writes the export and logs under ignored `artifacts/m9/`. A separate
approval is required for an adapter. [M9 and U4](../../PLAN.md)

## Reviewer command

After direct confirmation from the decision owner in the reviewer session, run
from the repository root in an unsandboxed terminal. Use a fresh output name
for every attempt. The probe requires the existing shared
`../logs/gpu.lock`, macOS system utilities including `jq` and Perl, and
metadata access to the surveyed directories.

```sh
RESUT_BENCH_REAL=1 /bin/sh drafts/m9/probe-siliconed.sh "artifacts/m9/reference-$(date -u +%Y%m%dT%H%M%SZ)"
```

Coordinate a quiet window with Lamadu, including during any confirmation
prompts. Confirm that computation is local and that the current configuration
allows the attempt within U4, including existing save destinations and any
external library. If any of these are uncertain, stop at the scope prompt.
Use the captured live help to confirm `status` and bare `library` are read-only
queries and that the `models` and `add` contracts still match the probe's
assumptions. Confirm the initial status actually shows an empty queue and no
active render. Enter the specific canonical directories reported by the
app-state query, one per line, then a blank line. The probe calls no settings,
GUI automation, cancellation, installation, license acceptance or deletion
commands. Keep all raw evidence local.

## Method

The probe takes the cooperating lock before contact and holds it through the
final metadata survey. Per-command files retain arguments, stdout, stderr and
exit status. Identity differences are recorded in `identity.tsv`. The process
screen samples three times at one-second intervals before first contact and
again before dispatch. It refuses any visible `silicore-worker` above 10% CPU.
The final successful queue response must match the initial reviewer-verified
idle response as JSON immediately before submission.

The pre-contact survey covers the Siliconed container and bundle-ID-matching
entries immediately below Application Support, Preferences and Caches.
The reported-directory survey starts when `library` first supplies the paths.
The probe compares both windows before dispatch and again on exit, including
after a failed submission. Snapshots retain path, size and mtime without
reading files or following symlinks. The diff labels container, reported and
outside paths. Changes in reported directories outside the container count
as U4 findings as well.

The nominal request is one Z-Image Turbo PNG at 512 × 512 with seed 42 and
the prompt “A blue ceramic mug on a wooden table in morning light.” Steps and
solver use the app defaults. G2 documents both positional controls. If the
installed identity differs, the reviewer uses current help to confirm which
of those controls are supported. Any unsupported size or seed uses the app's
default for that field. There is one submission with no retries.

## Identity

Pending. Record the version, build, bundle identifier, both SHA-256 digests
and any change from G2 0.34 (567). The probe reads only the named macOS bundle
metadata fields through `plutil` and hashes the two executables. G2 documents
the bundled helper path and no separate helper version command. Identify the
helper by its digest and enclosing application version.
[G2 validation](G2-providers.md#capability-matrix)

## Inventory, license state and readiness

Pending. Cite `inventory.stdout` and the selected Z-Image inventory row.
Record the active variant, installation, license string and acceptance,
readiness, suggested formats and defaults. Missing, ambiguous or false
provisioning gates stop the run before generation. Record the reason when
the generation cannot proceed.

## Generation

Pending. Record `generation.argv`, final status, the session-local job ID
and effective settings reported in the JSON Lines events. Cite the PNG path,
SHA-256, decoded size and available image properties. Record the immediate
pre/post swap, pressure, and system-wide free percentage. The 55% M7 free
memory threshold is reported before and after without gating this smoke
probe. The pressure-level query can be unavailable and its exit status is
retained. [Adopted Z-Image policy](M7-z-image-recovery.md#proposed-z-image-host-policy-for-u3)

## Lifecycle mapping

Documented behavior from G2 and the public help is listed below. Add observed
behavior and evidence after the real run.

| Benchmark phase | Documented Siliconed equivalent or limit | Observation |
|---|---|---|
| Discover | Bundled helper, public help and macOS bundle metadata | Pending |
| Capabilities | `models`, `help add` and `help contract` | Pending |
| Preflight | `status` for the shared queue, `models` for active variant, installation, license acceptance and readiness | Pending |
| Start | A live helper command may launch the app. A documented `open` command waits for readiness. The probe uses `status` for first contact. | Pending |
| Generate | `add --wait --out DIRECTORY` submits and waits. The `added` event identifies a job by a session-local `tN` ID. | Pending |
| Collect | An `image` event reports the exported path. The last JSON line carries the verdict. | Pending |
| Stop | `cancel tN` targets a job. Record its live help without issuing it. G2 documents no equivalent for an ownership-safe stop of the shared app. | Pending |
| Verify termination | Observe helper and worker PIDs using the process census. G2 documents no equivalent for verifying termination of an owned resident app. | Pending |

Record Siliconed, silicore-worker and silicontrol processes before contact,
before submission, during the request, immediately afterward and after two
seconds. Note which PIDs remain resident, how the helper exited, and what the
events establish about job completion and history. Record cleanup behavior
from evidence and leave shared app state and job history intact.

## Observed app-state writes

Pending. Cite `state-diff-core.stdout` for the pre-contact window and
`state-diff-reported.stdout` for the reported-directory window. Record all
new, changed and removed paths by scope, flag every change outside the
container, and distinguish observed deltas from any evidence of attribution.

## Capabilities

Pending real evidence. G2 documents a shared resident queue, blocking PNG
export, Z-Image Turbo, explicit seed and steps, and a gated solver override
with Euler by default. It describes Standard and Compact model variants.
Record which controls and variant the actual run establishes. Compare the
result with the G2 catalog, which did not list Klein. RNG and initial-noise
equivalence remain unverified.

## Limits

Queue verification uses a reviewer-validated live response because G2
preserved the command description but no live status schema. A change to the
response stops the probe before submission. The cooperating lock excludes
Benchmark peers that use it. It cannot reserve Siliconed's GUI queue or stop
uncoordinated Lamadu jobs between checks. CPU and process sampling can miss
brief activity. There is no forced timeout, shared-app teardown, or automatic
job cancellation. If interrupted after submission, the probe attempts to
wait for the helper and preserve observations.

Metadata snapshots can miss transient writes, changes that preserve size and
mtime, and writes beyond surveyed paths. The coarse survey covers top-level
matching entries only. Reported locations outside the core survey have no
pre-contact baseline. The probe has no mechanism to prevent an unexpected
app-originated write. Any observed out-of-container change is a U4 finding
that fails the probe. A one-image smoke check establishes neither repeatable
M7 recovery nor performance, numerical equivalence or resident-app ownership.

## Go/no-go recommendation

Pending real evidence and reviewer assessment. Record the recommendation,
the evidence directory or manifest, the state-write outcome, and any gaps in
safe lifecycle control. Use a documented stop reason if generation was
blocked. Only a go plus separate approval can lead to adapter work.
