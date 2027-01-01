# Develop and verify

[Documentation](README.md)

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
mkdir -p build
export RESUT_BENCH_DATA_ROOT="$(mktemp -d "$PWD/build/verify.XXXXXX")"

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo tree --locked --workspace
```

The full suite builds both binaries and runs the pure tier with the
external mock. For focused CLI tests after a workspace build, use
`cargo test --locked -p resut-bench --test m2_contract`. For focused mock
lifecycle tests, use `cargo test --locked -p mock-provider --test lifecycle`.
The Engine contract and lifecycle checks use stand-ins, temporary data roots
and local lock files. Run them with
`cargo test --locked -p resut-bench-adapters engine::contract` and
`cargo test --locked -p resut-bench --test m4_engine`.
The reported comparison goldens and read-only report tests run with
`cargo test --locked -p resut-bench --test m5_reporting`.
Distribution tests run with `cargo test --locked -p resut-bench-reporting`.
Evidence bundle fixtures and verification tests run with
`cargo test --locked -p resut-bench --lib evidence::tests`. The paired M4
stand-in test also exercises the export and verify CLI.
The Klein pure-tier checks run with
`cargo test --locked -p resut-bench --lib klein_tests`. They replay sanitized
outputs through stand-in processes and temporary data, snapshot and lock paths.
They cover both recorded schedules, external-provider pins, PNG decoding and
hashing, and numerical-equivalence refusal. The full dependency tree contains
no Engine crate.
SIGKILL and disk-full tests use test-owned subprocesses and temporary
stores. Disk exhaustion is simulated with the object quota.

## Collector calibration and independent counter check

The mock overhead calibration compares the generation path with collectors
enabled and disabled. Run it in isolation to observe the medians on the
current host.

```sh
CARGO_TARGET_DIR="$PWD/build/target" cargo test --locked -p mock-provider --test lifecycle collector_overhead -- --ignored --nocapture
```

After the user confirms the unsandboxed reference-Mac check, run this from
the repository root. The test uses a workspace-local temporary store.
It compares the two child high-water counters separately against
`/usr/bin/time -l` with the same mock options and a fresh output directory.
For each counter it prints both values and accepts an absolute difference
up to the larger of 2 MiB or 10% of the reference value.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --workspace
RESUT_BENCH_HOST_COUNTERS=1 cargo test --locked -p resut-bench --test m3_measurement reference_mac_counters_match_time_l -- --ignored --nocapture
```
