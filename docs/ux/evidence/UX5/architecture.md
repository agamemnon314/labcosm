# Core 事实、增量消息与有界 UI 状态

候选 0183b71af2a6e9d8729bda484bb08c28702b4700。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

当前条件直接来自 StationView.service、supply_interrupted、RoomCapability。最近物理历史最多 128 条，物理事件游标在世界替换时移动到原有末尾。增量只写会话通知，旧事件只有查阅时显示。每个会话最多保留 96 条告警变化、32 条消息；事件归属和导航使用类型及会话代次。初次观察到故障的时间与真实可见物理事件时刻分别标记。参考游戏仅做静态审计。

- design.md · 5362316720bbc22f82b388d548e059a7dc56cd674489f559de6d3bd84acb6403
- reference.md · 7791a906496dc443564c646941e6d7ec86a879affbf37d65a7da17c998df231a
