# Resut Benchmark

`resut-bench` is a standalone Rust CLI for controlled, sequential comparisons
of local image-generation providers. It owns its methodology, adapters and
evidence. The current implementation runs offline on macOS with a development
mock. [PLAN.md](PLAN.md) tracks the work on real providers and reports.

## Build and probe

Use the stable Rust toolchain from `rust-toolchain.toml`.

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
cargo build --locked --workspace
bench="$CARGO_TARGET_DIR/debug/resut-bench"

"$bench" engines discover --json
"$bench" probe --provider mock
"$bench" probe --provider mock --mode resident
```

Discovery and probe look for the development mock beside the CLI. Probe
prints a JSON lifecycle report and forwards provider diagnostics to stderr.
It writes to private temporary scratch. The default deadline is two seconds
per phase. [Mock adapter contract](docs/adapters/mock.md)

## Validate, run and resume

The example suite exercises two mock instances with different build IDs.
From the repository root, copy it with the local executable and scenario
paths.

```sh
fixtures="$PWD/schemas/benchmark/v1/fixtures"
mkdir -p build
work=$(mktemp -d "$PWD/build/mock-run.XXXXXX")
sed -e "s|/example/mock-provider|$CARGO_TARGET_DIR/debug/mock-provider|" \
    -e "s|/example/|$fixtures/|" \
    "$fixtures/suite.toml" > "$work/suite.toml"
export RESUT_BENCH_DATA_ROOT="$work/data"

"$bench" validate --suite "$work/suite.toml"
"$bench" run --suite "$work/suite.toml"
"$bench" runs list
```

Copy a run ID from the output to inspect its JSON record or resume it.

```sh
run_id='<run ID from the output>'
"$bench" runs show "$run_id"
"$bench" resume "$run_id"
```

`validate` prints the SHA-256 of the exact TOML bytes and the schedule.
`validate` and `run` accept `--sha256 DIGEST` to pin those bytes. The sample
runs baseline, candidate, candidate, baseline. `runs show` includes the
schedule, trial settings, build IDs, statuses and verified artifact hashes.
Resume keeps finished trials and checks suite, executable, scenario and
environment identities. Use `resume RUN_ID --suite FILE` to check a
specific suite copy. An interrupted resident block restarts as a recorded
attempt with fresh trial IDs. Its earlier trials stay visible and are
excluded from statistics by default. The worker keeps the run lock while
it cleans up after an interruption. A concurrent run or resume returns `busy` with exit code 5.

The normal data root is
`~/Library/Application Support/de.brampf.resut.benchmark/`. The absolute
`RESUT_BENCH_DATA_ROOT` override isolates examples and tests. The store
refuses writes beyond its quota and retains committed evidence. M2 records
timestamps and host policy. Resource measurements and host policy enforcement
are planned for M3. [Revision 1 contracts, storage limits and exit codes](docs/adr/0001-benchmark-contracts-v1.md)

## Verify

```sh
export CARGO_TARGET_DIR="$PWD/build/target"
mkdir -p build
export RESUT_BENCH_DATA_ROOT="$(mktemp -d "$PWD/build/verify.XXXXXX")"

cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo tree --locked --workspace --edges normal,build,dev
```

The full suite builds both binaries and runs the pure tier with the
external mock. For focused CLI tests after a workspace build, use
`cargo test --locked -p resut-bench --test m2_contract`. For focused mock
lifecycle tests, use `cargo test --locked -p mock-provider --test lifecycle`.
SIGKILL and disk-full tests use test-owned subprocesses and temporary
stores. Disk exhaustion is simulated with the object quota.

## Documents

- [Requirements](docs/requirements/Resut_Benchmark_Requirements.md)
- [Suite schema](schemas/benchmark/v1/suite.schema.json)
- [Run schema](schemas/benchmark/v1/run.schema.json)
- [G2 validation report](docs/validation/G2-providers.md)
- [Repository workflow](AGENTS.md)

## License

MIT for original code. [LICENSE](LICENSE)
