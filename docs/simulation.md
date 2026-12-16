# 用程序观察和干预实验室

[文档目录](README.md) · [世界设计](world.md) · [会话协议](shift.md) · [构建指南](development.md)

## 运行一个自治班次

从仓库根目录执行，输出文件名可以自行更换。

```sh
cargo run --locked -p sim-cli -- shift scenarios/shifts/handoff.json handoff-trace.json
```

打开 `handoff-trace.json`。`mode` 为 `none`，表示没有外部管理者。`decisions` 记录个人当时考虑的选项，`facts` 记录实际发生的事件。找到第 2 拍的 `ask`，然后检查谁在第 3 拍开工、谁在第 7 拍取得交付。[逐项对照](world.md#跟随一次双人交接)

## 从同一个时刻继续

```sh
cargo run --locked -p sim-cli -- shift scenarios/shifts/handoff.json first.json --save-at 3 saved.json
cargo run --locked -p sim-cli -- shift scenarios/shifts/handoff.json second.json --resume saved.json
```

第 3 拍的断点保留了已经发出的请求。使用同一输入续跑，比较 `second.json` 和完整运行的 `facts`。若要研究另一种安排，先查[会话与复盘](shift.md#会话与复盘)中 `--fork` 允许改变的内容。已发生的事实不能回写。

## 接入一个管理者

在 `shift-v2` 中追加 `--session assign`，宿主会在标准输出发送观察，等待标准输入返回同拍的一行 JSON。要在一次观察时保持原安排，可以只提交空命令组。下面的形式仅适用于第 0 拍。

```json
{"version":"shift-v2","tick":0,"actions":[],"next_tick":4}
```

这里预约第 4 拍再次观察，期间也可能因事件提前收到消息。继续回复时使用新观察中的 `tick`，把 `next_tick` 设在此后。收到 `end: true` 后停止。`assign` 允许委派实验负责人，`full` 还开放启动、等待与停止等控制。具体动作字段见[班次协议](shift.md)。宿主检查提交，人员和设备是否真正开始工作还要看后续回执。

## 选择合适的模拟入口

| 要隔离观察的现象 | 入口和数据 |
| --- | --- |
| 没有订单时的物理变化 | [纯物理世界与命令脚本](getting-started.md#无头模拟与复现) |
| 个人选择怎样影响班组 | [多步骤班次](shift.md#多步骤自治班次--shift-v2) · [班表](shift-calendar.md) · [自治对照](shift-study.md) |
| 释放设备后是否应等待报告 | [单工位](shift.md#共享工位--operations-pilot-v1) · [可执行例子](../crates/sim-cli/tests/operations.rs) |
| 只用已知规则预演下一步 | [管理预演](shift.md#forecast-v1) |
| 询问人员、查看局部相机或尝试分支 | [经营练习](operations.md) |
| 重建一局多项目经营过程 | [经营挑战](campaign.md#实现与复验) |

**受测策略只能读取获准的观察。** 启动用的完整场景、断点、未公开抽样和事后记录交给可信宿主管理。命令被接受、物理完成、资源释放和结果可见要分别判断。不同会话的指令、输出和恢复能力不能混用。
