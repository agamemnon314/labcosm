# Labcosm development guidance

Start with the user's task, [current scope](docs/status.md) and the relevant
[architecture boundaries](docs/architecture.md). Use [development commands](docs/development.md)
for the current build. Completed stage cards, old prompts, research notes and
engine proposals describe their own scope. Do not import their constraints into new work.

## 维护项目文档

把[项目首页](README.md)留给第一次来的人。完成一个阶段、修好一个问题或跑完一批实验，默认不改首页。只有项目定位、长期能力、代表性案例或首次使用路径发生实质变化，才改相应段落。不要在首页滚动追加日期、版本播报、进度表、测试计数、待办或交接记录。

首页先让读者看见一座能自己运转、也能由人或程序管理的实验室。保持[世界设计](docs/world.md)和[首次运行](docs/getting-started.md)可直接到达。用真实画面或可复跑的场景解释机制，明确场景限制。公开读者应能独立上手，无需私有仓、模型密钥或本机路径。

- 新玩法和接口更新[操作指南](docs/getting-started.md)、[模拟入口](docs/simulation.md)或对应协议。新页面从[文档目录](docs/README.md)按读者任务接入。
- 范围与兼容性更新[当前范围](docs/status.md)。验证结果写入[实测记录](docs/verification.md)。阶段材料放入[阶段索引](docs/stages/README.md)，保留历史版本的适用范围。
- 状态归属、开发命令和贡献路径分别维护在[架构](docs/architecture.md)、[开发指南](docs/development.md)和[开发入口](START_HERE.md)。

同一事实只维护一处，其他页面链接过去。调整路径时检查旧链接和章节锚点，优先保留历史地址。提交前运行 `python -B scripts/test_documentation.py`，复跑改动涉及的示例，预览图文和导航。人工复读首屏，确认读者能说清项目用途和下一步，逐条核实能力主张与证据。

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
