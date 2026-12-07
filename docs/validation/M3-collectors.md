# M3 mock collector overhead

Sandboxed pure tier, arm64 macOS 27.2.1 (26B131), Rust 1.99.1, debug build,
2026-12-07. The repository mock touched 4 MiB during each generation and
held it for a nominal 20 ms. Each mode alternated collector-enabled and
disabled generations over 20 pairs after one excluded pair. The enabled
resident sampler used a 5 ms target interval. A monotonic timer outside
the adapter call included spawn or request, its protocol loop and output
verification.

```sh
CARGO_TARGET_DIR="$PWD/build/target" cargo test --locked -p mock-provider --test lifecycle collector_overhead -- --ignored --nocapture
```

| Mode | Disabled median | Enabled median | Signed change |
|---|---:|---:|---:|
| Per-invocation | 32.313 ms | 32.351 ms | +0.038 ms |
| Resident | 31.351 ms | 28.317 ms | −3.034 ms |

The resident sampler obtained 116 live observations including the excluded
pair. Sampling changes the timing of event-loop wakeups, so the
resident delta includes when the loop noticed the provider reply. These
are observed end-to-end deltas at the tested cadence. Poll timing and host
scheduling contribute to the results.

The independent unsandboxed comparison against `/usr/bin/time -l` is
pending the reviewer session and user confirmation.
