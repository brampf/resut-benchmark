# Resut Benchmark
## Product requirements and engineering charter

| Field | Value |
|---|---|
| Document revision | 1.1 |
| Date | 2026-12-29 |
| Status | Product requirements baseline derived from consolidated baseline v1.2 |
| Product name | Resut Benchmark; claim: “Dreams made visible.” |
| Target platform | Native macOS on Apple Silicon; macOS 27 as initial development target |
| Reference system | Mac mini M5 Pro, 64 GB unified memory |
| License | MIT for original project code, subject to third-party license review |
| Language | English for all product artifacts and public interfaces |

## Relationship to Resut Engine

The interface assumptions below refer to **Resut Engine Requirements**, revision 1.0, path `docs/requirements/Resut_Engine_Requirements.md` in `brampf/resut-engine`.

- The optional Engine provider uses the public CLI and machine-readable contracts per Engine API-001 through API-008. The adapter uses the capability handshake per API-004, declares supported ranges and pins the compatible binary during each run. Available build identity and optional metrics are described by API-008 and OBS-009.
- Exports conform to the Engine-owned external evidence bundle schema and its published conformance fixtures per MCP-005, DAT-002, DAT-004 and DAT-005. Export and verification do not require an Engine install, checkout or MCP process.
- For Engine provider maintenance coordination, the optional adapter assumes the documented measurement lock under Engine REL-014. Its absence does not prevent runs with other providers.
- BEN-001 applies even when the Engine is absent. Providers are external processes or documented interfaces. Benchmark never links Engine code, requires MCP or shares a writable data store with a provider.

## 1. Purpose and product identity

Resut Benchmark is a standalone Rust CLI for controlled sequential comparisons of local image-generation providers. It owns measurement methodology, provider adapters, run evidence and reports.

Use **Resut** as the umbrella name and the product identifiers in section 13. “Dreams made visible.” reflects the dream-related naming inspiration and makes no claim about generated output or name exclusivity.

### 1.1 Normative vocabulary and provenance

MUST / MUST NOT are mandatory for the indicated scope; SHOULD is a preferred implementation principle, deviations require an ADR; MAY is optional. P0 = first complete release baseline; P1 = subsequent capability milestone; P2 = later, independently approved work. A gate is a prerequisite to the associated implementation or release, not evidence that feasibility has already been established.

Requirement IDs are stable. Each requirement below has an observable acceptance criterion. **C** = confirmed by the user or prior project decisions; **D** = derived specification detail proposed here; **G** = feasibility-dependent gate. Derived details are actionable defaults for technical design, not independently user-approved decisions. Changes to confirmed requirements require explicit approval; do not silently substitute another architecture or model.

### 1.2 Success criteria

- With the Engine absent, the runner launches one local provider at a time, retains evidence, and distinguishes incompatible workloads and missing metrics.
- An independently measured comparison covers at least two eligible providers for a common initial workload. Reports are portable and bundles conform to the published external evidence schema.
- The repository can be built, tested, versioned and published independently as an MIT-licensed source project with documented third-party obligations.

No absolute seconds-per-image, maximum resolution, memory ceiling, speedup ratio, or quality score is claimed before measured baselines. Numeric release thresholds must be frozen during the validation gates, before evaluating candidate optimizations.

## 2. Scope and release boundaries

P0 covers local providers, sequential controlled execution, regression and instrumentation comparisons, resumable raw evidence, offline reports and portable exports. Verify workload support per installed provider. Later provider candidates are listed in section 9.

## 3. System boundaries and architecture

The runner uses provider adapters with documented external interfaces, owns its run store and exports immutable bundles. Correctness reference implementations are isolated external tools. No writable data store is shared with a provider.

### Architecture requirements

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| ARC-001 | P0 | C | Benchmark MUST use Rust for runner, orchestration and CLI. *(rewritten for independence)* | Native arm64 build and successful external-provider generation workload. |
| ARC-002 | P0 | C | Benchmark MUST have its own repository and release cycle. Integrate with providers only through documented external interfaces. *(rewritten for independence)* | Build without sibling checkouts; fixture and real provider runs succeed with Engine absent. |
| ARC-006 | P0 | C | Benchmark MUST run natively on arm64 macOS without Rosetta and use local inference providers. Python MAY be used in isolated external reference tools and explicitly selected external adapters. *(rewritten for independence)* | Complete a provisioned offline run on the reference system; inspect distributed binaries and running child process tree. |

## 4. Engineering charter: clean room, licensing and decision records

Apply the clean-room workflow to provider integration and reference work. Use documented interfaces and independent black-box observations to establish adapter behavior.

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| GOV-001 | P0 | C | Separate research/specification and implementation roles. Implementation agents receive sanitized functional/mathematical specs and permitted reference artifacts, not target source code, translated code or copied implementation tests. | Document role, inputs, access boundaries, agent sessions, source revisions and handoff hashes. Review sample implementation history against allowed inputs. |
| GOV-002 | P0 | D | Research agents may inspect relevant source where lawful and authorized, but must not pass expressive code, line-by-line pseudocode translations, screenshots of source or copied comments to implementers. Prefer published specifications and executable black-box reference tests. | Clean-room input register and reviewed handoff; flag prior exposure and unresolved provenance; do not label a compromised process verified clean-room. |
| GOV-003 | P0 | C | Original Benchmark code MUST be MIT licensed. Third-party dependencies and model assets retain their licenses. Do not bundle weights by default or distribute material with incompatible terms. *(rewritten for independence)* | The repository has LICENSE, notices, dependency/license inventory and redistribution review for binaries; provisioned model records identify license and source. |
| GOV-004 | P0 | D | Maintain versioned source register, ADRs, requirements traceability, build/test evidence and change log. Cite upstream document revision or commit and access date when used. | Every substantial algorithm/optimization ADR cites specification or experiment; unresolved decisions explicitly recorded. |
| GOV-005 | P0 | C | Benchmark MUST support measurement before optimization and retain measured effects, reference and quality checks, and reproducible evidence for candidate assessment. *(rewritten for independence)* | Baseline and candidate commit, identical suite revision, results and explicit decision are recorded for a candidate comparison. |
| GOV-006 | P0 | D | Treat model and dependency licensing separately from code provenance; verify relevant license texts, notices, generated artifacts and any patent/usage restrictions before public release. | Release checklist signed off; unresolved material rights issue blocks release. |

A clean-room process is an engineering safeguard, not a guarantee of legal immunity or proof of non-infringement. Prior model training exposure cannot be reliably certified. Legal review is required if provenance or redistribution rights remain uncertain. Maintain physical/context isolation of agent sessions and do not give implementation agents the research source corpus. Public interface documentation and approved library APIs are permitted implementation inputs; the exact boundaries are recorded before implementation.

## 9. Benchmark product (independent CLI)

Benchmarking is intentionally not an interactive UI feature. It is an engineering workflow, not a simultaneous image-generation race. The runner must be usable with only external engines installed, and must not link to the Engine runtime or require MCP.

### 9.1 Provider adapters and lifecycle

Candidate providers: our Engine, Siliconed and MFLUX; an independent official/upstream reference implementation (e.g. Diffusers) is used for correctness tests. Add Draw Things/ComfyUI only as later adapter work. Do not assume all candidates support both models, precision matching, noise injection, warm residency or unattended operation. Verify actual installed release capabilities first. Siliconed is a priority feasibility target, not a guaranteed P0 adapter implementation. P0 requires an independently measured comparison between at least two distinct available providers for a common initial model, plus evidence-backed attempts for the other priority candidates. If fewer are automatable, stop at a documented gate rather than fake a comparison.

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| BEN-001 | P0 | C | Standalone Rust CLI, independent repository, no Engine code linkage or mandatory Engine installation. | Execute fixture and real external provider workload on machine without own Engine. |
| BEN-002 | P0 | D | Provider interface: discover, capabilities, preflight, start, load, warmup, generate, collect, unload, stop, verify termination; support per-invocation providers and persistent servers with documented lifecycle differences. | Mock adapter exercises all phases and failures; no assumption that cold/warm phases exist for all providers. |
| BEN-003 | P0 | C | Run one managed provider at a time under an exclusive benchmark lock. Check competing workloads, memory pressure, swap baseline and thermal state; isolate from unrelated inference. | Two runner instances cannot contend; next provider does not start until prior owned processes exit and recovery conditions pass. |
| BEN-004 | P0 | D | Manage only owned process trees; use explicit user-approved setup commands and timeouts; cleanup on cancellation/failure; refuse unsafe teardown of unrelated processes. | Simulated child hang and interruption leave no owned orphan; unrelated process unaffected. |
| BEN-005 | P0 | D | Preflight dependencies/model availability, license and configuration; separate provisioning time from measured execution. No silent updates, downloads, fallback settings or upgrades during measured runs. | Missing model/provider returns structured status; pinned binary/version and file digests captured. |
| BEN-006 | P0 | C | Versioned TOML suites with model identity, workload/prompt set, dimensions, seeds, steps, scheduler, precision, profiles, repetition/warmup policy, validation requirements and provider mapping. | Suite validates schema and digest; immutable copy retained with results; parameter mismatch detected. |
| BEN-007 | P0 | D | Capture effective settings, component weight provenance, tokenizer/scheduler/RNG differences and comparison category; support initial noise injection where provider allows. | Same nominal seed with different RNG is not declared numerical equivalence; unsupported capabilities recorded. |
| BEN-008 | P0 | C | Separate cold, warm and sustained execution; run full workload per provider, then teardown; measure repeated observations under controlled conditions and vary provider order across independent rounds to mitigate drift. | Result contains per-trial timestamps, warmup exclusions and order; unsupported warm runs flagged. |
| BEN-009 | P0 | D | Externally measure end-to-end wall time and available process/system memory for all providers regardless of telemetry; optionally ingest provider-internal data with explicit measurement boundaries. | Minimal build produces external metrics; missing counters are unavailable; sampled peak distinguished from exact peak. |
| BEN-010 | P0 | D | Persist raw trial results incrementally with status, failure reason, output hashes and provenance; resume compatible incomplete runs without overwriting finished trials. | Kill/restart benchmark; prior trials retained and no duplicate accepted trial ID. Environment changes trigger separate run/explicit invalidation. |
| BEN-011 | P0 | C | Produce machine-readable JSON and self-contained static HTML report (local embedded assets or portable bundle); no dedicated benchmark GUI. | Report works offline and shows aligned prompts/seeds, images, settings, distributions, missing data and comparability labels. |
| BEN-012 | P0 | D | Support regression and paired same-commit instrumentation comparisons; thresholds declared before candidate run. | CLI compares baseline/candidate, flags exceeded budget and rejects incompatible manifests; test exit status suitable for CI. |
| BEN-013 | P0 | D | Benchmark MUST export immutable evidence bundles conforming to the Engine-published external evidence bundle schema per Engine MCP-005. Validate supported versions and artifact checksums using Engine-published conformance fixtures. Export has no separate release cycle. *(rewritten for independence)* | Validate exports and checksums locally with fixtures, including unsupported or invalid inputs. A known export passes fixture exchange with a compatible reader, including Engine MCP when available. |
| BEN-014 | P0 | D | Store quality judgments separately from performance, permit blind pairwise review and optional evaluator outputs; no mandatory arbitrary aggregate score. | Report links images and raw judgments, evaluator identity/rubric/revision, no claim of quality based solely on a timing win. |

### 9.2 Comparison modes

| Mode | Preconditions | Interpretation |
|---|---|---|
| Numerical equivalence | Matched model components and weights, actual scheduler/timesteps, preprocessing, arithmetic policy and same initial noise tensor where stochastic inputs matter | Stage/output deviation compared with predeclared tolerances; if mismatch, not eligible |
| Controlled performance | Same model variant and matched generation workload/settings, reported precision; any remaining difference explicitly categorized | Compare speed and memory only within eligible workload classes |
| Practical performance/quality | Each engine's recommended configuration, identical requested prompts and output class where possible | User-oriented comparison; cannot claim identical computation |
| Regression | Identical suite and comparison class, controlled environment; intentional change isolated | Performance/quality change attributable only subject to confounders |
| Instrumentation overhead | Same commit, same dependency lock/toolchain and workload, variant feature changes isolated | Runtime and memory cost of collectors/MCP; no assumption of zero overhead |

A seed alone is insufficient for cross-engine numerical equivalence (REF-12). Use deterministic serialized latent/noise fixtures when possible. A different quantizer or scheduler must not be hidden under the same model label. For engines that expose only end-to-end output, report that limitation rather than fabricate per-stage metrics. If models share the brand name but differ in revision, distilled/base variant or conditioning components, they are not automatically equivalent.

### 9.3 Benchmark procedure and measurements

1. Freeze suite revision, provider binaries, model manifests, environment and acceptance policy. Pre-provision assets. Acquire lock; inspect system state; refuse or mark compromised trial if competing work cannot be excluded. Exclusive lock covers cooperating tools only; macOS GPU exclusivity cannot be guaranteed.
2. Start provider and record process tree. Define process-cold (new process), model-cold (weights not resident), and warm (compatible model already resident); OS filesystem-cache state is separate and never assumed flushed. Record actual load/compilation phases where observable.
3. Run designated cold trials, then warmups excluded from warm statistics, then matched repeated workloads. Initial proposed default: one warmup, five measured repetitions per case; suite may specify more, and tail percentiles are not meaningful for tiny samples. Randomize/counterbalance order across rounds with a recorded schedule; do not run providers simultaneously.
4. Capture end-to-end monotonic time through usable output, stage/step time where available, throughput, memory (process physical footprint / RSS and MLX active/peak/cache as distinct concepts), system pressure/swap deltas, thermal state, failures and optionally energy if a defensible public measurement is available. Do not sum overlapping unified-memory counters. Sampling interval and collector overhead must be recorded. GPU/ANE utilization is optional and requires verified source semantics.
5. Save output image and effective parameters; stop the managed provider and child processes; check exit and recovery to predeclared tolerances. Allocator/file-cache retention and system changes are not necessarily leaks. Refuse next run or mark it compromised if recovery cannot be established.
6. Report raw observations, median, spread (e.g. min/max and IQR where meaningful), counts/exclusions and failures. Include p95 only with justified sample count and method. Report relative deltas with denominator and uncertainty; do not claim significance without sufficient data. Do not silently exclude outliers.

Initial suites: smoke; matched model comparison; resolution scaling within supported limits; cold/warm; repeated-generation and cancellation; instrumentation overhead; optimization ablation; stress; quality prompts. Include practical natural history/educational illustration prompts relevant to Lamadu as one optional suite, not a condition for generic model correctness. Version fixture text, reference images, provenance and allowed distribution. Do not send images to cloud evaluators automatically; offline/manual review is default, optional external evaluation requires explicit consent and records rubric/model version. Quality evaluation includes prompt adherence, composition, visual artifacts, counting/relationships and relevant domain correctness. No claim that perceptual similarity alone proves semantic accuracy.

New model workloads MUST use full BF16 weights. Existing precision and
quantization runs remain readable, replayable, reportable and comparable.
The decision owner approved this change on 2026-12-29.

Example CLI spelling (freeze in Benchmark contract design):

```sh
resut-bench engines discover --json
resut-bench validate --suite suites/klein.toml
resut-bench run --suite suites/klein.toml --engines native,mflux --repetitions 5
resut-bench resume <run-id>
resut-bench compare --baseline <run-id> --candidate <run-id> --json
resut-bench report <run-id> --format html
resut-bench export <run-id> --format evidence-bundle
```

## 11. Evidence, persistence and data contracts

Benchmark owns its mutable run store. Proposed implementation uses SQLite indexes and content-addressed filesystem objects for large artifacts. Export immutable manifest-based bundles using logical artifact IDs and portable relative paths. Benchmark owns its suite, run and report schema evolution and documents migrations. The exchange schema is consumed per BEN-013.

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| DAT-001 | P0 | D | Benchmark MUST persist its trial ID, recorded provider job ID when available, request and effective settings, status and artifact provenance, independent of provider telemetry. *(rewritten for independence)* | Completed evidence survives provider and runner exit; fixture for a minimal provider yields a usable manifest. |
| DAT-002 | P0 | D | Benchmark MUST record run/trial/job IDs where available, suite/model/build/environment identity, measurements with units and source, outputs and missing-data reasons, and map them to the published external schema on export. *(rewritten for independence)* | Validate fixtures and a real export; detect tampered or missing artifacts by checksum. |
| DAT-003 | P0 | D | Benchmark MUST commit data atomically, handle schema revisions, bound disk use, retain and clean up records safely, support recovery, and never delete user exports automatically. *(rewritten for independence)* | Crash recovery, old/unknown schema and disk-full tests; referenced artifacts retained. |
| DAT-004 | P0 | D | Benchmark MUST export portable bundles with relative paths, no credentials or private absolute paths by default, and explicit opt-in for sensitive diagnostics. *(rewritten for independence)* | Copy the bundle to a different root and open it with the report tool and a conforming reader fixture; scan for leaked secrets. |
| DAT-005 | P0 | D | Document all units, timing clock, aggregation, availability (`null` plus reason), peak definition and sampling policy. | Schema fixtures distinguish zero, unavailable, estimated and measured values. |

## 12. Nonfunctional requirements

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| NFR-001 | P0 | C | Benchmark MUST validate on the M5 reference system, with macOS 27 as initial development target. Establish minimum supported macOS and verified older Apple Silicon support by testing. *(rewritten for independence)* | Test on physical reference system and publish verified and unverified hardware/OS matrix. |
| NFR-002 | P0 | C | Benchmark MUST enforce reference correctness before speed claims. Numerical tolerances and quality gates are model/stage-specific and declared before evaluating a candidate. *(rewritten for independence)* | Approved versioned tolerance file, independent reference results, invalid input and NaN/Inf checks where numerical comparison is eligible; missing reference evidence blocks the numerical claim. |
| NFR-003 | P0 | C | Performance improvements require repeated controlled measurements and no unacceptable quality/memory regression. | Before/after results with same suite and documented gate decision. |
| NFR-004 | P0 | D | Benchmark MUST avoid silently truncated success, uncontrolled retry, corrupt caches and unbounded queues or storage. *(rewritten for independence)* | Inject resource refusal, disk full, missing files, cancelled runs and process crashes; confirm cleanup and recorded outcomes. |
| NFR-005 | P0 | D | Benchmark MUST default to local operation, use safe file and process access, prevent implicit downloads, avoid executing arbitrary code from model files, and send no cloud telemetry. *(rewritten for independence)* | Security tests plus offline inspection of network activity and process trees; optional external evaluation follows section 9. |
| NFR-006 | P0 | C | Benchmark MUST ship a native arm64 core. Python MAY be used only in explicitly selected external adapters or isolated reference tools outside the shipped core. *(rewritten for independence)* | Inspect release architecture, documented dependency inventory and clean install. |
| NFR-007 | P0 | D | Maintain modular Rust interfaces, bounded unsafe/FFI audited boundaries, pinned lockfiles, deterministic test fixtures, no fabricated metrics or success claims. | Code review, formatter/linter/tests, FFI safety notes, reproducible build instructions. |
| NFR-008 | P0 | C | Benchmark MUST keep an MIT-release-ready GitHub repository with English documentation, versioning and changelogs. Developer ID signing and notarization are deferred for the initial release; authenticated update metadata and packages are mandatory if update installation is enabled. *(rewritten for independence)* | Release checklist and artifact verification; document Gatekeeper limitations; no instruction to disable system-wide security. |
| NFR-010 | P0 | D | Benchmark MUST base every public capability claim on testing. *(rewritten for independence)* | CI/release manifest lists supported providers, workload/model variants, features, precision, limitations and verified hardware. |

## 13. Repository and release organization

Repository `brampf/resut-benchmark`. Public executable `resut-bench`. Local data namespace `de.brampf.resut.benchmark`.

The bundle identifier prefix is `de.brampf.resut`. GitHub owner is `brampf` and this repository stays private until the user decides otherwise. Do not register names or publish releases without authorization. Initial product version is `0.1.0`, tagged `v0.1.0`. Document revision 1.0 is independent of the product version. Internal implementation names may remain descriptive; distributed artifacts use the product names and trust anchors in this section.

```text
resut-benchmark/
  Cargo.toml, Cargo.lock, rust-toolchain.toml
  crates/{runner,adapters,reporting}/  suites/  schemas/  tests/  docs/  .github/workflows/
  README.md  CHANGELOG.md  LICENSE  THIRD_PARTY_NOTICES.md  CONTRIBUTING.md  SECURITY.md
```

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| REL-001 | P0 | C | Benchmark MUST release independently with SemVer and tags `vMAJOR.MINOR.PATCH`. *(rewritten for independence)* | Verify own tags and changelog; compatible provider updates do not require a synchronized Benchmark release. |
| REL-002 | P0 | D | Adopt pre-1.0 explicit compatibility policy: breaking public changes bump minor and document migration; compatible fixes bump patch; after 1.0 apply SemVer normal public API rules. | Changelog and compatibility table accompany every contract change. |
| REL-003 | P0 | D | Benchmark MUST publish its suite/run schemas and versioned fixtures. Its Engine adapter and export use documented interfaces and supported version ranges, with no source submodules. *(rewritten for independence)* | Contract tests accept documented compatible fixtures and reject incompatible CLI or evidence versions. |
| REL-004 | P0 | C | Benchmark MUST publish its native arm64 CLI through its GitHub Releases with SHA-256, authenticated release metadata, build provenance and license notices. *(rewritten for independence)* | Test clean supported Mac install; verify checksum and authenticated metadata, no bundled weights; document limitations of deferred Apple Developer ID signing/notarization. |
| REL-005 | P0 | D | Benchmark MUST run independent unit, contract, integration, formatting/linting, supported configuration and packaging checks. Real GPU/model performance claims require physical Apple Silicon tests. *(rewritten for independence)* | Record physical versus hosted execution, gate release on reference-system results. |
| REL-006 | P0 | D | Benchmark README MUST document installation, quickstart, supported providers/models, compatibility, CLI examples, offline operation, reproducing comparisons, security boundaries and limitations. *(rewritten for independence)* | Independent reviewer follows the documented clean install and comparison workflow. |

### 13.1 Release packaging

Build, test and package independently on tagged versions, publish checksums, authenticated metadata, provenance and notices; prefer immutable releases when supported (REF-36) and add attestations where practical (REF-37). An installed provider is explicitly provisioned and pinned in measured runs (BEN-005, REL-015).

Proposed release assets:

```text
Resut Benchmark GitHub Release vD.E.F
  resut-benchmark-D.E.F-macos-arm64.tar.gz
  SHA256SUMS
  build provenance / notices
```

| ID | P | Origin | Requirement | Acceptance |
|---|---|---|---|---|
| REL-011 | P0 | D | Benchmark MUST keep private release credentials separate from source and public outputs, restrict workflow permissions and signing access, protect tags and branches, review publication and pin third-party Actions. Use product-scoped credentials and document key backup, rotation and compromise recovery. Record commit, toolchain, flags, feature set, hashes and workflow provenance. *(rewritten for independence)* | Review and CI demonstrate no key exposure, restricted privilege and tested rotation/recovery; attestations may supplement required release verification. |
| REL-015 | P0 | D | Benchmark MUST pin the actual provider binary for the whole measurement session and MUST NOT implicitly install or update either Resut product during measurements. For the Engine provider, use the documented measurement coordination interface assumed under Engine REL-014 to prevent managed activation during a controlled run. *(rewritten for independence)* | Verify unchanged binary digest through the run; an attempted replacement defers or is detected and prevents acceptance or resumption of incompatible trials. |
| REL-016 | P0 | D | Benchmark MUST document manual verification, installation, upgrade, recovery and uninstall for its official GitHub Release package, including SHA-256 and authenticated metadata verification from its trust anchor. *(rewritten for independence)* | Independent reviewer verifies and installs the release archive without a third-party package manager. |
| REL-017 | P0 | C/D | Benchmark MUST use the section 13 identities in command help, manifests, docs, metadata and fixtures, release independently via SemVer and pin authorized repository and trust anchors before publication. *(rewritten for independence)* | Archive, CLI `resut-bench`, manifests and fixtures agree, with no generic command-name collision or invented owner namespace. |

## 14. Validation methodology and acceptance gates

Section 9 defines the runner’s comparison method and controls. Provider feasibility precedes distribution; real trials establish only demonstrated workload and capability support.

### 14.2 Feasibility spikes (ordered)

| Gate | Question / experiment | Required evidence and exit condition |
|---|---|---|
| G2 | External adapter feasibility | Pin installed Siliconed/MFLUX/other candidate versions; discover model/precision/lifecycle/noise capabilities; generate real reference images; compare two eligible providers for common workload. Record failed/unsupported adapters, no invented compatibility. |
| G4 | Suite and run contracts | Freeze suite/run schemas, examples, compatibility policy, adapter process/job states, paths/permissions, resource limits, and contract fixtures. Validate portable exports against published Engine fixtures per BEN-013, and check compatible and incompatible CLI fixtures. |
| G9 | Benchmark distribution, compatibility and physical hardware | Reproducible clean install/build, verified native binary, real reference Mac provider tests, license/notices and supported hardware/OS matrix. |

### 14.3 End-to-end acceptance scenarios

| ID | Scenario | Required result |
|---|---|---|
| AT-09 | Independent Benchmark | Engine absent; real external providers run sequentially; matching comparison class and outputs exported. |
| AT-10 | Benchmark interrupted | Owned children cleaned up; resume preserves completed trials and environment identity. |
| AT-11 | Incompatible comparison | Distinct weights, scheduler or RNG/noise limitations produce correct eligibility labels; numerical-equivalence claim refused. |
| AT-12 | Report review | Offline report shows all generated images, raw trials, medians/spread, failures, missing data and provenance. |
| AT-14 | Missing telemetry | Black-box and Minimal-style provider fixtures report available external metrics only with no false zeros. With an available Minimal Engine provider, check the same behavior on a real run. |
| AT-16 | Independent release | Benchmark builds and releases separately; a compatible provider change works and an unsupported interface fails cleanly. |
| AT-17 | Resource stress | Repeat fixed workloads and supported model switches under predeclared resource, thermal and recovery budgets; document leaks, swap and recovery evidence. |
| AT-18 | Provenance and redistribution | Audit clean-room handoff, model licenses for used assets and third-party notices; release contains no unauthorized weights or source. |
| AT-19 | Optimization regression | Same suite/inputs and build controls; independently inspect baseline/candidate with accepted or rejected gate decision. |
| AT-26 | Resut Benchmark identity | Checkout and packaged CLI use section 13 identities; documented CLI examples work against `resut-bench`; artifact verification uses actual official repository identity. |

## 15. Implementation order and agent handoff

The phases describe dependency order. Break technical design into small, independently verifiable tasks referencing requirement IDs.

| Phase | Deliverable | Gate / dependency |
|---|---|---|
| 0 | Local runner repository, engineering charter and provenance process | GOV-001 through GOV-006 |
| 1 | Headless runner with fixtures and real external adapters, baseline results on reference Mac | G2; before comparison-based optimization decisions |
| 3 | Suite/run schemas, adapter compatibility fixtures and external bundle conformance tests | G4 |
| 6 | Portable evidence export, reports, regression and paired instrumentation comparisons | G4, BEN-009 through BEN-014 |
| 8 | Independent release pipeline, verified packages and end-to-end provider checks | G9 |

For every task: state requirements and inputs; produce focused implementation; run relevant tests; retain actual command/output evidence; update ADR, source register and changelog as appropriate; mark complete only when acceptance checks pass. Do not make broad unrelated refactors. Do not silently relax thresholds, substitute models, change provider configuration, fabricate measurements or claim tests executed on hardware that was unavailable. If blocked by missing hardware, data, access or unsupported functionality, record the precise reproduction command, expected result, observed result and remaining requirement IDs. Keep blocked items separate from completed ones.

For regression evidence, retain a measured baseline, isolate the candidate change, rerun the identical suite and evaluate numerical, quality, memory and performance gates with an explicit accept/reject decision.

Source exposure and role separation rules apply to follow-up coding agents too.

### Suggested bootstrap prompt (for local design/development agent)

> Use this document as the requirements baseline. Establish the local runner repository and clean-room process. Review contradictions, pin reference environments and start with the standalone runner, mock lifecycle fixtures and G2 external-provider experiments. Establish G4 contracts and seek a scope decision if two eligible providers cannot be demonstrated. Use section 13 identities and maintain stable IDs, source records, changelog and traceable acceptance checks. Proceed in small, verifiable tasks without publishing.

## 16. Open decisions and risks

These are deliberately deferred technical design choices, not unresolved product scope that requires starting over. Record an ADR and evidence before committing to each implementation.

| ID | Decision / risk | Default or resolution |
|---|---|---|
| OD-01 | Identity and remaining release decisions | Resut and `brampf` are confirmed; `brampf/resut-benchmark` stays private until the user decides otherwise. Bundle identifier prefix `de.brampf.resut`; Benchmark local data namespace `de.brampf.resut.benchmark`. Signing identity, final icon and legal name review remain open. |
| OD-02 | Supported macOS minimum and Apple Silicon coverage | G2/G9 physical validation; pin compatible dependencies. macOS 27 is the derived initial development target. |
| OD-03 | Provider model revisions, shapes, resolution limits, defaults and numerical tolerances | Pin artifacts and declared tolerances for suites and fixtures; test real capabilities at G2 and validate at G4. Do not assume universal settings across providers. |
| OD-04 | Full-model capability and precision | Resolved for new runs on 2026-12-29. Admit BF16 only. Pin model and artifact identities, check capability evidence and record effective settings without automatic fallback. Preserve historical precision and quantization comparisons. |
| OD-05 | Siliconed and other external provider automation and metric availability | G2 actual installed interfaces; alternative eligible adapter if blocked. |
| OD-06 | Suite/run field names, exit codes, artifact policy and timeout defaults | Freeze and test runner contracts at G4, consuming documented public provider contracts. |
| OD-07 | Memory, thermal/recovery thresholds and leak tolerance | Establish on real providers at G2 and reference Mac qualification; predeclare tolerances before trials. |
| OD-08 | Performance improvement targets and minimum quality budgets | Establish baselines using G2 measurements and suitable reference fixtures as applicable; record thresholds before candidate runs. |
| OD-09 | Run store, retention, privacy and bundle mapping | G4 design; publish own run/suite schemas and validate immutable exports against the existing external schema per BEN-013; no shared writable DB. |
| OD-10 | Available instrumentation, profiling perturbation and GPU/ANE metrics | Verify available provider and external measurements empirically; no guarantee of system-wide public utilization counters. |
| OD-11 | Clean-room legal adequacy, patents, dependency/model redistribution | Review during initial provenance work and G9, recording unresolved rights issues; clean-room workflow does not certify legal immunity. |

## 17. Source register (continuation of project discussion)

Sources below retain the previous discussion's REF identifiers where possible. Primary documentation/model cards were checked in earlier baseline revisions for the core implementation choices; inherited exploratory references are clearly marked and need pinning/revalidation before use in a clean-room specification. Links are research inputs for the research role only, not automatic permission for the implementation role to inspect target source. For each used source record immutable revision, access date, licensing and what information was extracted. No third-party code or model weights are embedded in this document.

| ID | Source | Use / status |
|---|---|---|
| REF-02 | https://github.com/gwenn-ha-dev/Siliconed/blob/main/docs/ENGINE.md | Verified public engine documentation; memory planning and benchmarking candidate. |
| REF-12 | https://huggingface.co/docs/diffusers/using-diffusers/reusing_seeds | Verified reproducibility caveats; same seed not sufficient. |
| REF-13 | https://releases.drawthings.ai/p/draw-things-cli-local-media-generation | Inherited later adapter candidate; verify local version and capability. |
| REF-14 | https://github.com/mflux-community/mflux | Verified public CLI documentation; provider feasibility candidate. |
| REF-17 | https://github.com/facebookresearch/GenEval2 | Inherited optional quality evaluator lead; not required or validated in this session. |
| REF-18 | https://github.com/zai-org/ImageReward | Inherited optional quality evaluator lead; same caveat. |
| REF-21 | https://huggingface.co/black-forest-labs/FLUX.2-klein-4B | Verified initial 4B model card; Apache-2.0 label; verify all components and pinned revision. |
| REF-23 | https://huggingface.co/Tongyi-MAI/Z-Image-Turbo | Verified initial model card; verify license and components at pinned revision. |
| REF-24 | https://semver.org/ | Verified SemVer 2.0.0. |
| REF-25 | https://keepachangelog.com/en/1.1.0/ | Inherited changelog convention. |
| REF-33 | https://huggingface.co/docs/diffusers/main/using-diffusers/reproducibility | Verified current reproducibility documentation, complementary to REF-12. |
| REF-36 | https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases | Verified 2026-12-05; immutable assets/tags and release attestations. |
| REF-37 | https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations | Verified 2026-12-05; workflow artifact provenance, supplementary to update authentication. |

## 18. Baseline limitations and author decisions

This baseline records requirements. Design, implementation, clean-room certification, licensing audit, physical verification and published performance claims remain future work. No namespace or trademark clearance, signing key, authenticated release or passed gate is established by this document. Do not invent signing identities, keys or final visual identity.

Derived defaults include macOS 27, the one-warmup/five-measured-trial starting policy, versioned TOML suites, and immutable external evidence exchange. Adapter availability, metrics, matched workload coverage and hardware compatibility remain gated. The CLI has no interactive lab and releases no independent contract product.

### Revision history

| Revision | Date | Change |
|---|---|---|
| 1.0 | 2026-12-05 | 1.0 — split from consolidated baseline v1.2 (2026-12-05); Engine made independent; evidence-bundle schema ownership moved to Engine |
| 1.1 | 2026-12-29 | M14 decision owner approval. Require full BF16 models for new trials, retire the precision and quantization suite, and resolve OD-04 while preserving historical comparisons. |
