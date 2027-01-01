# Who worked on what

This page sums up how Benchmark was written. The
[full log](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/provenance/sessions.md) up to 1 January 2027 has one entry per session.

| Role | Who | Work |
|---|---|---|
| Implementer | Codex sessions | Wrote Benchmark, its adapters, tests and most documentation |
| Reviewer | Claude sessions | Planned the work, reviewed each milestone and ran the real measurements |
| Decision owner | The project owner | Approved policies, real runs, merges and releases |

**What they used.** Benchmark treats every image generator as a closed box. The adapters are based on
public commands, published interfaces and observed behavior. The [adapter pages](../adapters/) name
them. The Engine's schemas are copies with a recorded version.

**What they did not use.** The entries record no access to the research files and no opened source
files of the measured programs.

## What did not go perfectly

- **G2:** error messages of the measured programs showed a few lines of their source. They were not used.
- **M3:** a web search for macOS interfaces returned excerpts of Apple's public XNU source. The pages were not opened, and the code uses the installed SDK.

**Limits.** The separation relied on instructions and records. What the AI models saw in
training is unknown.

## New entries

Add one line per milestone: date, role, version, inputs, and any handoff or exposure.

- 2027-01-01 · Reviewer. Shortened this log and the plan. No product code, no exposure.
- 2027-01-01 · Implementer on `0c80d72`, then reviewer. Gave two time-sensitive tests and their stand-in more time on slow machines. No handoff, no exposure.
- 2027-01-01 · Reviewer. Rewrote decisions, adapter pages and agent instructions to the current state, and removed old trial scripts. No product code, no exposure.
