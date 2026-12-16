# 参与 Labcosm 开发

[项目首页](README.md) · [文档目录](docs/README.md) · [直接运行](docs/getting-started.md)

Labcosm 把物理世界、自治班组和外部管理分开。先选一条与改动相关的运行路径，弄清谁持有状态，什么时候能观察到变化。

| 想了解或修改 | 从这里读 | 如何核对 |
| --- | --- | --- |
| 物理行为与实体状态 | [世界设计](docs/world.md) · [架构契约](docs/architecture.md) | [场景与命令行](docs/getting-started.md#无头模拟与复现) |
| 自治班组与外部策略 | [模拟接口](docs/simulation.md) · [班次](docs/shift.md) | [双人交接](docs/world.md#跟随一次双人交接) |
| 客户端、地图和回放 | [交互合同](docs/ux/CONTRACT.md) · [用户旅程](docs/ux/ACCEPTANCE.md) | [实机演示](docs/showcase.md) · [操作指南](docs/getting-started.md) |

工具链、构建和验证命令见[开发指南](docs/development.md)。先核对[当前范围](docs/status.md)，再按[贡献约定](AGENTS.md)选择检查。借鉴或核实游戏行为时，按[参考研究流程](docs/research/workflow.md)查证。

[阶段卡](docs/stages/README.md)、[旧版交互验收](docs/ux/README.md)和[实测记录](docs/verification.md)用于追溯当时的版本。
