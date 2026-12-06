# CURRENT_STATE

- 当前里程碑：**M6（已完成全部交付与验收，范围严格截止于 M6）**
- 更新时间：2026-12-06
- 仓库分支与基线：`main`

## 已完成项
1. 完成 `M0`–`M6` 全部交付物：`sim-core`、`sim-cli`、`sim-wasm` 3-crate Rust DES 内核与工具、31×20 六分区 RimWorld × Factorio 风格 TypeScript/Canvas 2D Web 客户端、7 套场景及命令夹具、全量 `T01`–`T20` 验收、性能基准报告与文档体系。
2. 完整记录第三方依赖（[THIRD_PARTY.md](THIRD_PARTY.md)）、机制调研来源边界（[docs/research/source-register.md](docs/research/source-register.md)）、验收矩阵（[docs/verification.md](docs/verification.md)）、性能基准（[docs/benchmarks.md](docs/benchmarks.md)）与已知限制（[docs/known-limitations.md](docs/known-limitations.md)）。
3. 完成真实浏览器交互与视觉对照走查（`http://127.0.0.1:8000/`），并确认 `?wasm_url=./pkg/missing.wasm` 时严格拦截失败、不退回 JS 假数据。

## 后续工作（本轮之外）
- 仓库根许可证（`LICENSE`）待项目负责人决策后补充；
- 下一阶段（v0.3+）再行评估真实生化动力学、随机实验成功率、科研决策智能体（LLM/BO）及写时复制优化。
