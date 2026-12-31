# Session provenance

## 2026-12-30 — M19 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  requested M19 on `m/M19-engine-0.6` from `9689442`. Workflow inputs
  were `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Benchmark inputs included AGENTS.md, the requirements, PLAN and the M15
  implementation and review history, README, CHANGELOG, ADR 0001, adapter,
  report and export documentation, suites, vendored contracts, the Engine
  adapter, runner, reporting code and tests.
- Public Engine inputs were read from `main` at
  `4438be3b634529b1b35c98d6256def7fee765b72`. They comprised README,
  CHANGELOG, the schema README, revision 1 schemas and JSON fixtures,
  the evidence fixtures and payload, the revision 2 evidence schema and
  `docs/validation/P8-z-image-terminal-step.md`.
- All 21 revision 1 schemas and 20 of the 21 published JSON fixtures
  matched byte for byte. The IPC request fixture keeps the earlier local
  bytes because the upstream addition contains a synthetic absolute export
  path. The upstream file's SHA-256 is
  `9ffb3b83eb4b9f558f8d45fc247cc0ab56e1da39e45c170773cb47f021111215`.
  The shared evidence payload and revision 2 evidence schema and fixture
  also matched. [Vendor manifest](../../schemas/engine/v1/SHA256SUMS)
- Z-Image progress and timing samples were authored in the existing
  Benchmark stand-in from the documented evaluation counts. No research
  handoff, research workspace or Engine implementation source was accessed.
  Verification used CPU-only test binaries and isolated fixture roots,
  with no Engine binary, GPU or model cache.

## 2026-12-30 — M18 test follow-up

- Codex continued as implementer/tester from `aff6878`, using Claude’s
  recorded calibration and live check in PLAN.md and the calibrated suite
  files. Stand-in verification used Benchmark fixtures and controlled shell
  load. No Engine binary or GPU workload ran, and no research handoff or
  provider source was accessed.

## 2026-12-30 — M18 implementation

- Role was Codex implementer/tester (IMPLEMENTATION). The decision owner
  requested M18 on 2026-12-30. Sandbox work used `m/M18-cpu-load` from M17
  commit `35c8e82`. Workflow inputs were `brampf-develop-project`,
  `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Project inputs included the instructions, requirements, plan, README,
  changelog, report and export contracts, ADR 0001, adapter lifecycle and
  process code, runner, reporting, schemas, tests and retained stores
  copied for offline replay. Public platform inputs included the Mach and
  libproc declarations exposed by the locked libc dependency and the
  macOS tick rate and counter observations. A public search surfaced an
  excerpts of the operating system's host-statistics counter units and cache
  behavior.
- No research handoff or fixture was consumed. No handoff hashes apply.
  No research workspace, Engine implementation source, provider source
  or model store was opened. Verification used SDK interfaces, Benchmark
  stand-ins, injected observations and offline copies of retained records.

## 2026-12-30 — M17 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved M17 on 2026-12-30. Sandbox work used `m/M17-flux3-versions`
  from `48f5d8c`. Workflow inputs were `brampf-develop-project`,
  `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Benchmark inputs included instructions, requirements, PLAN, README,
  changelog, adapter/report/export docs, ADR 0001, the M16 branch diff and
  Turbo suite and thresholds, the Engine adapter, PNG decoder and stand-in,
  runner, reporting, vendored protocol, and copied retained run stores.
- Public Engine inputs at `v0.4.0`
  (`1d6b8f7908884b50764bee6fb4c0b55e7fd09884`) and `v0.5.0`
  (`785855e4557a4b6fcb318671d64bdc9f2f7bb754`) were accessed with
  `git show`. These included the READMEs, public protocol and export
  schemas, the two release notes, P6 FLUX 3 validation and ADRs 0027, 0028,
  0034 and 0037 where present. One incidental line count used the working
  tree's public README. Its text was not surfaced or used.
- Claude's read-only handoff comprised two consecutive FLUX 3 jobs per
  release in fresh daemons. Stand-in documents use the observed protocol
  shapes with synthetic stage times, memory values and solid RGB PNGs.
  Captured images, identities and raw result files remain workspace-only.

  | Handoff file | v0.4.0 SHA-256 | v0.5.0 SHA-256 |
  | --- | --- | --- |
  | `caps.json` | `2aaeab481133063f5bbbe898936cb1385ec69bd5c90b2cbb6111b70e99f536bd` | `c164bd85ce6d77ae6395e12c827503a7ec2a83a9aa270d6498ec369fd7aeb415` |
  | `list0.json` | `58b9ba6f62236fee9c157902bcf46894dfa9c14015396ef6b5f85bf90a295b55` | `307fbd9572810e04a72fb544927243a134202a785f72b101c53936182cd48f90` |
  | `list1.json` | `817712e61fa9fc381e1b0d0292e7023f5f19fc848dee6d258f95742aabba0705` | `12a2803afdb2846d540bcf8501108143a4af406191a07d40ce6ecb0378609c0f` |
  | `list2.json` | `817712e61fa9fc381e1b0d0292e7023f5f19fc848dee6d258f95742aabba0705` | `12a2803afdb2846d540bcf8501108143a4af406191a07d40ce6ecb0378609c0f` |
  | `gen1.json` | `543d15b0c164e296581746854d3d4a18762c7bed8f47db9e34bb7ccedc715cbe` | `5a270d893d5bbb4e673a8b73ac09514cd7606678d432be8c840f81f4b25efb7f` |
  | `gen2.json` | `d98916e20d74b5682d5ec19dae70224a3743b78472e94e9f52550b93dd4a1932` | `1ba56487d82b123bad60fa9be1b5c4286a95da563918958ecbc558102bdc73e4` |
  | `req.json` | `48d9336d3d6906097a019e20930e17de9535f17c97a01f5fff055ee23227611f` | `48d9336d3d6906097a019e20930e17de9535f17c97a01f5fff055ee23227611f` |
  | `image.png` | `e47a289e29a12f3d898fc5f9a3fbb5f061696ca9393eb7c81da975819586d193` | `59a37c902172e09439ae7579a952b06254d1b158a391cec0ddd4fa38155dc89d` |
  | `start.json` | `93d8ec91e4bc39d545d034095da89b1355e7c4b02a033e72ec66206efb864318` | `2182f9e1e5881f83155961b24b875c25b2dc9aaf0cdd352d564afca2daa6708f` |


- Verification used Benchmark-owned stand-ins and read-only replay on
  copies. No research corpus, Engine implementation source, actual model
  store or Hugging Face cache was accessed. No Engine binary or real
  provider ran.

## 2026-12-30 — Engine allocator cache metric fix

- Role: Codex implementer/tester (IMPLEMENTATION) on
  `fix/engine-cache-metric` from `a4ce645`. Inputs were the decision
  owner's bug report, Benchmark instructions and workflow guidance,
  requirements, plan, README and changelog, export and provenance docs,
  Engine adapter and stand-in, runner measurement and reporting code,
  and vendored evidence and run schemas.
- The [sanitized Turbo capture](../../tests/fixtures/engine/qwen-turbo.json)
  from Engine v0.5.0 (SHA-256
  `056d3582fa2bf23f6e1d7515ad0fdd588cc37f8ca0d0f1339aa0fdaab9f259d6`)
  supplies `mlx_cache_bytes` in both terminal results. The owner
  identified it as the end-of-job allocator cache across Engine releases.
  The evidence schemas accept identifier strings for metric names.
- Verification used the stand-in and repository fixtures. No research
  corpus, Engine source, GPU, Engine binary, or real model cache was
  accessed. No accidental source exposure observed.

## 2026-12-29 — M16 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved M16 on 2026-12-29. Work used `m/M16-qwen-turbo` from
  `36f6a993` in the sandbox. Workflow guidance came from
  `brampf-develop-project`, `brampf-develop-rust` and
  `brampf-toolchain-cargo`.
- Benchmark inputs included project instructions, PLAN, requirements,
  README and changelog, adapter and reporting docs, ADR 0001, suites,
  thresholds, Engine adapter and stand-in, runner and reporting source,
  vendored contracts, and copied retained run stores.
- Public Engine inputs at `v0.5.0`
  (`785855e4557a4b6fcb318671d64bdc9f2f7bb754`) were read with
  `git show v0.5.0:<path>`. They were README, the revision 2 evidence
  bundle schema, the 0.5.0 release notes, P7 repeat job validation and ADRs
  0036 and 0037. Benchmark used its pinned copies of the revision 1 CLI
  schemas.
- Reviewer handoff comprised two captured Turbo jobs in one Engine daemon.
  The fixture projects the Turbo inventory, capabilities, effective settings
  and selected observations, and pairs them with a synthetic solid PNG.
  No captured image, build identity, unrelated models or local identifiers
  were included. [Stand-in fixture](../../tests/fixtures/engine/qwen-turbo.json)

  | Handoff file | SHA-256 |
  | --- | --- |
  | `caps.json` | `c164bd85ce6d77ae6395e12c827503a7ec2a83a9aa270d6498ec369fd7aeb415` |
  | `list0.json` | `307fbd9572810e04a72fb544927243a134202a785f72b101c53936182cd48f90` |
  | `list1.json`, `list2.json` | `da27e11123142c6de2b73481345d883c1d4476c095af43c9730702e5b99e44b4` |
  | `gen1.json` | `448efa013703422b838e5552a098003b76c2f64359bbd57a1cc64afc827c4969` |
  | `gen2.json` | `73fef5351f94a80040ca29f5607a07ccce2de82a866496070dc71f3e5da9bb27` |
  | `req.json` | `35b33727d69932920ff5f85e90a480658fdbc97c60478217c375448b85fdb296` |

- No research corpus, Engine implementation source, actual model store or
  Hugging Face cache was accessed. No Engine binary or real provider ran.
  No accidental source exposure observed.

### M16 review follow-up

On 2026-12-30 the same implementation session used Claude's version-range
finding, the existing adapter and stand-in, and the M16 candidate
documentation. The regression reproduced admission of Engine 0.6.0 with
the original stand-in candidate. The follow-up used no new Engine inputs
or live runs.

## 2026-12-29 — M15 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved M15 on 2026-12-29. Work used the primary checkout on
  `m/M15-engine-0.5` from `b0df315`, in the sandbox.
- Benchmark inputs were the project instructions, plan, requirements,
  changelog, adapter and reporting documentation, checked-in suites and
  tool sources, Engine adapter and stand-in, runner and reporting source,
  and vendored schemas and fixtures. Workflow guidance came from
  `brampf-develop-project`, `brampf-develop-rust` and
  `brampf-toolchain-cargo`.
- Engine inputs were public interfaces at `v0.5.0`
  (`785855e4557a4b6fcb318671d64bdc9f2f7bb754`), accessed with
  `git show v0.5.0:<path>`: README, changelog, ADR 0035, release notes,
  schema README, and published revision 1 schemas and JSON fixtures.
  The vendored IPC request fixture still omits the upstream artifact export
  example with a synthetic absolute destination, as in M13. The existing
  evidence payload stays in place. [Vendor hashes](../../schemas/engine/v1/SHA256SUMS)
- Tests used Benchmark-owned stand-ins and fixtures. No research handoff
  or handoff hashes. No research corpus, Engine implementation source,
  real model store or Hugging Face cache was accessed. No Engine binary
  or real provider ran. No accidental exposure observed.

## 2026-12-29 — M14 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved BF16-only model trials on 2026-12-29. The sandboxed session used
  `m/M14-full-models-only` from `3f4adb3`.
- Inputs were Benchmark project instructions, plan, requirements, adapter
  and reporting documentation, Benchmark code, checked-in suites,
  thresholds and fixtures, validation records, and retained run evidence.
  Workflow guidance came from `brampf-develop-project`,
  `brampf-develop-rust` and `brampf-toolchain-cargo`.
- The Engine contract inputs were Benchmark's existing v0.4.0 pin and
  vendored contract data. No new handoff or handoff hashes. No research
  corpus, Engine checkout, provider source, model store or Hugging Face
  cache was consulted. No GPU or real provider ran. No research exposure
  observed.

### M14 review follow-up

- Claude requested a maintained regression for historical u8 evidence.
  The implementation session used the checked-in Benchmark revision 2 run
  fixture, BF16 suite templates and historical threshold files to construct
  two synthetic runs in one temporary store. The regression reads, reports
  and compares those records and verifies that resume refuses u8 before
  provider access. No provider binaries, model stores, caches or external
  sources were used.

## 2026-12-29 — M13 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved M13 (“Benchmark umstellen”). Primary checkout,
  `m/M13-hugging-face-cache` from `dd966a3`, sandboxed.
- Benchmark inputs: `AGENTS.md`, `PLAN.md`, requirements, README,
  changelog, adapter and report docs, Engine suites and thresholds, adapter,
  runner and reporting source, stand-ins, fixtures and retained run evidence.
  Workflow guidance came from `brampf-develop-project`,
  `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Engine inputs were public documentation and contract data at
  `v0.4.0` (`1d6b8f7908884b50764bee6fb4c0b55e7fd09884`), read
  with `git show v0.4.0:<path>`: README, changelog, ADR 0031,
  schema README, and published revision 1 schemas and JSON fixtures.
  The IPC request fixture retains the previous examples to avoid
  adding a synthetic absolute export path. The existing evidence
  fixture payload is unchanged.
  [Manifest](../../schemas/engine/v1/SHA256SUMS)
- Tests used Benchmark-owned stand-ins and stored Benchmark evidence.
  No research handoff or handoff hashes. No research files, model store,
  Hugging Face cache or Engine implementation source was read.
  No Engine binary or GPU workload ran. No accidental exposure observed.

### M13 review follow-up

- The reviewer committed the initial candidate as `c0a027b` and reproduced
  the 92 pure-tier tests. Review inputs were Claude's reported Engine 0.4.0
  Klein runs, the Benchmark candidate and the permitted v0.4.0 schema
  README and ADR 0031 sections on verification and receipts.
- The sandboxed follow-up used stand-ins to verify run-scoped receipt
  copies, fresh verification on resume, private receipt modes, missing
  receipts and probe-only deadline changes. It used saved Benchmark
  evidence for read-only replay. No Engine binary, provider or GPU workload
  ran. No cache, model store, research input or Engine source was read.

## 2026-12-14 — M12 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). The decision owner
  approved M12 on 2026-12-14 ("Start M12"). Work used the primary checkout,
  branch `m/M12-quantized-workloads` from `f82625d`, sandboxed and CPU-only.
- Inputs: `AGENTS.md`, `PLAN.md`, benchmark requirements, README, changelog,
  adapter and report contracts, existing pinned suites and thresholds, and
  Benchmark code, fixtures and stored evidence. Workflow guidance came from
  `brampf-develop-project`, `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Engine public interface inputs at
  `75953cb3457dc34d1b7b02c6c81bf8a97a45828e` were the README's 8-bit
  conversion and generation section and `capabilities.schema.json`,
  `generation-request.schema.json` and `generation-result.schema.json` under
  `schemas/v1/`. The three schemas were byte-identical to the vendored
  Benchmark copies. [Manifest](../../schemas/engine/v1/SHA256SUMS)
- MFLUX inputs were the versioned public package description, public CLI
  quantization documentation and Benchmark's G2 metadata fixtures. The two
  installed generation commands were queried with `--help`. Both stopped
  during Metal initialization in the sandbox before emitting help. No
  generation, installs or model downloads ran.
  [MFLUX 0.24.0](https://pypi.org/project/mflux/0.24.0/) · [CLI quantization](https://github.com/mflux-community/mflux/blob/main/src/mflux/models/common/README.md#quantization)
- Tests used Benchmark stand-ins and scripted host observations. Read-only
  replay used saved G8a Klein and Z-Image and M6 external and practical
  records. No research handoff or handoff hashes. No research corpus,
  provider implementation source, model store or real Engine binary was
  opened. No accidental source exposure observed.

### M12 review follow-up

- The same implementation session used the reviewer's findings for
  `8e99177` and the saved Klein smoke run as read-only evidence. The
  reviewer confirmed MFLUX's `--quantize 8` help output and observed both
  providers' effective settings on a real run. The same-build trade-off
  had stopped at the identical-daemon check. Both Engine blocks in the
  saved run recorded measured lifetime physical footprint. The smoke run
  had no pre-measurement threshold commitment.
- Added pure-tier coverage for the same-build BF16/u8 pair, both wall-time
  pairings and block footprint comparisons. The stand-ins use synthetic
  stored counters to exercise lifetime-max verdicts and the sampled-peak
  fallback independently of sandbox counter availability. The
  implementation session ran no real provider or GPU workload.

## 2026-12-08 — M11 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). M11 approved by the
  decision owner. Sandboxed and CPU-only, on `m/M11-z-image-verdicts` from
  `50ffc61`.
- Inputs: `AGENTS.md`, `PLAN.md`, benchmark requirements, README, changelog,
  M7 and G2 validation notes, report and Z-Image adapter contracts, existing
  Engine build suites and thresholds, and the runner, adapters and test
  fixtures in this repository. Workflow guidance came from
  `brampf-develop-project`, `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Read-only evidence: copies of the five M7 runs listed in PLAN and the G8a
  Z-Image study `ecf8259560938fb32114fff5e9a8d60a`. Also read the G8a Klein
  record `07dbb63b689ced4fb8471f720a19d0d3` for context. Budget estimates
  use the stored Engine phase observations identified in the thresholds file.
- No research handoff or handoff hashes. No research workspace, Engine
  checkout, model store or third-party provider source was opened.
  No accidental source exposure observed. Runtime tests used only
  Benchmark-owned mocks, stand-ins and scripted host observations.

## 2026-12-08 — M10 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). M10 approved by the
  decision owner. Primary checkout, branch `m/M10-g7a` from `1563274`,
  sandboxed and CPU-only.
- Public Engine files read at `7c7e9c50c7695f638a5f6112ca06738cbc6f42a1`:
  `README.md`, `schemas/README.md`,
  `docs/adr/0007-evidence-and-persistence.md`,
  `docs/adr/0008-lifecycle.md`,
  `schemas/v2/evidence-bundle.schema.json`,
  `tests/fixtures/contracts/evidence/revision-2.json`,
  and `tests/fixtures/contracts/evidence/outputs/notes.txt`.
- Under `schemas/v1/`, the files read were `build-identity.schema.json`,
  `capabilities.schema.json`, `client-hello.schema.json`,
  `daemon-status.schema.json`, `daemon-transition.schema.json`,
  `evidence-bundle.schema.json`, `generation-request.schema.json`,
  `generation-result.schema.json`, `ipc-request.schema.json`,
  `ipc-response.schema.json`, `job-event.schema.json`,
  `job-snapshot.schema.json`, `job-submission.schema.json`,
  `job-transition.schema.json`, `model-manifest.schema.json`,
  `model-transition.schema.json`, `server-hello.schema.json`, and
  `structured-error.schema.json`. The refresh diff also compared the
  schemas at the prior vendor revision `deb3d23` and the G7a merge's first parent.
- Under `schemas/fixtures/`, the files read were `build-identity.json`,
  `capabilities.json`, `client-hello.json`, `daemon-status.json`,
  `daemon-transition.json`, `evidence-bundle.json`,
  `generation-request.json`, `generation-result.json`, `ipc-request.json`,
  `ipc-response.json`, `job-event.json`, `job-snapshot.json`,
  `job-submission.json`, `job-transition.json`, `model-manifest.json`,
  `model-transition.json`, `server-hello.json`, and `structured-error.json`.
  The copied contracts and fixtures are hashed in the
  [revision 1](../../schemas/engine/v1/SHA256SUMS) and
  [revision 2](../../schemas/engine/v2/SHA256SUMS) vendor manifests.
- Workflow inputs were `brampf-develop-project`, `brampf-develop-rust` and
  `brampf-toolchain-cargo`. Automated checks used synthetic data and
  Benchmark-owned stand-ins. Stored M4 and M6 run records and PNGs were read
  for export validation with the Benchmark store reader, read-only SQLite
  queries and PNG chunk inspection. No real Engine
  executable ran. No model store, provider source, Engine implementation or
  research workspace was opened. No separate research handoff or accidental
  exposure.

## 2026-12-08 — M9 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed on
  `spike/m9-siliconed` from `45ef93d`. The 2026-12-07 go-ahead covers the U4
  spike. Live contact is reserved for the reviewer after direct confirmation.
- Project inputs read: supplied AGENTS.md, the G2 entry, milestone rules,
  M7/M9 and U3/U4 portions of PLAN.md, README, the Unreleased CHANGELOG
  excerpt, this ledger, requirement IDs and lifecycle excerpts, the G2
  capability matrix, digest and gate excerpts, and M7 policy excerpts. Also
  consulted `.gitignore`, M7 policies and lock-path references, the host
  policy and cooperating-lock excerpts, the four Siliconed help invocations
  and path in `drafts/g2/probe-providers.sh`, the Cargo workspace/toolchain
  configuration, and the macOS `lockf` and `memory_pressure` manual pages and
  `mdls` and `sips` command help. Workflow inputs were
  `brampf-develop-project/SKILL.md`, `brampf-toolchain-cargo/SKILL.md` and
  the Cargo skill's command reference.
- Raw G2 inputs under `artifacts/g2/providers-unsandboxed/` were the stdout,
  stderr and matching rows of `exit-codes.tsv` for `siliconed-help`,
  `siliconed-add-help`, `siliconed-contract-help`, `siliconed-models-help`
  and `siliconed-helper`. No separate research handoff or fixture was received.
- No live provider command, Siliconed bundle or container access, Library
  access, GPU run, or research-workspace/provider-source access occurred.
  Probe checks used Benchmark-owned stand-ins and a synthetic PNG. No
  accidental exposure observed.

### M9 review round 1 continuation

- The reviewer supplied approval of probe `2417f17`, the user's confirmations
  and scope interpretation, and the read-only run directory
  `artifacts/m9/reference-20261208T080410Z`. The specific files consulted are
  recorded by name and digest in the
  [M9 evidence manifest](../validation/M9-siliconed.SHA256SUMS).
- Repository inputs were the M9 draft validation, PLAN and ledger, README and
  CHANGELOG excerpts, the G2 identity and capability excerpts, the BEN-007
  requirement, the M7 policy and workload excerpts, the Z-Image adapter note
  and inventory pin, and a Benchmark host-policy excerpt.
- The implementation session rechecked the PNG hash and dimensions, the
  queue replies, and the metadata deltas from retained evidence. It did not
  run a live provider command, access Library state, inspect the application
  bundle or research corpus, or change raw reviewer evidence.

## 2026-12-08 — M8 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed, CPU-only, on
  `m/M8-export` from `a1ca7b1`. The user authorized M8 on 2026-12-07.
  Work was confined to the M8 worktree and temporary output directories.
- Project inputs included the supplied AGENTS.md, PLAN.md in full, README,
  CHANGELOG, the requirement baseline, this session ledger, the Cargo and
  toolchain configuration, the existing CLI, suite, store, record and
  measurement code, the Engine adapter contract, and Benchmark-owned
  stand-in tests. Workflow inputs were the `SKILL.md` files for
  `brampf-develop-project`, `brampf-develop-rust` and `brampf-toolchain-cargo`.
- Engine checkout files read at the supplied public-interface revision
  `deb3d234567fc6231f57396a7324814ff584d661`, all relative to that checkout:
  - `README.md` SHA-256 `49bcbf878c78fe4033343d3fe30e4de7300b7007590bf00a6b88eac1db4497b4`
  - `docs/adr/0001-local-ipc-and-cli.md` SHA-256 `668937cf4dbfae4282c29c23329a8d5d0c7b285dc5f5da5bc3821d5db08988e5`
  - `docs/adr/0006-schema-conformance.md` SHA-256 `4a5c9711cb8c2516be9b8ba9880d162ee9635366cda08d3e804fef0c432ee027`
  - `docs/adr/0007-evidence-and-persistence.md` SHA-256 `82f4313152bdf02dc639b2d36c383af4e81bb06b3fb04554ad8e4375f712a77a`
  - `schemas/v1/evidence-bundle.schema.json` SHA-256 `5054ba072a8e6c227d80b66e163333b959b991aea6011358d1b420a6860585a8`
- The Engine ADR directory was searched for the published MCP reader and the
  schema directory was listed for new evidence fixtures. The permitted
  interfaces identified no released reader and no additional fixture files.
  The production schema is byte-identical to the existing vendored copy.
  Tests consumed the vendored Engine inputs identified by the existing
  [SHA-256 manifest](../../schemas/engine/v1/SHA256SUMS), including
  `fixtures/evidence-bundle.json` and `fixtures/evidence/outputs/notes.txt`.
  The manifest and Engine contract copies are unchanged.
- Read-only replay used the user-specified M4 Engine Klein store and M6
  two- and three-provider run records. No real run data entered Git.
  Pure-tier checks used Benchmark-owned fixtures and stand-ins. No Engine
  binaries, real providers, GPU work or model stores were used. No research
  corpus, provider source or excluded Engine files were opened. No new
  research handoff or accidental exposure.

### M8 review round 1 continuation

- Claude committed the initial worktree as `309bb0a` and supplied the B1 and
  N1 findings with pure-tier and stored-data results. The same implementation
  session continued on `m/M8-export` in the primary checkout at the user's
  direction.
- Inputs were the reviewer handoff, the affected Benchmark exporter, suite
  parser and existing Engine stand-in tests, and the same user-specified M4
  and M6 records for read-only replay. No new Engine checkout files or
  research inputs were read. No real providers, GPU work or model stores
  were used.

### M8 integration continuation

- Claude approved `adc37f0` on content. This implementation session
  integrated `main` at `da78097` into `m/M8-export`, using the reviewer
  handoff, merged Benchmark CLI and schema code, and existing tests. The
  smoke checks read the saved M4 run and a copy of the M7 study records.
  No new Engine checkout files, research inputs, model stores or real
  providers were used.

## 2026-12-08 — M7 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed pure tier on
  `m/M7-z-image-recovery` from `11a1002`. M7 go-ahead was given 2026-12-07.
- Inputs: supplied AGENTS.md, full PLAN.md, README, change log, this ledger,
  the G2 validation, M4–M6 adapter contracts, existing suites, Cargo workspace,
  Benchmark adapter, host, execution, store, reporting and stand-in code, and
  checked-in Engine revision 1 schema and fixture copies. Workflow inputs were
  the brampf Rust development and Cargo skills.
- G2 handoff below consumed metadata and declared machine-readable outputs
  under ignored `artifacts/g2/`. The only draft excerpt read was the
  benchmark-owned G2 runner's MFLUX launch flags. No research workspace,
  provider source, Engine checkout, model store, Hub cache or venv was opened.
  No GPU, real provider, workspace GPU lock or system settings were used.
  New runtime tests used injected host snapshots, owned stand-ins and
  temporary paths. No accidental exposure observed.
- Raw G2 handoff hashes and sanitization:

  | G2 input relative to `artifacts/g2/` | SHA-256 | Retained data |
  | --- | --- | --- |
  | `z-image-verified-files.json` | `437adf341f541dcedce85963270beb579021f3d298afc1b307ba05bd68eb19f7` | Copied byte-for-byte to `schemas/providers/z-image-turbo-g2-inventory.json`. Contains only public repository/revision, relative filenames, byte counts and hashes. |
  | `providers-unsandboxed/mflux-generate-z-image-turbo-help.stdout` | `50a79df15fe63c98dbec2dae374ee4116ec3b54913a7dec4d57b1f52b34c0248` | Consulted public options, no transcript copied. |
  | `providers-unsandboxed/diffusers-api.stdout` | `aa8f3f5ffcdae72a2e94086f9ee0571a1d753591555dc609f6ce58a27bb5267d` | Consulted public pipeline signature, no transcript copied. |
  | `smoke-z-image/mflux-smoke/image.metadata.json` | `1cd1e62cc0d8293f9b54220d327879d65d147cf62bb41ecba82257b4023a31d0` | Kept contract fields, substituted `SNAPSHOT` for the absolute path and removed timestamp and timing. Fixture SHA-256 `0f765f778f05ef20415f8e60bd3f493dcb606c5cf60cd92bce87afd4c7df4d7b`. |
  | `smoke-z-image-diffusers/diffusers-smoke/stdout.txt` | `5f883261217f2f370cd2cd9d21831528804cc7a82f6e7d3276506ac4f750b575` | Selected result fields, dropped the extra scheduler configuration and added Benchmark result revision and provider version. Fixture SHA-256 `0c3854d6cea7f0aff5a4d7d403105e1a44fb4759c666877789826f572ab6fc70`. |

### M7 review round 1 continuation

- The reviewer approved tooling candidate `2645663` and supplied the user-confirmed
  reference-Mac evidence from release build `43efe3d`. Inputs were the five
  resolved suite records, their status codes, the run index and study tables in
  ignored `build/m7-review.zOsCrT`, the 30-second monitor in
  `build/m7-host-monitor.log`, the reviewer findings, and the published G2
  validation for the historical contrast.
- Original records were read only. The replay used a separate copy of the
  Benchmark run store under `build/m7-u3-replay.*`. All 34 admissions and
  recoveries passed the proposed numerical thresholds in the saved records.
  The evidence hashes, policy input and replay commands are in the
  [M7 validation](../validation/M7-z-image-recovery.md).
- N1 inputs were the existing Benchmark host and process-screen code, the
  recorded unreadable census observations, and the existing contract ADR.
  The regression injects partial and complete census results. This
  continuation used no providers, GPU, external model paths, venvs or system
  settings changes.

## 2026-12-07 — M6 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed pure tier on
  `m/M6-mflux-diffusers` from `1326c60`. The user authorized M6 on 2026-12-07.
- Project inputs read: supplied `AGENTS.md`, `PLAN.md` in full, README,
  CHANGELOG, the requirement baseline, this session ledger, the G2 validation
  document, the Engine adapter document and the existing Engine Klein suite.
  Code inputs were the Cargo workspace manifests and dependency names in the
  lockfile, the Rust toolchain file, adapter lifecycle, process, measurement,
  mock and Engine code, runner lifecycle, suite, store, CLI, record, host,
  environment and reporting code, the schema generator, reporting types,
  statistics and HTML renderer, and the M3–M5 test and Engine stand-in code
  relevant to the changed paths. Engine contract data was consumed through
  the checked-in schemas and fixtures under `schemas/engine/v1/`.
- Local workflow inputs read: the `SKILL.md` files for
  `brampf-develop-project`, `brampf-develop-rust` and `brampf-toolchain-cargo`.
- G2 raw inputs read under `artifacts/g2/`: `klein-verified-files.json`,
  `klein-summary.json`, `mflux.freeze.txt`, `diffusers.freeze.txt`,
  `uv.sha256.txt`, `observations.txt`, a lookup in `SHA256SUMS`,
  `providers-unsandboxed/mflux-generate-flux2-help.stdout` (selected options),
  `providers-unsandboxed/mflux-versions.stdout`,
  `providers-unsandboxed/diffusers-api.stdout`,
  `compare-klein/mflux-trial-1/image.metadata.json`, and
  `compare-klein/diffusers-trial-1/{stdout.txt,image.png}`.
  Directory listings established evidence locations.
- Draft input excerpts were limited to G2 CLI arguments and offline environment
  in `drafts/g2/run-workload.py` and `probe-providers.sh`, Diffusers call and result
  shape in `drafts/g2/reference-image.py`, and digest formats in
  `drafts/g2/check-snapshot.py`. Production adapters and the Python entry point
  were written in M6 and have no runtime dependency on drafts.
- No separate research handoff. No research workspace, Engine checkout,
  installed provider source, model cache or real model store was opened.
  No providers, setup tools or GPU workloads executed. Pure-tier evidence
  came from Benchmark-owned stand-ins, temporary locks and temporary data
  roots. No accidental exposure observed.
- Source paths, hashes and sanitization are recorded in the
  [M6 G2 input ledger](m6-g2-inputs.md).

### M6 review round 1 continuation

- The reviewer supplied B1 and N1, verified the recreated G2 environments
  against the pinned interpreter, launcher and freezes, and confirmed the
  G2 report figures. The implementation session used that account without
  opening the environments, Hub cache, provider code or real model stores.
- Implementation inputs were the affected repository host, process and suite
  code, schemas, tests, README, CHANGELOG and M3 host ADR, the installed macOS
  SDK resource header, Cargo's local libc declaration and Apple's published
  XNU CPU accounting reference. The latter was consulted to check the clock
  units for the already observed stand-in process delta.
  [Apple XNU CPU accounting](https://raw.githubusercontent.com/apple-oss-distributions/xnu/main/osfmk/kern/bsd_kern.c#L1182-L1198)
- All execution stayed at the sandboxed pure tier. CLI tests used temporary
  data and lock paths and Benchmark-owned idle and CPU-busy subprocesses.
  No providers or setup tools ran, and no system settings were changed.

### M6 review round 1 A1 addendum

- The decision owner selected temporary display and idle-system sleep
  assertions on 2026-12-07. Implementation inputs were the A1 review
  addendum, the existing worker lifecycle, host policy, suites, schemas and
  tests, and the installed macOS SDK's IOKit power management and Core
  Foundation headers. Tests injected assertion operations and observations.
  No real assertion, provider, Hub read or system-settings change was used
  in this implementation session.

## 2026-12-07 — M5 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed and CPU-only on
  `m/M5-reports-compare` from `589c557`. The user authorized M5 on 2026-12-07.
- Inputs read: this repository's instructions, full plan, requirements
  sections and IDs for M5, README, change log, provenance ledger, run store,
  CLI, measurement and record types, mock and Engine interface and fixture
  code, published build identity and generation-result schema copies under
  `schemas/engine/v1/`, benchmark suite and run fixtures and schemas, and the
  brampf development, Rust and Cargo skills.
- Read-only evidence input: M4 run `2cb3022b1d7679ff69d50650ab2b6bc1`
  and its referenced objects in `build/engine-klein-data`. Its stored images
  were assembled into a local HTML report. See the [M4 replay](../reports.md#m4-read-only-replay)
  for checks and local output paths.
- No separate research handoff or handoff hashes. No research workspace,
  Engine checkout, provider source, or real model store was opened. Only
  the external mock and Benchmark-owned stand-ins executed in tests.
  No accidental exposure observed.
- Review round 1 inputs were Claude's B1 finding, the affected code, tests
  and docs, and a read-only comparison replay against the same M4 evidence.
  The new regression reproduced the rejection of a byte-identical copy
  with newer timestamps on the original candidate.

## 2026-12-07 — M4 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed, CPU-only, on
  `m/M4-engine-provider` from `8f3c372`. The decision owner's go-ahead covers M4.
- Engine source revision: `deb3d234567fc6231f57396a7324814ff584d661`.
  Engine file contents read from that commit:
  - `README.md`
  - `docs/adr/0001-local-ipc-and-cli.md`
  - `docs/adr/0002-paths-and-permissions.md`
  - `docs/adr/0004-compatibility.md`
  - `docs/adr/0006-schema-conformance.md`
  - `docs/adr/0009-offline-flux-model-store.md`
  - `docs/adr/0011-local-flux-daemon.md`
  - `docs/adr/0012-flux-memory-and-seed.md`
  - `docs/adr/0015-two-model-serving.md`
  - `docs/validation/RESULTS.md` (G5c and G6c sections only)
  - `schemas/README.md`
  - All 18 `schemas/v1/*.schema.json` and 18 `schemas/fixtures/*.json`
    files, enumerated with their hashes in the
    [copy manifest](../../schemas/engine/v1/SHA256SUMS).
  - `tests/fixtures/contracts/evidence/outputs/notes.txt`, the synthetic
    artifact paired with the evidence-bundle fixture.
- The initial fixture lookup covered only `tests/fixtures/contracts/`.
  The reviewer corrected the input path to the published
  `schemas/fixtures/` corpus and authorized access to the whole
  `schemas/` directory. The continuation copied the contract data from
  the pinned commit and replayed selected cases using Benchmark-owned
  stand-in executables. The copied schemas, fixtures and artifact are
  enumerated by SHA-256. The Engine README identifies MIT for original code,
  and its schema guide identifies the fixtures as synthetic.
- No Engine source, research corpus or provider source was read. No Engine
  binary was executed. No GPU, Engine model store or shared GPU lock was used.

### M4 review follow-up

- The same implementation session used Claude's B1 finding and the existing
  adapter, run records and stand-ins to add the census fallback for
  read-only daemon measurements. No additional Engine files were read.
  The detached fixture reproduced the missing identification before the fix.
- The same implementation session used Claude's B2 finding and re-read the
  public CLI section of the same pinned Engine `README.md`. A stand-in
  requiring a live daemon reproduced the reported stopped-daemon error
  against the earlier adapter. Probe lifecycle and refusal were then
  verified with stand-ins. The real-tier evidence came from the reviewer.
- The same implementation session used Claude's B3 finding and the vendored
  generation-result schema to check the effective-settings mapping.
  Stand-ins reproduced both rejection of uniform weights under the reported
  component names and acceptance of a mixed list with a matching first component.
  No additional Engine files were read.

## 2026-12-07 — M3 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed, CPU-only, on
  `m/M3-measurement-host` from `6d7dcb3`. The decision owner's go-ahead covers M3.
- Project inputs read: `AGENTS.md`, all of `PLAN.md`, requirements revision
  1.0, README, CHANGELOG, the G2 host screening description, benchmark
  contract ADR 0001, mock adapter documentation, M1/M2 workspace code,
  tests, schemas, fixtures and this session log.
- Workflow inputs read: `brampf-develop-project`, `brampf-develop-rust` and
  `brampf-toolchain-cargo`. Platform inputs: installed SDK declarations
  and system manual pages for macOS process, wait, resource, sysctl, IOKit,
  time and lock APIs. Local black-box probes used an owned trivial child
  and read-only kernel/IOKit queries. A web search for platform API
  documentation incidentally returned XNU source excerpts. The source
  pages were not opened and the implementation used the installed SDK
  declarations and observed behavior.
- No research handoff or fixture consumed, so there are no handoff hashes.
  M3 fixtures are repository-authored synthetic examples. No research
  workspace, sibling checkout, Engine files or external provider source
  was opened. No external provider or GPU was used. Tests used
  workspace-local temporary stores and lock paths.

### M3 review follow-up

- The same implementation session used Claude's B1 finding and the current
  runner, host tests and contract docs to correct post-teardown refusal.
  The two refuse regressions reproduced B1 before the fix. The compromised
  regression passed before and after the fix. The unsandboxed counter
  check remains pending in the reviewer session.

## 2026-12-07 — M2 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed, CPU-only, on
  `m/M2-suites-runs` from `29c6f01`. The decision owner's go-ahead covers M2.
- Project inputs read: `AGENTS.md`, `PLAN.md`, `README.md`, `CHANGELOG.md`,
  `.gitignore`, requirements revision 1.0, this session log, the M1 workspace
  code and tests, Cargo manifests and lockfile, and the mock adapter contract.
- Workflow inputs read: `brampf-develop-project`, `brampf-develop-rust` and
  `brampf-toolchain-cargo`, and the risk-based verification guidance.
  Platform input: the installed macOS SDK's public
  `gethostuuid.h` declaration. Cargo resolved and built the locked dependencies.
- No research handoff or fixture consumed, so there are no handoff hashes.
  Revision 1 fixture bytes and schemas were authored here using the M2 mock.
- No research workspace, Engine checkout, sibling worktree, provider source
  or third-party source was read. No external provider was run, queried or
  installed. No accidental exposure observed. Test stores and generated output
  used workspace-local paths.

## 2026-12-07 — M1 implementation

- Role: Codex implementer/tester (IMPLEMENTATION). Sandboxed, CPU-only, on
  branch `m/M1-workspace-mock` from `b34e74b`.
- Project inputs read: `AGENTS.md`, `PLAN.md`, `README.md`, `CHANGELOG.md`,
  `.gitignore`, requirements revision 1.0, and this session log.
- Workflow inputs read: `brampf-develop-project`, `brampf-develop-rust`,
  `brampf-toolchain-cargo`, project repository-setup guidance, and Cargo command
  guidance. Platform inputs were the installed macOS SDK declarations in
  `libproc.h`, `sys/proc_info.h`, and `sys/event.h`, plus a local owned-process
  probe of the public libproc and signal interfaces. Cargo resolved and built
  the locked dependencies.
- No research handoff or fixture consumed, so there are no handoff hashes.
  The mock protocol and implementation were authored in this session.
- No research workspace, Engine checkout, sibling worktree, provider source,
  or third-party source was read. No external provider was run, queried, or
  installed. No accidental exposure observed.

## 2026-12-05 — G2 implementation

- Role: Codex implementer/tester. G2 black-box feasibility on the reference Mac.
- Project inputs: `AGENTS.md`, `PLAN.md`, `README.md`, `.gitignore` and
  requirements revision 1.0 at base commit `8c3ea96`. Workflow input:
  `brampf-develop-project/SKILL.md`.
- Public interface inputs: installed application Info.plists, executable identity,
  `silicontrol` help and contracts, installed package help and public runtime APIs,
  Hugging Face model metadata at the revisions in the [G2 validation
  report](../validation/G2-providers.md), PyPI distribution metadata, and vendor
  documentation and release notes. Siliconed documentation was read at
  `9570379d2924803dc10d0b9a1c28832d7260a669`. MFLUX 0.24.0 public model
  READMEs were read at tag `v.0.24.0` pointing to
  `8a7fd0a486635f670ef90e02efe1c051ed3f133c`. Diffusers public pipeline
  docs were used as interface descriptions, with package 0.43.0 tracked to
  `423ab90580b2847998591669b8326f47b6d14d8b` and local probes to establish
  the installed API. Draw Things release articles were accessed on
  2026-12-05 and are linked in the validation report.
- Handoffs and hashes: no research handoff or fixture consumed. There are no
  handoff hashes. Raw local evidence has its own manifest.
- The session did not access the research workspace or open provider source
  files. An MFLUX failure traceback exposed incidental import lines from the
  package. Those lines were not used to derive implementation behavior or
  copied into the candidate. Independent provenance review is pending.

## 2026-12-05 — G2 unsandboxed continuation

- The decision owner disabled the Codex sandbox for this run to allow Metal
  and host inspection. The role remained Codex implementer/tester.
- The previous gate-stop candidate `a705dc07dc793c5da11f507e6c64eb8d163d83a3`
  was fetched from the verified local bundle into this checkout's `spike/g2`.
- The authorized write scope was the benchmark workspace and the Cargo and
  Hugging Face caches. The run did not change system settings.
- Inputs were the existing candidate and repository instructions, published
  provider help and API contracts, pinned Hub model inventories, and direct
  black-box observations. No research handoff or fixture was consumed.
- The continuation crossed midnight in Europe/Berlin. Runtime and evidence
  timestamps are stored in UTC. Public diagnostics emitted incidental warning
  and traceback lines, retained in raw logs. Provider source files were not
  opened, and those lines were not used to derive implementation behavior.

## 2026-12-31 — Engine 0.7 implementation

- Role: implementer and tester. Inputs were the decision owner's Engine
  0.7 interface and packaging facts, Benchmark requirements, project docs,
  Rust code, suites, tests and vendored revision 1 schema definitions.
- No research handoff, target source, research corpus or live provider access.
