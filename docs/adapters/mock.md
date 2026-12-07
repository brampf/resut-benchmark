# Mock adapter

M1 and M2 define this repository-owned development interface on 2026-12-07. It uses no external provider interface sources. The mock executable
is a separate, unpublished workspace package. Build both binaries with
`cargo build --locked --workspace`.

## Process and output contract

The adapter passes a phase name (or `resident`), its private scratch directory
as `--output`, and the lifecycle as `--mode per_invocation|resident`. It can
also pass an explicit `--scenario FILE`. Each short command exits after one
phase. Resident mode runs discover, capabilities, preflight, and verify
termination as short commands. It sends start through stop as one
newline-terminated phase name per request to the same process on stdin. The
resident process exits after replying to stop.

M2 trial generation adds an optional `--requested JSON` settings object to
the per-invocation command. In resident mode, a trial generate request is a
JSON line with `phase = "generate"`, `output` (the private trial directory)
and `requested` (the settings object). With either request, the generate
reply includes the mock's synthetic `effective` settings. Ordinary probes
continue to use the M1 request and reply shapes.

- A successful response is one newline-terminated JSON object on stdout with
  a matching `phase`. Discover includes `build_id` and `mode`, capabilities
  includes the required `generate` boolean, and generate includes `bytes`.
  The remaining responses contain just `phase`. Stdout is limited to 16 KiB
  per response. Unknown fields or mismatched phases are malformed output.
- Generate writes the declared `generated.txt` in the scratch directory. The
  adapter checks its type, byte count and deterministic content.
- Short invocations and the resident stop must exit successfully. A
  signal-terminated provider is `crashed` and an unsuccessful normal exit
  is `exit_failure`. Empty stdout or a missing declared file is
  `missing_output`. Additional bytes after the response are `extra_output`.
- The adapter retains the first 64 KiB of stderr per probe for diagnostics.
  During a run, the same limit applies per trial and at block teardown.
  Probe diagnostics go to stderr and run diagnostics go into the object store.
  The adapter never parses stderr.
- In per-invocation mode, start, load and unload are `not_applicable` as
  separate phases. Their work belongs to generate. The result labels this
  relationship explicitly. Resident mode has separate supported results for
  all phases.

Every phase has a two-second default execution deadline. On failure or
interruption the runner attempts a resident stop for up to 100 ms if stop has
yet to run. Per-invocation commands have no separate in-band shutdown request.
The host backend starts each executable in a new process group, records
observed PID, start timestamp and ancestry, and checks them before signaling
owned group members individually. It allows 120 ms after SIGTERM before
escalating to SIGKILL and up to one more second to verify termination. This
cleanup budget applies even after a phase deadline or runner cancellation.
An observed descendant outside the group can exit through the provider's stop
interface. A surviving escaped process or an unverified group member yields
`compromised`. Verification covers the known process tree and group; macOS
snapshots can miss a descendant that detaches and reparents between observations.

## Scenario files

An optional JSON object selects mock behavior. Omitted fields use the default
mock build and successful execution. A failure scenario can be run with
`resut-bench probe --provider mock --mode resident --scenario FILE`.

| Field | Behavior |
|---|---|
| `fault` | Object with `phase` and `kind`. Kinds are `hang`, `crash`, `nonzero`, `malformed`, `missing`, `extra`, `missing_file`, and `malformed_file`. File faults apply to generate. |
| `missing_capability` | When true, advertises that generate is unavailable. |
| `slow_start_ms` | Base delay for resident start or the startup included in per-invocation generate. |
| `build_id` | Build identity returned by discover. Defaults to `mock-dev`. |
| `speed_factor` | Positive factor that divides the simulated delay. Defaults to 1. |
| `memory_growth_kib` | Memory touched during generation. Defaults to 0. |
| `memory_factor` | Nonnegative multiplier on the generation allocation, capped at 64 MiB total. Defaults to 1. |
| `stderr` | Arbitrary text emitted during each executed phase. |
| `tree` | Makes an injected hang spawn a child and grandchild that ignore SIGTERM. |
| `ready_file` | Optional test observation file for an injected hang. With a tree, it records the three mock PIDs once ready. The adapter never reads it. |

| `effective_overrides` | Synthetic overrides merged into the requested settings and returned as effective settings. |
| `hang_seed` | Optional seed filter for an injected hang in M2 generation. |
| `hang_once_marker` | Optional test-owned path created on the first hang. When it already exists, the mock skips later hangs. |
