# Resut Benchmark

`resut-bench`: a standalone Rust CLI for controlled, sequential comparisons of local
image-generation engines (Resut Engine, MFLUX, Siliconed and others). It owns its
methodology, adapters, evidence and reports, and runs with or without Resut Engine
installed.

## Status

Pre-development. G2 measured MFLUX and Diffusers on the reference Mac and was
approved. The headless benchmark core (M1–M9) is planned and awaits approval.
See the [provider validation report](docs/validation/G2-providers.md) and
[PLAN.md](PLAN.md).

## Documents

- Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md)
- Builds on Resut Engine's public CLI and evidence-bundle schema (referenced by revision).
- How agents work in this repository: [AGENTS.md](AGENTS.md)

## License

MIT for original code — see [LICENSE](LICENSE).
