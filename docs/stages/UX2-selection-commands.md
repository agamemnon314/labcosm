# UX2：选对象、下命令、看见真实结果

状态：planned。依赖：UX1 accepted。合同：UX-C02、C03、C05、C06、C07。

## 唯一问题

用户能否通过地图和对象上下文，完成一个真实样品处理循环，并知道为什么某步做不了？

## 可写范围与边界

sim-app 的 interaction、基础 Inspector、world_canvas/hit_test、hud 操作入口及测试；必要 readonly 投影只限 UX0 已列明的缺口。WorkerControl/PhysicalAction 的规则和执行保持不变。

不做复合自动操作链、通用任务队列、运行中施工或批量调度。多选只做人员框选/摘要/比较，需单 actor 的命令明确要求单选。

## 状态所有者

SelectionState 是唯一选择；CommandDraft 显式持有 actor/target/必要过程身份；TargetingState 是唯一活动工具；CommandProvider 描述可见能力，CommandSubmitter 负责统一提交。均隶属当前 Session generation。

## 实现顺序

1. 将不可为空的旧选择改为明确 None/单选/人员多选。先接人员与设备，再为旅程接样品/储位；列表与地图使用同一稳定身份。
2. 实现最小 Inspector：对象名、状态、相关数据、可用动作、阻塞理由。只做 J02 所需字段，深层信息留 UX4。
3. 建立小型类型化命令描述。读取现有 check_action；补齐参数前只给缺参提示，不伪造准入。移出 egui temp 的 operator。
4. 打通一个动作纵切，例如明确人员移动：Inspector/右键共用 provider，目标预览、取消、提交、受理/拒绝都成立，再接余下动作。
5. 规定 actor 路径：人员被选中后右键目标保持该人员 actor；从对象 Inspector 发起则显式选择并显示 actor。切会话/失效取消草稿。
6. 以真实原子动作完成 J02：前往、拾取、前往、装载、启动、等待、取回、归位。菜单用准确动作名，不承诺自动串联。
7. 停止人员使用公开 WorkerPort.submit(WorkerAction::Control(WorkerControl::Stop)) 或统一宿主 Command::WorkerControl，绑定人员与 job 并固定一条路径；内部 control_worker 不改为公开。StopAtSafePoint 显示等待安全位置，管理员 CancelJob 留开发工具。无停止 API 的过程不做万能取消。
8. 删除旧面板中第一对象回退、重复动作判断、重复快捷键和“取消最相关”。右键普通菜单/目标取消替换旧右键平移。
9. 将新世界 HUD 设为默认。暂留旧呈现路由只为已登记迁移，不接新能力。

## 核心反例

- 没有选择 / 多选时要单 actor / 当前选设备但没有 actor。
- 右键命中设备不能偷偷把 actor 改成主人员。
- 菜单打开后目标忙、被占用、过程身份变化；提交应重新校验。
- 取消/关窗口/切工具不发命令；失焦后释放鼠标不补一记点击。
- world A 的草稿不能作用于 world B 的同号对象。
- 暂停中提交保留暂停：即时效果照实显示，耗时部分等待推进。
- 相同动作从两入口得到同一具体意图、同一受阻原因，不能只是看起来用了同一个按钮组件。

## required_evidence

- 输入/选择/草稿状态测试与命令路径集成测试。
- 在固定手动场景中完成 J02；Native/Web 都通过真实界面操作，不借助脚本。
- 两端相关 J08；故意失败一个准入条件，记录用户能看懂的理由。
- 候选代码既有 CI 通过；当前关键取消能力从真实 API 核对。
- reviewer 从未选状态完成一遍关键动作，不用阅读代码猜入口。

## 迁移删除 / 停止

M02、M03、M05 完成；M11 世界输入完成。移除旧 egui operator key、普通 CancelMostRelevant、first/primary 执行回退和各面板的独立动作实现。

J02 仍依赖隐藏的默认样品/人员、自动脚本、管理员干预或新队列时不接受。完成后停 review，UX3 再做持久化。
