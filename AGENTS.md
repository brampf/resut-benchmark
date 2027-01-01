# AGENTS.md — Resut Benchmark

A Rust command line tool (`resut-bench`) that compares local image generators fairly: Resut Engine 0.1 to 0.7, MFLUX
and Diffusers. It controls them from outside, only through their public interfaces.

## Read only what your task needs

| Task | Read |
|---|---|
| Any | This file and [PLAN.md](PLAN.md): current state and open items |
| How and why we measure | [Method](docs/method.md), [measurement design](docs/adr/0002-measurement-design.md) |
| Suites, run records, storage, exit codes | [0001](docs/adr/0001-benchmark-contracts-v1.md) |
| One program | Its page in [docs/adapters](docs/adapters/) |
| Reports, comparisons, limits | [Reports](docs/reports.md) |
| Conditions on the Mac | [Host policy](docs/host-policy.md) |
| Running a real comparison | [Comparisons](docs/comparisons.md) |
| Scope or acceptance | The matching IDs in the [requirements](docs/requirements/Resut_Benchmark_Requirements.md). Search for the ID, the file is long |
| How we work together | [Development process](https://github.com/brampf/resut-engine/blob/main/docs/development-process.md) |

These files describe the tool as it is. Older test records are only in Git. If documents disagree, the order is:
requirements, decisions, this file, everything else. Report the contradiction.

## Code map

| Path | Contents |
|---|---|
| `crates/runner` | The command, suites, schedule, host checks, storage, comparison |
| `crates/adapters` | One adapter for each program, process control |
| `crates/reporting` | Statistics and HTML reports |
| `crates/mock-provider` | A stand-in program for tests. Never released |
| `adapters/python` | Small scripts that call Diffusers from outside |
| `schemas` | Published formats, copies of the Engine's formats, pinned versions of other programs |
| `suites` | Ready-made comparisons. `suites/thresholds` holds the limits |

Names such as `g2` and `m7` in files and reports are old milestones. **G2** is the first trial of MFLUX and Diffusers on
5 and 6 December 2026. Its versions and results are still used for comparison. **M7** is the study behind the rules for Z-Image.

## Build and test

```sh
mkdir -p build
export CARGO_TARGET_DIR="$PWD/build/target"
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

These need no model and no Engine. [Single tests](docs/development.md). Runs with real programs are opt-in with `RESUT_BENCH_REAL=1`,
need the GPU lock and a quiet Mac, and take place only when the person at the Mac agrees.

## Roles

One role per session. Nobody approves their own work.

| Role | Does | Does not |
|---|---|---|
| Implementer | Writes the tool, tests and documentation | Open the source of a measured program, or research files |
| Reviewer | Checks a candidate against requirement IDs, runs real measurements, looks at the images | Edit product code |
| Owner | Decides on requirements, limits, merges, pushes, tags and releases | |

Add one short line per milestone to [sessions.md](docs/provenance/sessions.md).

## Rules

- **Independent.** No Engine code, and everything builds and passes without an Engine installed.
- **From outside only.** Adapters use documented commands and outputs. Error output is kept and never interpreted.
- **Fair.** All programs follow the same rules, including our own. Limits are fixed before a measurement and never loosened afterwards.
- **Honest.** A value that cannot be read is `unavailable`, never zero. Different kinds of memory are never mixed. Failed runs are kept.
- **Only own processes** may be stopped.
- **Rust.** Python only in scripts for other programs, each in its own environment under `build/`. MIT for original work. English everywhere.
- **Names:** `resut-bench`, `de.brampf.resut.benchmark`.
- **The user's Mac.** Do not change system settings. No silent model downloads, no weights in Git.
- **Output** goes to `build/`, raw recordings to `artifacts/`. Both are ignored by Git. Source only, no binaries.
- **Privacy.** This repository is public. Files, commits and pull requests contain no personal details, absolute local
  paths, host names, device identifiers, credentials, settings of local tools or names of unrelated projects. Chip, memory
  and macOS version are fine. Check every change for this before you commit.

## Deliver

1. Work on a branch: `m/<ID>-short-name` for milestones, `spike/<name>` for experiments.
2. Add real regression tests. Run `git diff --check`.
3. Update PLAN, CHANGELOG and the affected pages. Documentation describes what **is**. History belongs in the changelog and in Git.
4. Name the commit, the checks you ran and the ones you did not. Then ask for a review.
5. Merging, pushing, tags and releases need the owner's approval.
