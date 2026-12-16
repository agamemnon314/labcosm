# Labcosm 文档

[项目首页](../README.md) · [首次运行](getting-started.md) · [实机演示](showcase.md) · [参与开发](../START_HERE.md)

## 认识这座实验室

| 从哪个问题开始 | 阅读路径 |
| --- | --- |
| 没人派工时，班组怎样继续工作？ | [跟随一次双人交接](world.md#跟随一次双人交接) → [从个人选择到协作](world.md#哪些决定留给现场) |
| 一个局部故障怎样影响整间实验室？ | [人、机、料、法、环](world.md#放大到整间实验室) → [设备与环境示例](status.md) |
| 想接入自己的程序，先运行什么？ | [运行与接入](simulation.md) → [选择协议](shift.md) |

## 在客户端里试一试

| 我想…… | 从这里开始 |
| --- | --- |
| 看四种策略如何带同一个班组 | [经营挑战](campaign.md) · [四路动图](media/campaign-demo.webp) · [搬迁前后对照](media/campaign-adaptation.webp) |
| 自己安排工作，试完再返回 | [经营练习](operations.md) |
| 处理样品、维修设备、查找物料 | [第一份样品](getting-started.md#处理一份样品) |
| 保存现场或修改实验室平面图 | [存档与布局](getting-started.md#保存进度和修改布局) · [五区合图](../scenarios/maps/five_suite_lab.json) |
| 判断试玩改版是否有用 | [公开案例](campaign.md#看一次改版的得失) · [留出比较](campaign.md#留出任务的探索性比较) |

## 运行模拟与接入策略

先用[命令行示例](getting-started.md#无头模拟与复现)运行一个没有订单的世界，再按问题选择接口。

- **设备何时释放，结果何时可用**　[共享工位](shift.md#共享工位--operations-pilot-v1) · [可运行输入与断言](../crates/sim-cli/tests/operations.rs)
- **班组如何协作**　[班次与管理权限](shift.md) · [自治对照](shift-study.md) · [班表与工时](shift-calendar.md)
- **如何连接自己的控制器**　[经营练习的无头会话](operations.md#无头运行) · [经营挑战的命令与复验](campaign.md#实现与复验)

## 理解和修改实现

| 主题 | 文档 |
| --- | --- |
| 构建与验证 | [开发指南](development.md) · [CI](../.github/workflows/ci.yml) · [贡献约定](../AGENTS.md) |
| 模块与状态 | [代码导览](world.md#从界面到内核) · [架构契约](architecture.md) · [领域设计](design-philosophy-5m1e.md) |
| 客户端 | [交互合同](ux/CONTRACT.md) · [用户旅程](ux/ACCEPTANCE.md) |
| 机制研究 | [研究索引](research/README.md) · [取证流程](research/workflow.md) · [来源](research/source-register.md) · [版本锁](../research/rimworld-1.7.5028.lock.json) |
| 分发 | [许可证](../LICENSE) · [NOTICE](../NOTICE) · [第三方权利](../THIRD_PARTY.md) |

## 版本与历史

[当前范围和兼容性](status.md) · [实测记录](verification.md) · [阶段索引](stages/README.md) · [UX 验收](ux/README.md) · [早期归档](archive/README.md)
