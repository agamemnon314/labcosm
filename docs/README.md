# 项目文档

更新时间：2026-12-09。当前实现以 [状态页](status.md) 为准；`stages/` 是各阶段形成时的规格和证据记录，不是实时功能清单。

## 车间地图

在模拟器右上角打开 **车间地图**。默认的 NIBRT 整厂平面图有 26 个工位和 83 件家具。在 **载入参观图** 中切换到含 G032 独立展厅的五区合图，可查看全部 30 个工位和 97 件家具。[五区合图场景](../scenarios/maps/five_suite_lab.json)

点击分区或设备查看详情，使用移动、放设备、砌墙、开门和移除工具调整布局。**保存布局** 写入本机用户目录或当前浏览器的本地存储。**导入 / 导出** 可交换场景 JSON。**返回现场** 可继续原有模拟，**以此图新开模拟** 从布局初始状态开始。[UI3 阶段卡](stages/UI3-facility-map-editor.md)

## 开始开发

- [开发指南](development.md)：工具链、桌面/WebGL2 构建、CLI、跨端与研究 Harness 命令。
- [五维领域设计总纲（历史文件名 5M1E）](design-philosophy-5m1e.md)：人·机·料·法·环正交领域模型、`Def`–`State` 分离、叙事性功能美术与路线 A（`S13 → UI2 → S14 → S15 → S16`）总览。
- [架构契约与单向边界](architecture.md)：四层依赖铁律、单一写入者登记表与体量守卫门禁。
- [当前进度与范围](status.md)：S1–S17、UI1–UI3、已知限制与分支状态。
- 阶段设计卡（五步研究闭环）：
  - **S17.9–S20 的实现与验收**：[完整路线与原提案验收矩阵](stages/S17.9-S20-roadmap.md) · [本地 RimWorld 及其他游戏的设计依据](research/S17.9-S20-design-evidence.md)。[验收记录与运行方法](stages/S20-implementation-review.md)。
  - `S1–S6` 基础闭环：[S1](stages/S1-single-manual-work.md) · [S2](stages/S2-walk-to-station.md) · [S3](stages/S3-sequential-task-queue.md) · [S4](stages/S4-cancel-and-cleanup.md) · [S5](stages/S5-two-workers-reservation.md) · [S6](stages/S6-autonomous-station.md)
  - `S7–S10.3` 物料、流水线与架构重置：[S7](stages/S7-save-load-replay.md) · [S8](stages/S8-physical-sample-lifecycle.md) · [S9](stages/S9-reagent-consumables.md) · [S10](stages/S10-two-station-pipeline.md) · [S10.1](stages/S10.1-foundation-consolidation.md) · [S10.2](stages/S10.2-navigation-grid-and-detour-bench.md) · [S10.3](stages/S10.3-architecture-reset.md)
  - `S11–S12` 图排程、批工艺、策略、班次与协同：[S11.1](stages/S11.1-task-graph-and-gpr.md) · [S11.2](stages/S11.2-batch-and-machine-state-cip.md) · [S11.3](stages/S11.3-game-ai-job-engine-and-bioprocess.md) · [S11.4](stages/S11.4-semantics-and-lease-consolidation.md) · [S11.5](stages/S11.5-policy-and-readyset.md) · [S12](stages/S12-cooperative-work-and-shifts.md)
  - `UI1` 空间布局与 60-FPS 矢量表现：[UI1](stages/UI1-visual-animation-and-hud.md)
  - `S13`（5M1E 原型目录与多格/多操作位设备）：[S13](stages/S13-catalog-and-multicell-stations.md)
  - `UI2`（五维原型功能美术与空间 `TaskGraph` DAG）：[UI2](stages/UI2-diegetic-art-and-dag-view.md)
  - `S14`（多房间隔离、气闸通行与洁净度闭环）：[S14](stages/S14-multiroom-airlocks-and-cleanroom.md)
  - `S15`（冷链温敏样本暴露与 `SopDef` 标准工艺模板）：[S15](stages/S15-cold-chain-and-sop.md)
  - `S16`（洁净更衣分段驻留与人员疲劳/休整滞回闭环）：[S16](stages/S16-cleanroom-gowning-and-fatigue.md)

  - `S17` 独立物理世界与可选工作流 · [总计划](stages/S17-physical-world-core-plan.md) · [过程和持有](stages/S17.1-process-and-custody.md) · [适配器](stages/S17.2-workflow-adapter.md) · [准入](stages/S17.3-action-gates.md) · [协同](stages/S17.4-cooperation-and-recovery.md) · [批处理](stages/S17.5-equipment-batches.md) · [人员与气闸](stages/S17.6-personnel-and-airlocks.md) · [装配](stages/S17.7-physical-assembly.md) · [评审](stages/S17-review.md)
  - `UI3`（车间地图编辑与共享画布）：[UI3](stages/UI3-facility-map-editor.md)

## 长期研究知识库（Reference Research Harness）

- [机制与算法研究索引](research/README.md)：证据层级与研究入口。
- [五步研究驱动开发流程](research/workflow.md)：最小问题 → ILSpy/`rw_harness.py` 真源码研究 → 原版实机实验 → 最小真结构设计 → 实现与停步验收。
- [调研来源登记](research/source-register.md)：本地 `RimWorld 1.7.5028 rev893` 全量基准与历史 1.0 对照基线。
- [1.7.5028 本地源码指纹锁](../research/rimworld-1.7.5028.lock.json)：各阶段实际审阅文件的 SHA-256 与字节验证锁。
- [第三方依赖说明](../THIRD_PARTY.md)

## 验证与历史归档

- [验收矩阵与实测记录](verification.md)：分阶段验证记录与历史基线；最新覆盖范围、实测出处及未复核说明。
- [历史工程归档](archive/README.md)：`legacy-v0.4` 标签（`ed6a30a`）之前的历史 ADR、规格与早期计划文档（仅追溯用）。

## 许可与贡献

- [Apache-2.0](../LICENSE) · [NOTICE](../NOTICE) · [第三方权利与分发说明](../THIRD_PARTY.md)。
- [开发者约定](../AGENTS.md)：基于证据、最小场景、手算反例、单阶段验收。
