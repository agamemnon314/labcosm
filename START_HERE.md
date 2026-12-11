# Labcosm UI/UX 重建：Codex 执行包

日期：2026-12-11。适用项目：AI4Lab / Labcosm。源码参考基线：cba10eccd77aa522d1568504ee6f8f56f1e6b8ea。

这是待采纳的执行方案，不是已完成的 UI 重构，也不是对后续所有阶段的自动授权。本次只核对了源码、仓库规则、现有验证脚本与 Codex 官方说明，没有运行新的游戏 GUI 或宣称原生/Web 体验已通过。

## 从哪里开始

1. 阅读 [总计划](docs/ux/PLAN.md)，确定产品范围与阶段顺序。
2. 阅读 [交互合同](docs/ux/CONTRACT.md) 与 [验收合同](docs/ux/ACCEPTANCE.md)。
3. 把本包的 docs/ux 与八张 docs/stages/UX 阶段卡作为 proposed 计划导入工作分支。保留仓库已有文档与历史阶段卡。
4. 在 UX0 中按 [AGENTS 增补建议](AGENTS_UI_APPEND.md) 准备规则修改提案，独立审查采纳后再写入自动加载的 AGENTS。采纳前原规则继续有效；UI 证据适配和批量推进政策分别审查。
5. 使用 [启动提示词](docs/ux/PROMPTS.md) 明确授权 UX0；它会核对实际 HEAD、环境、研究证据与政策变更。
6. UX0 审查通过后，再开始下一张卡。后续可以一次授权一个明确阶段范围，并指定独立审查门；不能把“请制定计划”当作实施授权。

## 本包的职责划分

| 文件 | 唯一职责 |
| --- | --- |
| docs/ux/PLAN.md | 总目标、依赖、架构落点、约束与完整路线 |
| docs/ux/CONTRACT.md | 版本化的用户交互语义 |
| docs/ux/ACCEPTANCE.md | 用户旅程、失败路径、验证命令、证据标准 |
| docs/ux/STATE.json | 实施期间的唯一进度与恢复入口 |
| docs/ux/DECISIONS.md | 已提出的关键决定、旧实现迁移表、范围外事项 |
| docs/ux/PROMPTS.md | 启动、实施、恢复、独立审查、有限批量执行提示词 |
| docs/ux/templates/REVIEW.md | 每阶段一份证据与审查记录 |
| docs/stages/UX0–UX7 | 阶段问题、读写范围、执行步骤、验收与退出条件 |

不要把这些文件全部复制进 AGENTS，也不要在每次任务里重述整份计划。稳定规则负责指向当前合同、STATE 与唯一 active 阶段。

本包中的新增类型名、文件名和检查脚本名均为建议落点；执行时先复用现有实现，再由 UX0 固定必要映射。已经存在的命令与拟新增的命令在验收合同中分开列出。
