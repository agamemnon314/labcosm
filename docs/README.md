# 项目文档

## 开始开发

- [开发指南](development.md)：工具链、构建、CLI、Agent 会话、测试及协作。
- [当前进度与范围](status.md)：已实现能力及后续边界。
- [已知限制](known-limitations.md)：尚未实现的模拟机制与平台限制。

## 长期研究知识库

- [机制与算法研究索引](research/README.md)：按主题查阅 RimWorld、游戏 AI 算法、Mod 与验证工具。
- [研究工作流](research/workflow.md)：证据层级、研究笔记、实现和验收要求。

## 架构与规格

- [ADR-0001：确定性内核与跨平台契约](adr/0001-architecture-and-determinism.md)（原始 v0.2 决策；客户端架构已演进）
- [ADR-0002：统一 Rust 客户端](adr/0002-unified-client.md)
- [ADR-0004：人员决策与任务运行基础](adr/0004-pawn-runtime-foundation.md)（当前引擎 0.3）
- [ADR-0003：任务发现、人员自治与管理指派](adr/0003-worker-autonomy-and-dispatch.md)（历史决策，已部分取代）
- [工作方式与任务指派](spec/worker-autonomy.md)：游戏操作、场景设置与 Agent 命令。
- [时间、命令、事件队列与重放语义](spec/time-and-command-semantics.md)（M0 基线）
- [PD 业务范围、生命周期与验收规格](spec/scope-and-scenarios.md)（M0 基线）
- [RimWorld 机制映射](research/rimworld-architecture-mapping.md)
- [源码审计、方法证据与适配](research/rimworld-source-audit.md)
- [调研来源台账](research/source-register.md)
- [固定参考源码与指纹](../research/rimworld-source.lock.json)
- [第三方依赖说明](../THIRD_PARTY.md)

## 验证

- [验收矩阵与测试记录](verification.md)：T01–T27，以及决策、队列、任务生命周期、需求积分、事件代次与跨端一致性测试。
- [性能基准](benchmarks.md)：v0.2 历史性能数据，不代表当前版本重新实测结果。

## 历史资料

[初始工程计划与 Codex 执行记录](archive/README.md)仅供追溯早期决策，不作为现行开发指令。
