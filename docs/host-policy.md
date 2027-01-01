# Measurement and host policy

[Documentation](README.md) · [Method in plain words](method.md)

On Engine builds that support it, the runner holds a measurement
lease from daemon readiness through warmups and measured generations. The
run record captures lease acquisition and release. Older builds record
`unsupported` for the lease. Both paths check CLI and daemon digests before
and after the block. [Engine adapter contract](adapters/engine.md)

`runs show` includes wall time in nanoseconds from provider spawn or request
to verified output, using the monotonic host clock. A phase that completes
after its deadline keeps `deadline_exceeded` and the actual elapsed time.
For a failed exchange, elapsed time ends when the exchange fails, before
forced teardown.

Run revision 7 records other CPU load over each trial's wall-time window,
as a percent of one logical CPU. The runner subtracts its own CPU time and
that of owned provider processes from system busy time. Kernel and driver
work for the benchmark's GPU jobs can count as other load because macOS
cannot attribute it separately. The optional `maximum_other_cpu_percent`
accepts 0–10,000. It excludes a trial from statistics and evidence selection
if the measured load exceeds the limit or the reading is unavailable.
The five Engine suites use 250%. Quiet FLUX.2 Klein and FLUX 3 trials at
512 × 512 peaked at 244%. In the loaded Klein check, about 240% had no
visible effect on image times. With 8 to 12 busy processes, readings of
about 840–1225% accompanied image times about 6–8% longer. The two external
Klein suites and observation studies only record the load. A run on a busy
Mac can finish with too few eligible trials for a comparison result.
Reports and comparisons show exclusion counts and the highest reading by
instance and phase.
[How the limit was chosen](adr/0002-measurement-design.md#keeping-it-clean) ·
[Report and comparison contracts](reports.md#other-cpu-load-in-revision-7)

A per-invocation trial records the child's maximum RSS and lifetime peak
physical footprint in bytes. A resident trial records a sampled peak for
each counter, the number of live samples and the target interval. A
resident block also records its own lifetime high-water counters. The
counters cover the provider process and can differ. Each value carries
its unit, source, scope, method and observation status. An unavailable
value is null with a reason.

The following suite fields are optional. Place the root fields before any
TOML table. Use an absolute cooperating lock path on a filesystem that
supports `flock`, and have other holders keep the same file with `lockf -k`.
A held lock returns `busy` with exit code 5.

```toml
sample_interval_ms = 10
# cooperating_lock = "/absolute/path/to/benchmark.lock"

[host_policy]
minimum_free_memory_percent = 15
maximum_swap_increase_bytes = 536870912
require_no_thermal_warning = true
keep_awake = false
recovery_timeout_ms = 5000
on_recovery_failure = "refuse"
# competing_process_names = ["name-checked-on-presence"]
# active_competing_process_names = ["name-checked-for-cpu-activity"]
active_competitor_min_cpu_percent = 10
active_competitor_window_ms = 250
# maximum_other_cpu_percent is optional
```

The runner records memory pressure, free memory, swap, thermal state and
matching process names before each block and after teardown. Swap growth
uses the stored run baseline, including on resume. The matcher uses exact
macOS process names and excludes identified processes from the owned tree.
The presence list catches processes such as an idle `resutd` that can hold
model memory. The activity list samples the change in each matching process's
CPU time and records its PID, name and percent of one logical CPU. A process
at or above the threshold triggers a violation. Real Klein suites use 10%
over 250 ms, which allows idle wallpaper helpers and catches sustained CPU
work. macOS exposes no public per-process GPU counter. CPU activity serves as
the proxy. A missing CPU sample is recorded as unavailable with its reason.
Both name lists default to empty. The integral threshold accepts 1–10,000%
and the window accepts 1–1,000 ms. Recovery retries reserve time for CPU
sampling within the configured recovery window. With `refuse`, a check that
still fails stops the run before the next block starts and returns
`host_refused` with exit code 7. If the check fails after a block, its data
is kept, but the block and its trials are excluded from statistics. After
the final block, the run still completes, with the violation recorded.
With `compromised`, the affected block is excluded in the same way and the
run can continue.
Unavailable checks remain visible as gaps in screening. They do not
establish a pass or clear a violation during recovery.

With `keep_awake = true`, the worker acquires both IOKit assertions before
provider discovery. The baseline and each block boundary store
`power_assertions`, with the system-wide display assertion and the worker's
own display and idle-system assertions. Missing or unreadable assertions
refuse a new run at baseline with exit code 7. The record keeps the refusal
and the available observations. An interrupted run requires fresh assertions
on resume. A missing assertion at a block boundary enters the host recovery
policy. The check uses IOKit state and the screen saver activity screen
continues to provide an independent observation.
