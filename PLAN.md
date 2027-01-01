# Plan — Resut Benchmark

[Requirements](docs/requirements/Resut_Benchmark_Requirements.md) · [Roles and review](AGENTS.md) · [Changelog](CHANGELOG.md)

## Current state

Benchmark 0.7.0 is the first numbered release. It measures Resut Engine from 0.1 to 0.7,
MFLUX and Diffusers. The repository is public.

**Next:** hosted checks pass on the release commit, then the tag `v0.7.0` and the release page.
Both need the owner's approval.

## Open items

1. **Complete runs with Engine 0.7.** All four supported models need a full run under the host rules.
   Benchmark does not support the 40-step Qwen model. The
   published figures for 0.7.0 come from [described measurements](https://github.com/brampf/resut-engine/blob/main/docs/performance.md).
2. **CPU load limit** was calibrated with FLUX.2 klein and FLUX 3 at 512 × 512. The other models use the same limit.
   [How it was chosen](docs/adr/0002-measurement-design.md#keeping-it-clean)
3. **Siliconed** has no adapter. It needs a documented way to quit it safely and to use its queue alone.
   [Findings](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/M9-siliconed.md)
4. **Draw Things, ComfyUI** and ratings of image quality are possible later work.
5. **Host checks.** With the default `refuse` policy, a completed block still counts if the check afterwards fails.

## Milestones

| Result | Date |
|---|---|
| First trial with MFLUX and Diffusers (G2) | 2026-12-05/06 |
| Runner, suites, schedule, host checks, Engine adapter, reports | 2026-12-07 |
| MFLUX and Diffusers adapters, Z-Image rules (M7), evidence export | 2026-12-08 |
| Engine 0.4 and 0.5, full models only, Qwen Turbo and FLUX 3 | 2026-12-29/30 |
| Other processor load, Engine 0.6 and the Swift Engine 0.7 | 2026-12-30/31 |

[The full plan up to 0.7.0](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/PLAN.md) keeps the assignments, decisions and candidate commits.
