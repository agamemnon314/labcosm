# 项目文档

开发入口见 [AGENTS.md](../AGENTS.md) 和[当前进度](status.md)。当前快照为 V8，冻结版为 V7。[E0 规则清理](stages/E0-development-policy.md)说明适用范围。历史阶段卡与 [UX 记录](ux/README.md)保留当时的技术选择和验证流程。

## 实验室运营与无头会话

从[班次与共享工位](shift.md)选择协议。[共享工位回归](../crates/sim-cli/tests/operations.rs)给出可运行输入，验证物理释放、延迟报告和补做条件。外部策略只能看到已送达的历史。[开发指南](development.md)列出离线命令。

## 车间地图

在模拟器右上角打开 **车间地图**。默认的 NIBRT 整厂平面图有 26 个工位和 83 件家具。在 **载入参观图** 中切换到含 G032 独立展厅的五区合图，可查看全部 30 个工位和 97 件家具。[五区合图场景](../scenarios/maps/five_suite_lab.json)

点击分区或设备查看详情，使用移动、放设备、砌墙、开门和移除工具调整布局。**保存布局** 写入本机用户目录或当前浏览器的本地存储。**导入 / 导出** 可交换场景 JSON。**返回现场** 可继续原有模拟，**以此图新开模拟** 从布局初始状态开始。[UI3 阶段卡](stages/UI3-facility-map-editor.md)

[S21.1 阶段卡](stages/S21.1-operation-effects.md)与[可运行场景](../scenarios/demos/s21_1_effect_boundary.json)说明 V8 主干如何区分物理完工、资源释放和订单确认。

## 开始开发

- [开发指南](development.md)：工具链、桌面/WebGL2 构建、CLI、跨端、压测与研究 Harness 命令。
- [五维领域设计总纲（历史文件名 5M1E）](design-philosophy-5m1e.md)：人·机·料·法·环正交领域模型、`Def`–`State` 分离、叙事性功能美术与演进原则。
- [架构契约与单向边界](architecture.md)记录模块分层、状态写入者和对外 API。
- [当前进度与范围](status.md)：物理内核、自治班次、运营实验、客户端和已知限制。
- 历史阶段设计卡
  - `S1–S6` 基础闭环：[S1](stages/S1-single-manual-work.md) · [S2](stages/S2-walk-to-station.md) · [S3](stages/S3-sequential-task-queue.md) · [S4](stages/S4-cancel-and-cleanup.md) · [S5](stages/S5-two-workers-reservation.md) · [S6](stages/S6-autonomous-station.md)
  - `S7–S10.3` 物料、流水线与架构重置：[S7](stages/S7-save-load-replay.md) · [S8](stages/S8-physical-sample-lifecycle.md) · [S9](stages/S9-reagent-consumables.md) · [S10](stages/S10-two-station-pipeline.md) · [S10.1](stages/S10.1-foundation-consolidation.md) · [S10.2](stages/S10.2-navigation-grid-and-detour-bench.md) · [S10.3](stages/S10.3-architecture-reset.md)
  - `S11–S12` 图排程、批工艺、策略、班次与协同：[S11.1](stages/S11.1-task-graph-and-gpr.md) · [S11.2](stages/S11.2-batch-and-machine-state-cip.md) · [S11.3](stages/S11.3-game-ai-job-engine-and-bioprocess.md) · [S11.4](stages/S11.4-semantics-and-lease-consolidation.md) · [S11.5](stages/S11.5-policy-and-readyset.md) · [S12](stages/S12-cooperative-work-and-shifts.md)
  - `UI1–UI3` 画布、5M1E 功能美术与车间地图编辑：[UI1](stages/UI1-visual-animation-and-hud.md) · [UI2](stages/UI2-diegetic-art-and-dag-view.md) · [UI3](stages/UI3-facility-map-editor.md)
  - `S13–S16` 5M1E 实体深化：[S13](stages/S13-catalog-and-multicell-stations.md) · [S14](stages/S14-multiroom-airlocks-and-cleanroom.md) · [S15](stages/S15-cold-chain-and-sop.md) · [S16](stages/S16-cleanroom-gowning-and-fatigue.md)
  - `S17.0–S17.8` 独立物理世界与可选工作流：[总计划](stages/S17-physical-world-core-plan.md) · [S17.1](stages/S17.1-process-and-custody.md) · [S17.2](stages/S17.2-workflow-adapter.md) · [S17.3](stages/S17.3-action-gates.md) · [S17.4](stages/S17.4-cooperation-and-recovery.md) · [S17.5](stages/S17.5-equipment-batches.md) · [S17.6](stages/S17.6-personnel-and-airlocks.md) · [S17.7](stages/S17.7-physical-assembly.md) · [S17.8](stages/S17.8-physical-release.md) · [S17 评审](stages/S17-review.md)
  - `S17.9–S20.4` 物理能力体系升级：[总路线图](stages/S17.9-S20-roadmap.md) · [S17.9a](stages/S17.9a-process-identity.md) · [S17.9b](stages/S17.9b-action-authority.md) · [S18.1](stages/S18.1-skill-practice.md) · [S18.2](stages/S18.2-training-credentials.md) · [S19.1](stages/S19.1-operation-definitions.md) · [S19.2](stages/S19.2-equipment-maintenance.md) · [S20.1](stages/S20.1-room-function.md) · [S20.2](stages/S20.2-interlocked-airlock.md) · [S20.3](stages/S20.3-autonomous-environment.md) · [S20.4](stages/S20.4-physical-core-acceptance.md) · [十卡验收](stages/S20-implementation-review.md) · [设计依据](research/S17.9-S20-design-evidence.md)
  - `S20.5–S20.8 + UI4` 物理世界巩固与功能美术闭环（**Physical World Core v1**）：[S20.5](stages/S20.5-invert-workflow-deps.md) · [S20.6](stages/S20.6-rules-and-observation.md) · [UI4](stages/UI4-diegetic-art-and-controls.md) · [S20.7](stages/S20.7-nibrt-stress-and-fuzz.md) · [S20.8](stages/S20.8-ci-and-docs-freeze.md)

## 长期研究知识库（Reference Research Harness）

- [机制与算法研究索引](research/README.md)：证据层级与研究入口。
- 借鉴游戏机制时使用[参考研究流程](research/workflow.md)，按需核查本地源码、原版行为和独立设计。
- [调研来源登记](research/source-register.md)：本地 `RimWorld 1.7.5028 rev893` 全量基准与历史 1.0 对照基线。
- [1.7.5028 本地源码指纹锁](../research/rimworld-1.7.5028.lock.json)：各阶段实际审阅文件的 SHA-256 与字节验证锁。
- [第三方依赖说明](../THIRD_PARTY.md)

## 验证与历史归档

- [验收矩阵与实测记录](verification.md)：`S1–S20.8 + UI1–UI4` 分阶段验证记录、压测实测数据与自动化 CI 范围。
- [历史工程归档](archive/README.md)：`legacy-v0.4` 标签（`ed6a30a`）之前的历史 ADR、规格与早期计划文档（仅追溯用）。

## 许可与贡献

- [Apache-2.0](../LICENSE) · [NOTICE](../NOTICE) · [第三方权利与分发说明](../THIRD_PARTY.md)。
- [开发者约定](../AGENTS.md)：按改动影响选择检查，核心语义与受保护检查需独立审查。
