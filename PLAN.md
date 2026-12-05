# PLAN — Resut Benchmark

Requirements: [docs/requirements/Resut_Benchmark_Requirements.md](docs/requirements/Resut_Benchmark_Requirements.md).
Roles and review flow: [AGENTS.md](AGENTS.md). Development (the headless benchmark core)
starts after this gate is reported and the user approves continuing.

Status values: `todo` · `in-progress` · `review` · `needs-user` · `done` · `blocked` (reason).

## G2 — External provider feasibility

- **Status:** in-progress (Metal and host inspection verified in the unsandboxed session)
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
  The reference host and installed provider interfaces were probed. No images or
  measured trials were produced. Candidate review covers the gate stop and its
  evidence.
- **Next action:** rerun the documented preflight on the reference Mac from a
  session with Metal and host inspection access, then resume G2 provisioning and
  the comparison if those checks pass.
