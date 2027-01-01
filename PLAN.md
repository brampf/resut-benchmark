# Plan — Resut Benchmark

[Requirements](docs/requirements/Resut_Benchmark_Requirements.md) · [Roles and review](AGENTS.md) · [Changelog](CHANGELOG.md)

## Current state

Benchmark 0.7.0 is the first numbered release. It measures Resut Engine from 0.1 to 0.7,
MFLUX and Diffusers. The repository is public.

**Next:** hosted checks pass on the release commit, then the tag `v0.7.0` and the release page.
Both need the owner's approval.

## Open items

1. **Complete runs with Engine 0.7.** All five models still need a full run under the host rules. The
   published figures for 0.7.0 come from [described measurements](https://github.com/brampf/resut-engine/blob/main/docs/performance.md).
2. **CPU load limit** was calibrated with FLUX.2 klein and FLUX 3 at 512 × 512. The other models use the same limit.
   [Calibration](docs/validation/M18-cpu-load.md)
3. **Siliconed** has no adapter. It needs a documented way to quit it safely and to use its queue alone.
   [Findings](docs/validation/M9-siliconed.md)
4. **Draw Things, ComfyUI** and ratings of image quality are possible later work.

## Milestones

| ID | Result | Date |
|---|---|---|
| G2 | [Feasibility with MFLUX and Diffusers](docs/validation/G2-providers.md) | 2026-12-06 |
| M1–M3 | Runner, suites, schedule and [host measurement](docs/validation/M3-collectors.md) | 2026-12-07 |
| M4, M5 | Engine adapter, reports and comparisons | 2026-12-07 |
| M6 | MFLUX and Diffusers adapters | 2026-12-08 |
| M7 | [Host rules for Z-Image](docs/validation/M7-z-image-recovery.md) | 2026-12-08 |
| M8–M11 | Evidence export, Siliconed check, measurement lock, Z-Image comparisons | 2026-12-08 |
| M12 | 8-bit workloads. Retired on 2026-12-29 | 2026-12-14 |
| M13–M17 | Engine 0.4 and 0.5, full models only, Qwen Turbo and FLUX 3 | 2026-12-29/30 |
| M18 | [Notice other CPU load](docs/validation/M18-cpu-load.md) | 2026-12-30 |
| M19, 0.7 | Engine 0.6 and the Swift Engine 0.7 | 2026-12-30/31 |

The measurement rules are in [the design decisions](docs/adr/0002-measurement-design.md).
[The full plan up to 0.7.0](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/PLAN.md) keeps the assignments, decisions and candidate commits.
