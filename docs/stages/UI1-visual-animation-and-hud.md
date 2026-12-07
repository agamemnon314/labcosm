# UI1：UI 空间布局、60-FPS 插值动画与纯程序化 2.5D 实验室视觉重塑

- 阶段卡：**UI1（`Visual, Animation & RimWorld-Grounded Spatial HUD`）**
- 维护日期：2026-12-07
- 上游 E1 证据基线：**RimWorld `1.7.5028 rev893`**（指纹锁 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)）
- 前置阶段：[S6：人员可以离开，设备继续运行](S6-autonomous-station.md)
- 版权红线：严禁拷贝任何 RimWorld 贴图（`.png`/`.dds`）、音效、C# 源码或 XML；仅提炼机制原理并以 **100% 原创 Rust 程序化矢量绘制** 实现。

---

## Step 1：提出本阶段的最小问题与严格隔离边界

### 本阶段唯一核心问题
> **在不改动 `sim-core` 任何离散整数 Tick 规则、`WorldView` 数据结构与 `state_digest()` 哈希的前提下，如何借鉴 RimWorld 1.7 将“每秒 1 格的离散模拟”转化为流畅 60-FPS 连续移动、清晰朝向/作业动作、有立体层级的建筑设备、以及高可读性的浮动空间 HUD（`ColonistBar` + `InspectPane/ITab` + 矢量图标 `Gizmo` + `TimeControls`），并由桌面 OpenGL 与浏览器 WebGL2 共享完全同一套实现？**

### 严格边界
- **不改模拟逻辑**：抵达时刻、完工时刻、预约与等待仲裁、摘要哈希保持 S1–S6 原样；`World::subtick_progress()` 仅以只读方式暴露给呈现层（位于 `WorldView` 之外）。
- **零外部美术资源依赖**：全部墙体、地砖、分析工作台、示波器、人物朝向/半身像、选择框、`Fleck` 微粒与 `Gizmo` 矢量图标均由 `egui::Painter` 在 `crates/sim-app` 原创绘制。
- **双端零平台崩溃**：禁用 `std::time::Instant`（在 `wasm32` 会 panic），统一使用 `ctx.input(|i| i.time)` 驱动插值、弹簧、选择框回弹、示波波形与提示淡出。

---

## Step 2：Reference Research（`RimWorld 1.7.5028 rev893` 真源码追踪）

以下 24 份 UI 与渲染类均已实读本地 `RimWorld 1.7.5028 rev893` 反编译源码并锁入 [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json)（`UI1` 阶段）：

1. **连续移动插值与帧率无关弹簧 (`Verse/PawnTweener.cs`, `Verse/Pawn_DrawTracker.cs`)**：
   - `PawnTweener.TweenedPosRoot()`（`PawnTweener.cs:89-120`）用 `nextCell * MovePercentage + Position * (1 - MovePercentage)` 将离散格子跳转平滑插值为连续坐标，并在第 116 行叠加 `PawnCollisionTweenerUtility.PawnCollisionPosOffsetFor(pawn)`（多人同格站位按正多边形散开、会车按垂直法向错行）。
   - `PreDrawPosCalculation()`（第 37–73 行）以 `0.09f * (RealTime.deltaTime * 60f * tickRateMultiplier)` 朝目标点做指数平滑收拢，在低倍速或暂停步进时消除瞬移撕裂感。
   - `Pawn_DrawTracker.DrawPos`（`Pawn_DrawTracker.cs:28-35`）在呈现层叠加 `tweener.TweenedPos + leaner.LeanOffset + ...`，从不回写 `pawn.Position`。
2. **明确朝向与工作倾身 (`Verse/Pawn_RotationTracker.cs`, `Verse/PawnLeaner.cs`, `Verse/PawnRenderer.cs`)**：
   - `UpdateRotation()`（`Pawn_RotationTracker.cs:19-65`）移动时优先 `FaceAdjacentCell(pather.nextCell)` 朝下一格前行方向，停下执行工作时调用 `FaceTarget(curDriver.rotateToFace)` 面向设备占地格。
   - `PawnRenderer` 先画地面阴影（`DrawShadowInternal`，第 177–200 行），再分层绘制身体与头部方向特征，使朝北面向工作台或朝南休闲脱岗一目了然。
3. **四邻位拼接墙体与世界空间进度条 (`Verse/Graphic_Linked.cs`, `Verse/GenDraw.cs`)**：
   - `Graphic_Linked.LinkedDrawMatFrom()`（`Graphic_Linked.cs:49-64`）对 N/E/S/W 四向邻格做 `4-bit` 位掩码拼接，消除孤立砖块与锯齿接缝。
   - `GenDraw.DrawFillableBar()`（`GenDraw.cs:613-647`）绘制带边距底槽与填充前景条的世界内工作进度条。
4. **选框动画与名字牌 (`RimWorld/SelectionDrawer.cs`, `SelectionDrawerUtility.cs`, `Verse/GenMapUI.cs`, `RimWorld/OverlayDrawer.cs`)**：
   - `SelectionDrawerUtility.CalculateSelectionBracketPositionsWorld()`（第 31–52 行）使用 `SelJumpDuration = 0.07f`、`SelJumpDistance = 0.2f` 让四角 `SelectionBracket` 在选中瞬间向内弹跳收缩。
   - `GenMapUI.DrawPawnLabel()`（`GenMapUI.cs:87-132`）用半透明暗色胶囊底衬配极细状态底线替代浮在亮地板上的裸文字。
5. **空间 HUD 四角布局 (`RimWorld/UIRoot_Play.cs`, `MapInterface.cs`, `ColonistBarColonistDrawer.cs`, `InspectPaneUtility.cs`, `MainTabWindow_Inspect.cs`, `Verse/Command.cs`, `Verse/GizmoGridDrawer.cs`, `RimWorld/TimeControls.cs`, `Verse/Messages.cs`, `Verse/MouseoverReadout.cs`)**：
   - 地图画布铺满全屏（`UIRoot_Play` + `MapInterface`），HUD 作为轻量暗石板浮层分布于四周：
     - **顶部居中 `ColonistBar`**：显示研究员头像卡、状态点、选框与名字牌（单击选中、双击镜头平滑居中）；
     - **左下 `InspectPane`（`165px` 高）+ 顶部 `ITab` 标签抽屉 + 右侧相邻 `75×75` 方块 `Gizmo` 命令卡**（左上角快捷键、右上角工时角标、居中矢量图标、底部半透明标签栏、灰显禁用与红色禁用说明 tooltip）；
     - **右下 `TimeControls` 与 `MouseoverReadout`**：实体倍速按钮组（`||` / `1x` / `2x` / `5x`）与实时格位检查器读数；
     - **左上 `Messages`**：带淡出生命周期与高亮闪烁的顶部提示堆栈。

---

## Step 3 & Step 4：PD 洁净实验室独立架构设计

1. **只读子刻度出口（`crates/sim-core`）**：
   - 仅在 `TickManager` 与 `World` 增加 `subtick_progress(&self) -> f32`（暂停返回 `0.0`，运行时返回 `real_time_accum_secs / seconds_per_tick`）；完全不修改 `WorldView`、`state_digest()` 或任何 S1–S6 模拟状态。
2. **客户端模块化呈现架构（`crates/sim-app/src/`）**：
   - [`theme.rs`](../../crates/sim-app/src/theme.rs)：统一暗石板 HUD 与洁净室高对比配色表（含 `PAUSE_BORDER_RED` 与 CJK 字体加载）。
   - [`camera.rs`](../../crates/sim-app/src/camera.rs)：`MapCamera`（支持中/右键拖拽平移、`WASD`/方向键移动、向鼠标指针缩进的滚轮缩放、`Home` 复位，以及避开四周浮动 HUD 的安全视口框计算）。
   - [`tween.rs`](../../crates/sim-app/src/tween.rs)：`Rot4` 四向朝向、`VisualStateTracker`（`PawnTweener` 连续路径插值 + 帧率无关指数弹簧 `exp(-18 * dt)` + `PawnLeaner` 工作前倾 + 同格多人散开防重叠 + `SelectJump` 计时器 + `Fleck` 工作火花/自主遥测扫描/完工取消光环粒子）。
   - [`art.rs`](../../crates/sim-app/src/art.rs)：原创 2.5D 洁净室矢量绘画（地砖拼缝与环境光影、外围建筑墙体 + 密封气闸门、`4-bit` 连通隔断墙体含前立面厚度与投影、`InteractionCell` 防疲劳地垫与转椅、带三联试剂转盘与实时波形示波屏的精密检查台、分层含肩/白大褂/发冠/眼镜的四向研究员角色与头像半身像、带箭头移动轨迹与四角选中框）。
   - [`hud.rs`](../../crates/sim-app/src/hud.rs)：RimWorld 空间 HUD 全部浮动控件（`ColonistBar`、左上情景选择器与淡出 `Messages`、左下 `InspectPane` + `ITab`（`任务单`/`记录`/`日志`）抽屉、仿 `Command_Action` 程序化矢量图标 `Gizmo` 方格阵列、右下 `MouseoverReadout` + 时钟 + `TimeControls`，以及暂停红框）。
   - [`app.rs`](../../crates/sim-app/src/app.rs) & [`main.rs`](../../crates/sim-app/src/main.rs)：整合双端主循环、`60 FPS` 动画重绘按需唤醒、以及 `--smoke-preset <s1..s6>` 自动化多场景截图。

---

## Step 5：Implement & Verify（双端实测验证）

- **Rust 工具链与确定性回归**：
  - `cargo fmt --all -- --check` 退出码 `0`；
  - 原生与 `wasm32`（`-p sim-wasm -p sim-app --lib --target wasm32-unknown-unknown`）`cargo clippy ... -D warnings` 均退出码 `0`；
  - `cargo test --workspace --locked` **32/32 通过**（含 `TickManager::subtick_progress` 单元测试 + `S1`–`S6` 全套 31 项确定性集成测试，未改写任何 `WorldView` 或 `state_digest()` 字段）。
- **原生 OpenGL 与浏览器 WebGL2 实机视觉/交互验收**：
  - 桌面 `pd-world.exe --smoke-screenshot ... --smoke-preset s6/s5/s2` 实拍验证了无缝 `Graphic_Linked` 连通 2.5D 墙体与气闸门、双人同屏与等候队列徽标、弯道绕障轨迹、实时示波分析台、防疲劳地垫与转椅、`ColonistBar`、左下 `InspectPane + ITab`、74×74 矢量图标 `Gizmo` 及右下 `TimeControls`；
  - Web/WASM（`build:wasm`、`tsc --noEmit`、`build`、`npm --prefix web test` **7/7 通过**、`test:e2e` 通过）部署于 `http://127.0.0.1:8000/?v=ui1_overhaul`，经独立浏览器子代理与宿主事实核查，在 `1280×800` 下验证 `Space` 实时推进（`t=0` 人工启动 -> `t=3` 释放 W1 并亮起青色自主示波器与 `FillableBar`）、热键 `2`/`C`、`S4`/`S5`/`S6` 预设切换与零控制台/WASM 错误；
  - `python scripts/research/verify-rimworld-1.7-local.py` 通过（`1` 程序集 + `57` 反编译 `.cs` + `2` 官方 `Source` + `5` XML `Defs`）。
