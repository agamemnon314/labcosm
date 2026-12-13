# Labcosm 从这里开始

- [当前进度](docs/status.md)列出已实现的功能和已知边界。当前工作区使用 V8 快照，冻结版 Physical World Core v1 使用 V7。
- [无头班次与运营协议](docs/shift.md)说明单步班次、多步骤自治、预演、研发和共享工位。只核查延迟报告时运行 `cargo test --locked -p sim-cli --test operations`。
- [开发指引](AGENTS.md)说明如何按改动影响选择验证。[开发指南](docs/development.md)列出实际构建命令。
- [架构文档](docs/architecture.md)记录状态归属和模块依赖。[交互合同](docs/ux/CONTRACT.md)和[用户旅程](docs/ux/ACCEPTANCE.md)可用于核对现有功能。
- [参考研究流程](docs/research/workflow.md)用于借鉴游戏机制或核实游戏行为。

[UX0–UX7](docs/ux/README.md) 已完成。无需重装执行包、追加旧指令或重启 UX0。技术栈与美术路线开放，选型尚未决定。历史卡、示例提示词和选型草案不会自动启动任务。
