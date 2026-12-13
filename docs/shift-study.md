# 自治研究接口

仅 shift-v2 接受 `sim-cli shift case.json result.json --study policy.json`。省略此参数沿用原输入、回放和报告格式。研究配置存入检查点并在回放前比较。恢复时提供相同配置。启用时结果中的 study 给出全部干预。未知版本、未知字段与重复开关均拒绝。

```json
{"version":"autonomy-study-v1","ablate":["A01","A03"]}
```

空数组为对照。开关由班次宿主传给个人信箱或同拍裁决，不改变物理门槛、技能、拒绝权或见证要求。

| 开关 | 唯一干预 |
|---|---|
| A01 | 除必要见证邀请外，禁止以求助认领无主工作 |
| A02 | 根据本人名下已声明选项判断求助必要性，忽略当前可行性 |
| A03 | 有可执行的工作候选时推迟普通求助，含尚待对方同意的联合操作提议，不含只提供见证的提议 |
| A04 | 取消协助加分，保留拒绝 |
| A05 | 请求期限从四拍改为八拍 |
| A06 | 提交阶段同层冲突倒序裁决，见证配对顺序保持不变 |
| A07 | 停用主动等待 |
| A08 | 只维修本人信箱中的就绪步骤涉及的设备 |

从 facts 的 ask、accept、decline、expired、stale 与 start 重建请求生命周期。decisions 为提议与冲突记录，只有实际 start 导致物理作业。无排班的历史样本不提供工时证据。带日历的实验见[工时账](shift-calendar.md)。

## 候选和责任

```json
{
  "version":"autonomy-study-v1",
  "policy":{"priority":"conditional","persistence":"event","prediction":"local","learning":"feedback","arbitration":"rotate","fallback":true},
  "organization":[
    {"experiments":["E1"],"lead":1,"restrictions":[{"worker":1,"right":"delegate","effect":{"kind":"petition","approver":2,"delay":1}}]},
    {"steps":["E1.1"],"executor":2}
  ]
}
```

上述示例可用于 handoff 输入。范围内的实验共享 lead，限定原有可认领人，已指定负责人不可冲突。该责任沿所有依赖继承，步骤 executor 仅缩小可执行人集合，负责人仍须邀请并得到同意。双人工作由负责人和声明的见证共同完成。范围取 experiments 与 steps 交集，省略或空集表示全部。相同权利在相同人和步骤上不允许规则重叠。

权利为 execute、delegate、accept、transfer。默认延用既有授权，deny 拒绝，petition 在该人的候选里产生申请。移交属于管理命令，可禁止，不支持个人代批。审批人必须实名，空缺时一直待定。通用规则覆盖审批人本人时禁止自批，该人的请求也会待定。指定本人审批直接报配置错误。每人每拍至多处理一件到期申请，离岗、恢复、作业、已有承诺或管理等待时暂停。答复占用当拍选择，下一拍生效，按人、步骤和权利绑定。已开工或终止的申请清除。office.messages 保存时间和双方身份。

- priority 默认 flat 沿用统一评分，layered 在同一责任等级优先立即工作和见证，之后沟通，最后等待。conditional 提升预计已无余量的可执行工作。prediction 设为 none 时移除时间成本和余量的排序作用，物理工时约束继续生效。
- persistence 默认 reconsider。keep 在最高层仍然可行时保留同一提议，event 在可行集合、动作类型或层级改变时重选。每拍重建本人的准入候选，等待的倒计时不触发重选。保留的是提议，联合配对或物理冲突可能改变执行。
- learning 默认 practice，none 忽略经验、切换和失败退避。feedback 另在拒绝或到期后按请求窗口对该步骤、该同事退避。负值拒绝和能力约束不变。
- arbitration 默认 stable。rotate 以世界拍数对当拍提议者轮换，随后仍先处理直接认领。fallback 仅在首次普通开工失败后重试本人已提出、相同等级、无需见证的备选。逐次核对责任、技能、准入和工时。
