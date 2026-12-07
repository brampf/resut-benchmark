# Resut Benchmark

`resut-bench`: a standalone Rust CLI for controlled, sequential comparisons of local
image-generation engines (Resut Engine, MFLUX, Siliconed and others). It owns its
methodology, adapters, evidence and reports, and runs with or without Resut Engine
installed.

## Status

M1 provides a standalone macOS CLI and a development-only external mock. The
mock exercises process lifecycle and cancellation without a GPU, model
downloads, or an Engine installation. See [PLAN.md](PLAN.md) for milestones and
the [G2 validation report](docs/validation/G2-providers.md) for the earlier
provider feasibility results.

## Build and probe

Use the stable Rust toolchain from `rust-toolchain.toml`.

```sh
cargo build --locked --workspace
build/target/debug/resut-bench engines discover --json
build/target/debug/resut-bench probe --provider mock
build/target/debug/resut-bench probe --provider mock --mode resident
```

The CLI looks for `mock-provider` beside its own executable. Discovery reports
the mock as unavailable if that binary is absent. A probe prints a JSON
lifecycle report to stdout and forwards retained provider diagnostics to stderr.
It uses an isolated temporary directory beside the development binaries. Each
phase has a default deadline of two seconds. The runner library accepts
individual overrides. The [mock adapter contract](docs/adapters/mock.md) explains
the phase modes, teardown, and scenario files for testing.

| Exit code | Meaning |
|---|---|
| `0` | Success. Discovery may report an unavailable mock. |
| `1` | I/O failure, provider crash or nonzero exit, or invalid provider output. |
| `2` | Invalid command or options. |
| `3` | Required mock capability unavailable. |
| `4` | Process termination could not be verified. |
| `124` | Phase deadline exceeded. |
| `130` | Probe cancelled by SIGINT. |
| `143` | Probe cancelled by SIGTERM. |

## Verify

```sh
cargo test --locked -p mock-provider --test lifecycle
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo tree --locked --workspace --edges normal,build,dev
```

## Documents

- Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md)
- Builds on Resut Engine's public CLI and evidence-bundle schema (referenced by revision).
- How agents work in this repository: [AGENTS.md](AGENTS.md)

## License

MIT for original code — see [LICENSE](LICENSE).
