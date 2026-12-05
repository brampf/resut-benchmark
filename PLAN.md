# PLAN — Resut Benchmark

Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md).
Roles and review flow: [AGENTS.md](AGENTS.md). Development (the headless benchmark core)
starts after this gate is reported and the user approves continuing.

Status values: `todo` · `in-progress` · `review` · `needs-user` · `done` · `blocked` (reason).

## G2 — External provider feasibility

- **Status:** done (Claude review 2026-12-06: approve, no blocking findings; merged to `main`)
- **Role:** Codex implementation session (black-box use only, no provider source
  reading) · **Branch:** `spike/g2`
- **Outcome:** a capability matrix of real installed providers and one honest comparison
  of two eligible providers on a common workload.
- **Candidates:** Siliconed (`/Applications/Siliconed.app`, installed), MFLUX (install with
  `uv` into `build/venvs/mflux`), Hugging Face Diffusers as the correctness reference
  (`build/venvs/diffusers`), Draw Things (`/Applications/Draw Things.app`, installed; later
  adapter, record capability only).
- **Setup authorized by the user:** installing `uv`, MFLUX, Diffusers and the Hugging Face
  CLI into project-local environments, and downloading the pinned
  `black-forest-labs/FLUX.2-klein-4B` and `Tongyi-MAI/Z-Image-Turbo` bundles into the
  user's normal Hugging Face cache. State the download size before downloading. No other
  installs, no system settings, no global config changes.
- **Do:** for each provider pin version/binary digest; discover supported models,
  precisions, lifecycle (per-invocation vs. resident server), scheduler/RNG control,
  initial-noise injection, machine-readable output, unattended operation; generate real
  images for both Resut models where supported; run one small controlled comparison
  (one warmup + five measured repetitions, sequential, one provider at a time, external
  wall time and process memory) between two eligible providers on a common model, with
  the comparison category from §9.2 of the requirements.
- **Deliver:** `docs/validation/G2-providers.md` (matrix, commands, versions, observed
  results, failures/unsupported, recommendation), scripts in `drafts/g2/`, raw results and
  images in `artifacts/g2/` with a manifest.
- **Acceptance:** at least two distinct providers measured on a common model, or a
  documented gate stop explaining why not; no invented compatibility; unsupported
  capabilities recorded as such.
- **Stop:** no Rust benchmark core yet; no reading of provider source code.

- **Gate finding:** [G2 provider validation](docs/validation/G2-providers.md).
  MFLUX and Diffusers completed five measured Klein 4B trials each on the
  reference Mac. Each provider also produced a valid Z-Image Turbo smoke image.
- **Candidate:** `fce52bce7a37a0247899c1e7e2f62979cdebcfe8`
- **Checks:** reference Mac real-provider tier (four smoke images, two Klein
  warmups and ten measured trials, with host boundary checks). Local evidence
  tier (pinned snapshots, PNG decode and hashes, 243 manifest entries, shell and
  Python syntax checks, and Git whitespace checks).
- **Limits:** one provider order and one measured workload. Z-Image exceeded
  the post-run swap limit for both providers. Siliconed and Draw Things
  generation remain unverified.
- **Next action:** Claude reviews the candidate against G2 acceptance and the
  decision owner decides whether to approve starting the headless runner.
- **Review:** candidate `fce52bc` (+ status commit `f44b3a9`). Reviewer verified all 243
  entries of `artifacts/g2/SHA256SUMS`, matched the summary JSON to the report, and
  inspected the Klein and Z-Image output images (valid, on-prompt). Acceptance met: MFLUX
  and Diffusers measured on the pinned Klein 4B workload (practical-performance category).
  Follow-ups for the benchmark core (not blocking the spike):
  1. BEN-008 needs counterbalanced provider order across rounds; G2 used one order.
  2. Report RSS and peak footprint as distinct metrics everywhere (Diffusers RSS 0.68 GiB
     vs. footprint 17.5 GiB on MPS).
  3. Z-Image runs exceeded the swap-recovery screen; establish repeatable recovery before
     any Z-Image timing baseline.
  4. Siliconed generation is unverified (querying its helper writes app state); qualify it
     as a resident provider with explicit authorization later. Draw Things untouched.
  5. Incidental MFLUX traceback lines were seen in the sandboxed run; keep adapters strictly
     interface-based.

