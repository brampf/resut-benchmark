# History rewrite of 2026-12-08

Before public release, the whole history was rewritten to remove absolute local
paths from tracked files. The only content change in every rewritten commit is that
the workspace prefix was replaced by `../`. Commit hashes recorded in this
repository before that date refer to the old history; this table maps them.

| Old | New | Subject |
| --- | --- | --- |
| `02a1de3` | `aa7e6c5` | Record M9 Siliconed qualification evidence and adapter no-go |
| `035fbb2` | `035fbb2` | Record M2 B1 candidate and verification |
| `05f6cba` | `05f6cba` | Prepare unsandboxed G2 provider workloads and collector |
| `0683687` | `aa5c132` | Merge main into m/M8-export |
| `07371c8` | `37b9d99` | Merge m/M6-mflux-diffusers: MFLUX and Diffusers adapters, cross-provider Klein baseline (approved) |
| `11a1002` | `3140799` | Start M7: repeatable Z-Image swap recovery |
| `1326c60` | `a5142db` | Start M6: MFLUX and Diffusers adapters and the cross-provider Klein baseline |
| `16bcc67` | `123d7a6` | Support Engine G7a contracts, evidence bundles and measurement leases |
| `17bdd42` | `17bdd42` | Measure mock processes and enforce block host policy |
| `2417f17` | `9b3f083` | Prepare Siliconed qualification probe and reviewer evidence template |
| `2645663` | `e09a4da` | Implement M7 Z-Image recovery observation study |
| `29c6f01` | `29c6f01` | Start M2 after the decision owner's go-ahead |
| `305490a` | `52a24a9` | Record the M9 review: approved, adapter no-go |
| `309bb0a` | `e2fc198` | Add evidence-bundle export and verification (M8) |
| `310b92b` | `c6ef8dd` | Record the M6 A1 review candidate |
| `3313b05` | `5e07754` | Record the M6 round one fixes for review |
| `3377eaf` | `3377eaf` | Plan the headless benchmark core milestones M1–M9 |
| `3bdb65e` | `305f764` | Record the M6 review: approved after the reference tier |
| `400d6f8` | `400d6f8` | Implement M2 suites, run storage and resumable schedules |
| `42b695f` | `42b695f` | Merge m/M3-measurement-host: external measurement and host controls (approved) |
| `43efe3d` | `6611ff4` | Record M7 tooling candidate and reference study handoff |
| `4574dd1` | `c379eec` | Record M10 candidate and acceptance evidence for review |
| `45ef93d` | `b75dbbd` | Start M9: Siliconed resident-provider qualification |
| `4786ca5` | `4786ca5` | Preserve completed blocks when host recovery refuses the next block |
| `47e91c1` | `47e91c1` | Record the M3 review candidate and verification |
| `4c2b627` | `9d43596` | Screen Klein competitors by observed CPU activity |
| `4c9f34e` | `4c9f34e` | Record M4 blocker: Engine conformance JSON absent |
| `4cccbcb` | `ce85c54` | Record the M4 review: approved, real A/A Klein run passed |
| `53364cf` | `53364cf` | Fold the G2 gate record and spike changelog entry into validation docs |
| `53470fc` | `53470fc` | Record M4 B2 candidate and first real-tier attempt |
| `537ca63` | `537ca63` | Record G2 review: approved with follow-ups |
| `589c557` | `48f6f2a` | Start M5: reports and comparisons, including Engine build verdicts |
| `59967fa` | `f9af615` | Move M7 to U3 decision with reference study results |
| `62568b3` | `62568b3` | Put Engine build-versus-build comparison first in the benchmark plan |
| `65bd78b` | `65bd78b` | Record the M1 review: approved with follow-ups |
| `6d3baee` | `6d3baee` | Derive effective Engine precision from all reported weights |
| `6d7dcb3` | `6d7dcb3` | Start M3: external measurement and host controls |
| `7111601` | `7111601` | Record M2 candidate and pure-tier verification |
| `71ac92e` | `71ac92e` | Record fresh resident block attempts on resume |
| `7926e87` | `954ba96` | Merge spike/m9-siliconed: Siliconed qualification finding (approved; adapter no-go) |
| `7d09fe1` | `7d09fe1` | Record the M3 review: approved, reference-tier counter check passed |
| `7fdc9c2` | `4624012` | Merge m/M8-export: evidence-bundle export and verification (approved) |
| `8648008` | `8648008` | Add the Resut Engine provider and paired Klein runs |
| `868fa58` | `868fa58` | Implement M1 workspace and external mock lifecycle |
| `8c3ea96` | `8c3ea96` | Set up repository: requirements baseline, agent workflow and plan |
| `8f3c372` | `8f3c372` | Start M4: Resut Engine provider and build-versus-build runs |
| `9319ac9` | `4291ac5` | Record the M6 pure-tier candidate for review |
| `9667f9d` | `9667f9d` | Record the M2 review: approved after the B1 fix |
| `9cd7d24` | `9cb2101` | Record M9 probe candidate and pending reference review |
| `a0013c3` | `dd90963` | Extend the public-release rule to personal and environment details |
| `a151b8c` | `5f7d3f6` | Record the M5 review: approved, real A/A verdict check ran |
| `a1ca7b1` | `3779656` | Start M8: evidence-bundle export |
| `a5f0bef` | `6ae7b35` | Merge m/M7-z-image-recovery: Z-Image recovery study and proposed policy (approved; U3 open) |
| `a705dc0` | `a705dc0` | Record G2 provider feasibility gate stop |
| `aa6cb1d` | `a66eeb5` | Merge m/M5-reports-compare: reports and Engine build verdicts (approved) |
| `aca4a32` | `aca4a32` | Merge m/M1-workspace-mock: workspace, provider lifecycle and mock (approved) |
| `adc37f0` | `0d025ec` | Preserve build identity in evidence exports |
| `aeb60bd` | `346ba81` | Hold temporary power assertions for real Klein runs |
| `b236b51` | `b236b51` | Record the revised M4 review candidate |
| `b33074a` | `b33074a` | Record M1 review candidate and verification |
| `b34e74b` | `b34e74b` | Record the user's U1–U6 decisions and approve M1 |
| `b60ad57` | `b60ad57` | Probe live Engine capabilities before admitting measured blocks |
| `c4a48dc` | `0c7a562` | Add offline Klein adapters and counterbalanced provider suites |
| `c4d4854` | `1563274` | Start M10: Engine G7a follow-up |
| `c7d4017` | `dfc4555` | Merge m/M4-engine-provider: Resut Engine provider and build-versus-build runs (approved) |
| `c95edc2` | `c95edc2` | Record verification of both pinned G2 model snapshots |
| `ca097df` | `ca097df` | Record M4 pure-tier review candidate |
| `ce06357` | `a61e483` | Record M5 B1 candidate for re-review |
| `da78097` | `093be44` | Record U3: the user adopted the M7 Z-Image host policy |
| `dbe2026` | `e760257` | Implement offline reports and precommitted comparison verdicts |
| `dd78f79` | `dd78f79` | Sample detached Engine daemons through the pinned executable census |
| `e086a80` | `6fb3272` | Record M7 reference evidence and propose Z-Image host policy |
| `e4ae720` | `8de7990` | Record M8 candidate for re-review |
| `e742813` | `e742813` | Merge m/M2-suites-runs: suites, run store, schedule and resume (approved) |
| `e77ff44` | `097b8a8` | Record the M7 review: approved, U3 open |
| `e81f42c` | `3d46b5c` | Remove absolute local paths and forbid them in tracked files |
| `eaa5080` | `5cc823e` | Record M5 candidate and verification for review |
| `ee68a28` | `ee68a28` | Record M4 B3 candidate and second real-tier attempt |
| `f44b3a9` | `f44b3a9` | Mark G2 candidate ready for independent review |
| `f61900e` | `f61900e` | Merge spike/g2: external provider feasibility (approved) |
| `f71424d` | `f71424d` | Record the M3 B1 re-review candidate |
| `f76a886` | `30d58db` | Validate comparisons against the stored threshold commitment |
| `fce52bc` | `fce52bc` | Record G2 Klein comparison and Z-Image smoke results |
