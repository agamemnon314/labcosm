# 项目文档

## 开始开发

- [开发指南](development.md)：工具链、桌面/WebGL2 构建、CLI、跨端与研究 Harness 命令。
- [当前进度与范围](status.md)：当前阶段（`S1–S6`）已实现能力与未进入阶段的明确边界。
- 阶段设计卡（五步研究闭环）：
  - [S1：单人原地人工设备检查](stages/S1-single-manual-work.md)
  - [S2：走到设备操作位与空间障碍](stages/S2-walk-to-station.md)
  - [S3：单人连续完成队列](stages/S3-sequential-task-queue.md)
  - [S4：途中/工作中靶向取消与统一清场](stages/S4-cancel-and-cleanup.md)
  - [S5：双人争抢与出发前预约](stages/S5-two-workers-reservation.md)
  - [S6：人机时间线分离与自主设备](stages/S6-autonomous-station.md)

## 长期研究知识库（Reference Research Harness）

- [机制与算法研究索引](research/README.md)：证据层级与研究入口。
- [五步研究驱动开发流程](research/workflow.md)：最小问题 → ILSpy/`rw_harness.py` 真源码研究 → 原版实机实验 → 最小真结构设计 → 实现与停步验收。
- [调研来源登记](research/source-register.md)：本地 `RimWorld 1.7.5028 rev893` 全量基准与历史 1.0 对照基线。
- [1.7.5028 本地源码指纹锁](../research/rimworld-1.7.5028.lock.json)：各阶段实际审阅文件的 SHA-256 与字节验证锁。
- [第三方依赖说明](../THIRD_PARTY.md)

## 验证与历史归档

- [验收矩阵与实测记录](verification.md)：`S1–S6` 手算/反例（`31/31`）、Node/WASM 一致性（`7/7`）、桌面 OpenGL 与浏览器 WebGL2 实测结果。
- [历史工程归档](archive/README.md)：`legacy-v0.4` 标签（`ed6a30a`）之前的历史 ADR、规格与早期计划文档（仅追溯用）。
