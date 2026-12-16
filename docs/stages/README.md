# Labcosm 阶段索引

[文档目录](../README.md) · [当前范围](../status.md) · [实测记录](../verification.md) · [早期归档](../archive/README.md)

阶段卡描述当时的方案、版本和验收范围。当前工作按[开发约定](../../AGENTS.md)选择检查。[E0](E0-development-policy.md)记录了规则调整。

## 世界与作业

| 主题 | 设计与验收 |
| --- | --- |
| 设备完工和局部决策 | [S21.1 清洗与释放](S21.1-operation-effects.md) · [S21.2 故障恢复](S21.2-local-recovery.md) |
| 容器和测量 | [S22.1 分样](S22.1-aliquot.md) · [S22.2 取样读数](S22.2-destructive-reading.md) |
| 温控设备 | [S23.1 温控循环](S23.1-thermal-cycle.md) |
| Physical World Core v1 | [V7 历史范围与压测](physical-core-v1.md) · [S20.9 冻结验收](S20.9-acceptance.md) |

## 客户端与美术

- [AD1 美术方向](AD1-art-direction.md) · [AD2 夜班现场](AD2-night-shift.md) · [AD3 客户端](AD3-client.md)
- [UX0 基线](UX0-baseline-and-contract.md) · [UX1 会话和输入](UX1-shell-session-input.md) · [UX2 选择与命令](UX2-selection-commands.md) · [UX3 存档](UX3-save-load.md)
- [UX4 检视与管理](UX4-inspect-management-overlay.md) · [UX5 消息](UX5-alerts-history.md) · [UX6 编辑器](UX6-editor-devtools.md) · [UX7 整合](UX7-integration-retirement.md) · [原始验收记录](../ux/README.md)

## 物理内核与早期界面

- `S1–S6` 基础闭环　[S1](S1-single-manual-work.md) · [S2](S2-walk-to-station.md) · [S3](S3-sequential-task-queue.md) · [S4](S4-cancel-and-cleanup.md) · [S5](S5-two-workers-reservation.md) · [S6](S6-autonomous-station.md)
- `S7–S10.3` 物料、流水线与架构重置　[S7](S7-save-load-replay.md) · [S8](S8-physical-sample-lifecycle.md) · [S9](S9-reagent-consumables.md) · [S10](S10-two-station-pipeline.md) · [S10.1](S10.1-foundation-consolidation.md) · [S10.2](S10.2-navigation-grid-and-detour-bench.md) · [S10.3](S10.3-architecture-reset.md)
- `S11–S12` 图排程、批工艺、策略、班次与协同　[S11.1](S11.1-task-graph-and-gpr.md) · [S11.2](S11.2-batch-and-machine-state-cip.md) · [S11.3](S11.3-game-ai-job-engine-and-bioprocess.md) · [S11.4](S11.4-semantics-and-lease-consolidation.md) · [S11.5](S11.5-policy-and-readyset.md) · [S12](S12-cooperative-work-and-shifts.md)
- `UI1–UI3` 画布、5M1E 功能美术与车间地图编辑　[UI1](UI1-visual-animation-and-hud.md) · [UI2](UI2-diegetic-art-and-dag-view.md) · [UI3](UI3-facility-map-editor.md)
- `S13–S16` 5M1E 实体深化　[S13](S13-catalog-and-multicell-stations.md) · [S14](S14-multiroom-airlocks-and-cleanroom.md) · [S15](S15-cold-chain-and-sop.md) · [S16](S16-cleanroom-gowning-and-fatigue.md)
- `S17.0–S17.8` 独立物理世界与可选工作流　[总计划](S17-physical-world-core-plan.md) · [S17.1](S17.1-process-and-custody.md) · [S17.2](S17.2-workflow-adapter.md) · [S17.3](S17.3-action-gates.md) · [S17.4](S17.4-cooperation-and-recovery.md) · [S17.5](S17.5-equipment-batches.md) · [S17.6](S17.6-personnel-and-airlocks.md) · [S17.7](S17.7-physical-assembly.md) · [S17.8](S17.8-physical-release.md) · [S17 评审](S17-review.md)
- `S17.9–S20.4` 物理能力体系升级　[总路线图](S17.9-S20-roadmap.md) · [S17.9a](S17.9a-process-identity.md) · [S17.9b](S17.9b-action-authority.md) · [S18.1](S18.1-skill-practice.md) · [S18.2](S18.2-training-credentials.md) · [S19.1](S19.1-operation-definitions.md) · [S19.2](S19.2-equipment-maintenance.md) · [S20.1](S20.1-room-function.md) · [S20.2](S20.2-interlocked-airlock.md) · [S20.3](S20.3-autonomous-environment.md) · [S20.4](S20.4-physical-core-acceptance.md) · [十卡验收](S20-implementation-review.md) · [设计依据](../research/S17.9-S20-design-evidence.md)
- `S20.5–S20.8 + UI4` 物理世界巩固与功能美术闭环（**Physical World Core v1**）　[S20.5](S20.5-invert-workflow-deps.md) · [S20.6](S20.6-rules-and-observation.md) · [UI4](UI4-diegetic-art-and-controls.md) · [S20.7](S20.7-nibrt-stress-and-fuzz.md) · [S20.8](S20.8-ci-and-docs-freeze.md)
