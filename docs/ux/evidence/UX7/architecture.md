# 状态所有者与实际调用路径

候选 faacaaa9033752f60af2dfc07019be746e32e6a0。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

Native 和 Web 在 main.rs 和 lib.rs 各自构建同一 PdLabApp，页面替换由 PdLabApp::replace_session 负责。地图、普通管理与开发任务图共用 SelectedTarget。Session::select 更新运行选择，布局的选择与撤销由 MapEditor 持有。Draft::check 在预览与 Session::submit_draft 提交处检查权限、目标与会话代次。物理动作仍由 Core 受理。

世界时钟从 Session::advance 推进。普通和开发模式共享同一 Session。保存通过 Session::capture 和 save_transaction 的票据事务完成；恢复完整候选后才替换活动会话。MapCamera::update_in 统一处理画布输入，实际投影使用同一个 MapCamera::projection_in。开发任务图选择、命令消息和场景替换的调用链逐项复核。

候选架构守卫检查 291 个文件，R1–R4 均为 0。静态定位记录含 18 个符号的提交内行号及 Git blob，便于独立复核。


InputRouter 取各个键事件携带的修饰键。系统组合与裸键即使同帧出现也各自保留输入归属。

- cleanup-audit.json · 7c1029005b7a447e076f48a5428ae8013b5ca0a65aa8eb8edefb7d54f3d2734a
