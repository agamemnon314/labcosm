# M04 普通内存快照退役

候选 7636cba2ff723a220be8b8a10ccf2b55c0924b52。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

旧的 saved_snapshot_json 以及 F5、F9 直连已删除。原生在世界焦点用 Ctrl+S / Ctrl+O；Web 保留浏览器组合键，两端的菜单走同一持久事务。开发工具中保留的历史动作枚举名 QuickSaveSnapshot / QuickLoadSnapshot 也路由到同一保存服务。裸 V8 快照缺少运行与控制来源，无法冒充命名槽。
