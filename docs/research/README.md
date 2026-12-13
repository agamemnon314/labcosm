# Labcosm 机制与算法知识库

这里保存外部资料及其取证范围。借鉴游戏机制时按[研究流程](workflow.md)核实。当前运营实验的可执行依据是[会话协议](../shift.md)和[共享工位测试](../../crates/sim-cli/tests/operations.rs)。

## 证据层级

| 层级 | 用途 | 不能据此声称 |
| --- | --- | --- |
| E1：固定版本源码、Defs、实机实验 | 验证实现与运行行为 | 未阅读的版本、未覆盖的运行路径 |
| E2：官方开发者演讲、专业算法著作 | 理解设计目标、选择算法 | RimWorld 实际采用某个算法 |
| E3：社区技术文档、Mod 源码 | 架构导航、扩展方式、已知痛点 | 未核实的原版调用链或当前版本行为 |
| E4：第三方机制拆解 | 提出问题与研究假设 | 原版事实或 PD 领域参数的真实性 |

E1 证据以 [来源登记](source-register.md)、[1.7.5028 本地源码指纹锁](../../research/rimworld-1.7.5028.lock.json) 与各阶段规格卡（[阶段规格索引](../README.md)）为准；历史 1.0 对照基线保留在 [固定源码审计](rimworld-source-audit.md) 和 [1.0 source lock](../../research/rimworld-source.lock.json)。现在仓库已接入本地 **`RimWorld 1.7.5028 rev893`** 全量反编译 + XML Def Harness（`scripts/research/rw_harness.py` + 仓库外 `ILSpy` GUI/CLI）。

## 按主题查资料

[S17.9–S20 设计依据](S17.9-S20-design-evidence.md)汇总本地 RimWorld 方法与指纹、XML 继承链，以及《缺氧》《异星工厂》的开发者资料。每条记录都对应一项设计取舍和验收反例。

| 研究主题 | 优先资源（编号见下） | PD World 核对重点 |
| --- | --- | --- |
| Pawn、ThinkTree、需求与行为 | R01–03, A02–04 | 决策与执行分离、fallback、需求积分、中断条件 |
| WorkGiver、JobDriver、Toil、预约 | R01–03, M01, M04 | 个体发现、任务生命周期、资源归属、失败清理 |
| Tick、离散事件、存档与重放 | R01, R05, A01, A05, M03 | 状态转换时刻、同刻仲裁、事件失效、跨端一致性 |
| Def、Entity、Component、数据驱动 | R01, R02, A04 | 配置与实例分离、组合扩展、版本与序列化 |
| Region、Room、寻路、空间查询 | R01, R04–05, A06–07, M03 | 动态地图、可达性、查询开销、路径失效、拥堵 |
| Bill、Recipe、库存和生产需求 | R01, R04, M04 | 物料守恒、任务来源、批量和自动补充 |
| 组织管理与混合调度 | R02–04, M01–02 | 自治、指派、队列、资源竞争及 APS 边界 |
| Storyteller、涌现、事件生成 | D01–02, R04, A08 | 外部扰动、损失与恢复、避免人为写死结果 |
| 测试、性能、Agent 评估 | A01, A05, A09, M03, T01–03 | 反事实对拍、性能基准、行为回归、管理成本 |

## R：RimWorld 机制与架构

| ID | 资源 | 用途及核实状态 |
| --- | --- | --- |
| R01 | [RimWorld Modding Reference](https://github.com/Dev-Jahn/rimworld-modding-reference) | E3；入口已复查，按架构、AI、Job、存档、多人同步和性能导航。逐章准确性、目标版本及许可证需按实际引用核实。 |
| R02 | [RimWorld AI Tutorial](https://github.com/CBornholdt/RimWorld-AI-Tutorial/wiki) | E3；Pawn AI、ThinkTree、JobGiver/WorkGiver 教学。此次 wiki 未能打开，保留为待复核线索，不作为已读证据。 |
| R03 | [RimWorld 1.0 固定反编译源码](https://github.com/josh-m/RW-Decompile/tree/d5bbfd741a46452bbfbec3a38b11a122f766f057) | E1；已有 28 文件固定证据，详见本项目源码审计与来源登记。 |
| R04 | [Game Design Lab: RimWorld](https://teemo.dev/game-design/rimworld/design/overview-notes/) | E4；入口已复查，系统拆解、需求、工作、经济、叙事、系统架构。不是原版技术规格。 |
| R05 | [RimWorld Under the Hood](https://www.simstructures.com/rimworld-under-the-hood/) | E4；入口已复查，ThinkTree、Tick、空间索引和区域寻路的技术导航；具体算法仍需源码确认。 |

R01 的 AI/Job 章节、R04 的 Work Priority 与 Systems Architecture 从各自首页目录进入。不要仅凭章节标题或搜索摘要断言源码行为。RimWorld 新版源码获取状态见来源登记；若新版不可达，不推断旧版本与新版相同。

## D：设计哲学

| ID | 资源 | 研究用途 |
| --- | --- | --- |
| D01 | Tynan Sylvester, *Designing Games: A Guide to Engineering Experiences* (O'Reilly) | E2；系统交互、激励、体验、涌现；书籍待读，不保存未授权全文。 |
| D02 | [GDC 2017: RimWorld — Contrarian, Ridiculous, and Impossible Game Design Methods](https://www.gdcvault.com/play/1024686/-RimWorld-Contrarian-Ridiculous-and) · [官方视频](https://www.youtube.com/watch?v=VdqhHKjepiE) | E2；官方摘要已复查。理解故事生成器、损失与恢复、哪些机制值得实现；不等于源码算法说明。 |

PD 的目标是可供管理者与科学 Agent 进行策略实验的世界，而非复刻故事生成器。应让瓶颈与行为后果从机制中产生，同时明确实验假设与校准范围。

## A：通用游戏 AI 与算法工程

[Game AI Pro](https://www.gameaipro.com/)（E2）官方目录已复查，章节可免费阅读，但作者保留版权且禁止第三方重新托管。这里只保存索引与自己的研究笔记。以下条目是阅读路线，不表示已完整读完或采用其算法。

| ID | 章节 / 主题 | PD 问题 |
| --- | --- | --- |
| A01 | Efficient, Event-Based Simulations — Rez Graham（2021） | 离散事件粒度、唤醒、事件成本 |
| A02 | Behavior Selection Algorithms: An Overview | 行为树、效用决策及其他选择方式的适用边界 |
| A03 | The Behavior Tree Starter Kit | 节点组合与运行状态 |
| A04 | Template Tricks for Data-Driven Behavior Trees — Anthony Francis（2021） | 数据驱动定义与类型安全 |
| A05 | Automated AI Testing: Simple tests will save you time — Malte Skarupke（2021） | 可重复行为测试、失败诊断 |
| A06 | Taming Spatial Queries — Eric Johnson（2021） | 设施与目标搜索、空间索引 |
| A07 | Planning Movement on Player-Modifiable Maps — Jurie Horneman（2021） | 地图修改与路径更新 |
| A08 | Knowledge is Power — Daniel Brewer（2021） | 个体知识、观察范围、信息表示 |
| A09 | AI-Driven Autoplay Agents for Prelaunch Game Tuning — Igor Borovikov（2021） | 自动运营测试、策略评估与标定 |

从官方目录查找章节及 PDF。不要把免费阅读误解为可再分发。

## M：Mod 与原版不足

这些项目是社区研究线索（E3），本次没有重新审计其源码、许可证或运行效果；具体采用前需读取固定版本。

| ID | 项目 | 研究问题 |
| --- | --- | --- |
| M01 | [Achtung2](https://github.com/pardeike/Achtung2) | 强制工作、任务队列、管理控制与批量操作 |
| M02 | [Adaptive Priorities](https://github.com/Encoded77/RimworldAdaptivePriorities) | 基于技能、兴趣等因素的分工策略 |
| M03 | [Performance Fish](https://github.com/bbradson/Performance-Fish) | 性能瓶颈与缓存、优化对行为语义的影响 |
| M04 | [Example Mending Job](https://rimworldwiki.com/wiki/Modding_Tutorials/Code_MendingJob) · [ExampleMending](https://github.com/RWDevathon/ExampleMending) | 自定义 JobDef、JobDriver、Toil 的完整扩展案例 |

## T：逆向、调试与行为对拍

以下为后续评估的工具入口，本次未安装或运行。第三方 MCP 不自动启用，不向其发送内部代码、实验数据或凭据。

| ID | 项目 | 研究用途 |
| --- | --- | --- |
| T01 | [RimBridgeServer](https://github.com/pardeike/RimBridgeServer) | 实机观察、控制与行为实验 |
| T02 | [GABS](https://github.com/pardeike/GABS) | 游戏启动、调试与 Agent 工具集成 |
| T03 | [DecompilerServer](https://github.com/pardeike/DecompilerServer) | 程序集与符号检索 |
| T04 | [RimSage](https://github.com/realloon/RimSage) | 源码与 Def 查询；需验证服务、版本与权限 |
| T05 | [rimworld-mod-mcp](https://github.com/GUOSHENGZHONG/rimworld-mod-mcp) | 本地程序集研究；需合法游戏副本并验证工具行为 |

## 研究成果如何沉淀

先读 [研究工作流](workflow.md)。新主题可新建独立研究笔记，使用该文件的证据模板；机制变更通过 ADR 或规格链接回笔记。不要把所有资料复制进 AGENTS.md，也不要将历史审计当作覆盖新版本的证据。

现有记录：[来源登记](source-register.md) · [源码审计](rimworld-source-audit.md) · [历史机制映射](rimworld-architecture-mapping.md) · [人员运行 ADR](../archive/legacy-v0.4/adr/0004-pawn-runtime-foundation.md)。

> 2026-12-09：历史 1.0 对照资料中的旧运行时、接口和测试名称不代表当前主干。当前阶段实现以 [状态页](../status.md) 为准；RimWorld 1.7 证据链以 lockfile 为准，Factorio/ONI 尚未达到同等源码审计深度。后续应按领域纵向追踪完整状态、调用链、失败处理与资源归属，而非仅寻找类名相似的参考点。
