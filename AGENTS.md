# Labcosm development guidance

## Core development loop: 5-step Reference Research Harness

Every development stage (`S1`, `S2`, ..., `S20.8`, UI stages, and subsequent modular bricks)
follows the same repeatable five-step loop in [docs/research/workflow.md](docs/research/workflow.md):

1. **Minimal Stage Question**: isolate one new problem per stage card (`docs/stages/Sx-*.md`); do not research unrelated subsystems prematurely.
2. **Reference Research (`rw_harness.py` + ILSpy)**: trace exact behavior in local `RimWorld 1.7.5028 rev893` (`Assembly-CSharp.dll` decompiled outside the repo via `scripts/research/decompile-rimworld-local.ps1`, official `Source/`, and `Data/*/Defs/*.xml`), resolve `ParentName` XML inheritance, and lock audited file SHA-256 fingerprints into `research/rimworld-1.7.5028.lock.json` via `python scripts/research/rw_harness.py lock-stage`.
3. **Reference Experiment**: when static C#/XML traces leave a tick-boundary or runtime ambiguity, run a targeted check against the local `RimWorldWin.exe` copy (outside the repo) and record observations.
4. **Independent Design**: extract the structural invariant ("minimal true shape" that won't force later rewrites), document explicit domain differences/simplifications, fill out the **Architecture Impact** table (state owner / single writer, touched module boundaries, line-budget check `<= 600` lines/file and `<= 100` lines/fn), and write hand-calculated expected timelines and counterexamples before coding.
5. **Implement & Verify (stop after stage card)**: implement only the current stage's Rust core, minimal visual runner, and direct state assertions (plus regressions for prior stages), report verified vs unverified bounds, and stop for review before starting the next card.

## Hard rules

- Never fabricate RimWorld or algorithm behavior when sources were not checked; cite exact decompiled/official symbols and locked SHA-256 digests.
- Keep unauthorized DLLs, decompiled `.cs` files, XML `Defs`, runtime experiment mods, and third-party assets strictly outside tracked repository paths (and local search caches under gitignored `artifacts/research/`).
- Preserve separation of simulation kernel (`core`), management rules, and client UI (`app`), deterministic integer progression, read-only views, and native/WebGL2 parity.
- Preserve the five existing domain boundaries (Man · Machine · Material · Method · Environment; the historical `5M1E` filename does not imply Measurement is implemented) and `Def`–`State` separation as codified in [docs/design-philosophy-5m1e.md](docs/design-philosophy-5m1e.md): `catalog` defines pure semantic/physical archetypes without UI colors or pixels, while `sim-app` drives procedural 2.5D diegetic art from read-only `WorldView`.
- Keep physical entities and the private `advance_interval` strictly independent of `WorkflowRuntime`, `TaskId`, and `SopId`: `WorkflowRuntime` is an optional upper-layer client subscribing to `PhysicalEventLog` by cursor and emitting checked `PhysicalAction` commands; `WorldIntervention` stays separated from embodied `PhysicalAction`.
- Enforce architecture guardrails continuously: pass `python3 scripts/check-architecture.py --enforce` (`<= 600` lines/file, single-writer `R2`, domain & physical-vs-workflow layering `R3`, root API `R4`, zero allowlists) and `python3 scripts/research/test-physical-architecture.py`, keep `#![warn(clippy::too_many_lines)]` (`<= 100` lines/fn under `-D warnings`), and register any new persistent state field's single writer in [docs/architecture.md](docs/architecture.md).
- Do not call `cargo test` green or claim reality calibration from game source code alone; distinguish static code audit, runtime game experiments, and hand-calculated/unit verification.

Read [docs/status.md](docs/status.md) for current scope and baseline (`Physical World Core v1`, `S20.8`, `SNAPSHOT_SCHEMA_V7`), [docs/architecture.md](docs/architecture.md) for as-built contracts, [docs/research/README.md](docs/research/README.md) for evidence, and the explicitly selected stage card under `docs/stages/`. S1 is historical, not the active stage.

## Current baseline & future extension boundary

**Physical World Core v1** (`S20.8` / `SNAPSHOT_SCHEMA_V7`) defines the objective physical simulation baseline with optional `WorkflowRuntime` decoupling, 3-layer admissibility (`Natural Laws`, `InstitutionProfile`, `SchedulePolicy`), localized `WorkerObservation`, 2.5D diagnostic art (`UI1–UI4`), and cross-platform CI (`.github/workflows/ci.yml`). S20.9 adds sustained throughput gates and a worker-scoped port. The release is identified by the verified tag. Any future upper-layer work (e.g. external planners, BO, scientific measurement models, general mod loaders, or organization-management layers) requires a separately approved stage card before implementation.

## Licensing and contributions

Original project code and documentation are licensed under Apache-2.0; see [LICENSE](LICENSE), [NOTICE](NOTICE), and [THIRD_PARTY.md](THIRD_PARTY.md). Submit only contributions you have authority to license. Do not commit proprietary game material, employer/client confidential data, or unlicensed assets. Verify third-party notices and distribution rights before publishing builds.

## UI/UX execution

For UI work read docs/ux/CONTRACT.md, ACCEPTANCE.md, STATE.json, EXECUTION.md and the active card in docs/stages. Keep one active implementation stage and one client. Give the session, selection, input, clock, command draft and session replacement a single owner. Use World::check_action at preview and recheck at commit. Require the actors and targets declared by each operation. Never supply hidden defaults.

Use the local, method-level reference harness for every stage. Label public UI observations as supplementary behavioral evidence. Retain the five-step workflow, runtime experiments for ambiguous behavior, and the existing architecture and asset gates.

Bind tests and actual GUI evidence to the candidate commit. Retire superseded paths within the card's deadline. The implementer may submit ready_for_review; independent acceptance pins the candidate and evidence before the next authorized stage. Changes to contracts, protected checks and regression expectations require separate policy review. Use the externally supplied policy and review commits as described in docs/ux/EXECUTION.md.
