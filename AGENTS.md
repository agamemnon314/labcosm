# Labcosm development guidance

Start with the user's task, [current scope](docs/status.md) and the relevant
[architecture boundaries](docs/architecture.md). Use [development commands](docs/development.md)
for the current build. Completed stage cards, old prompts, research notes and
engine proposals describe their own scope. Do not import their constraints into new work.

## Choose verification by impact

- Ordinary work (including artwork, UI polish, tooling, builds and documentation) needs
  checks for the affected behavior. Exercise visible changes in the actual client.
  No routine stage card, game-source investigation or independent sign-off is required.
- When borrowing a game mechanic or asserting how it works, follow the
  [reference workflow](docs/research/workflow.md). Trace the relevant local methods,
  data inheritance and locked hashes. Probe unresolved runtime behavior or report it
  as unknown. Distinguish source evidence, experiments, independent design and tests.
- Changes to core semantics need independent review. Describe state ownership,
  expected transitions, counterexamples and regressions. Register new persistent state
  owners in the architecture document. Review changes to protected checks, contracts
  or regression expectations independently of the implementation they judge.
  When replacing a check, demonstrate how its failure cases remain detectable.
- State what actually ran and what remains unverified. Never use a past receipt as
  acceptance for a new build or claim real-world calibration from game behavior.

## Preserve behavior while allowing technical choices

- The Rust workspace and egui client describe the current build. Client languages,
  engines, dimensions, art styles, licensed assets, generated artwork and production
  tools are open. Prefer reusable tools and reproducible automation. Include the cost
  of integration, iteration and maintenance when comparing alternatives.
- Maintain current native and WebGL2 functionality and simulation parity. Compare
  observable behavior across targets. A shared renderer, source language or specific
  graphics primitive is not required. Isolated prototypes are fine. Keep a single
  authority per live session, command, input, clock, selection, draft and replacement.
- Preserve deterministic integer progression and headless execution. Keep simulation,
  management and presentation separate. Keep Man, Machine, Material, Method and
  Environment definitions separate from live state. Keep rendering data out of
  domain definitions. Project read-only views into the client.
- Keep physical entities and private `advance_interval` independent of `WorkflowRuntime`,
  `TaskId` and `SopId`. The optional workflow consumes `PhysicalEventLog` by cursor
  and submits checked `PhysicalAction` commands. Keep `WorldIntervention` distinct.
  Preview via `World::check_action`, recheck at commit and require explicit actors and
  targets. Do not supply hidden defaults.
- Enforce single writers (R2), layering (R3) and public API boundaries (R4) with
  `python3 scripts/check-architecture.py --enforce` and
  `python3 scripts/research/test-physical-architecture.py`. Keep the checks free
  of allowlists. See [CI](.github/workflows/ci.yml) for applicable regression suites.

## Evidence and distribution

For UI behavior consult the relevant [interaction contract](docs/ux/CONTRACT.md)
and [user journeys](docs/ux/ACCEPTANCE.md). The [UX0–UX7 records](docs/ux/README.md)
apply to their pinned candidates. Keep those records intact.

Keep proprietary game material, decompiled sources, XML Defs, runtime probes,
confidential data and unlicensed assets outside tracked paths. Keep local search
caches in ignored `artifacts/research/`. Verify provenance, redistribution rights
and notices for new assets and dependencies. See [LICENSE](LICENSE), [NOTICE](NOTICE)
and [THIRD_PARTY.md](THIRD_PARTY.md).

## V3 mechanism evidence

For changes to operations, observation, learning, shared interfaces, scenarios or
their checks, follow the V3.1 protocol in the design repository. Inspect the
pinned upstream method, its caller and data inheritance before editing. Write
a falsifiable prediction and counterexample. Obtain independent research review.
Commit `.research/<id>/before.json` separately, then implement and exercise the
production path. Remove or bypass the mechanism in an isolated test to confirm
the regression is detected. Have a different reviewer read the actual change and
record findings, limitations and tested revision in a separate `after.json`.
Independent designs must explain their basis. Do not turn a paper-only hypothesis
into an implementation claim. Hashes, transcripts and matching labels alone do
not demonstrate a working transfer. Keep proprietary and private material local.
Preserve commit order on merge. Ordinary documentation and artwork need only
the relevant checks. Never send live traces, secrets or private fixtures to CI.
