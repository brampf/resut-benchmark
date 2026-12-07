# Changelog

## Unreleased

- Add the macOS Rust workspace and `resut-bench engines discover --json` and
  `resut-bench probe --provider mock`.
- Exercise per-invocation and resident provider lifecycles with an external
  development mock, per-phase deadlines, structured failures, and verified
  cleanup after failure or runner interruption.
- Add revision 1 TOML suites, provider instances, exact-byte digest pinning
  and persisted cyclic Latin-square schedules.
- Add a bundled SQLite run store with atomic content-addressed artifacts,
  quota enforcement, an exclusive runner lock and compatible resume.
- Add `validate`, `run`, `resume` and `runs list|show` for the development
  mock, with versioned suite and run schemas and fixtures.
- Move provider scratch away from installed binaries. Keep the writer lock
  and verified teardown active when the run CLI is interrupted.
- Record interrupted resident block attempts and restart them with fresh
  trial IDs, preserving the earlier trials and their exclusion status.
