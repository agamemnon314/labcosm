# 第一次运行 Labcosm

[文档目录](README.md) · [桌面版](#桌面版) · [浏览器](#浏览器) · [处理一份样品](#处理一份样品) · [命令行](#无头模拟与复现)

只想看现场，可以直接打开[四路回放动图](media/campaign-demo.webp)。要自己操作，请从源码构建桌面或浏览器客户端。以下命令均在仓库根目录运行，版本要求和 Windows 便携工具链见[开发指南](development.md)。

## 桌面版

```sh
cargo run --release --locked -p sim-app --bin labcosm
```

默认构建产物为 `target/release/labcosm`，Windows 带 `.exe` 后缀。macOS 可运行 `bash scripts/package-macos-app.sh` 生成 `Labcosm.app`。

## 浏览器

先安装项目指定的 Rust 工具链、Node.js、npm 与匹配版本的 `wasm-bindgen-cli`。最后一条命令需要 Python 3。

```sh
npm --prefix web ci
npm --prefix web run build:wasm
npm --prefix web run build
python3 -m http.server 8000 --bind 127.0.0.1 --directory web/dist
```

用支持 WebGL2 的浏览器访问 [本地客户端](http://127.0.0.1:8000/)。保持服务器运行，直接双击 HTML 文件无法正常加载。

## 处理一份样品

1. 从「新建世界」选择「样品处理室」，输入名称。进入时世界暂停。
2. 选中研究员，右键样品架，先前往操作位。按空格让时间开始流动。到位后拾取样品。
3. 右键分析仪，前往操作位，装载样品并启动处理。如果动作不可用，查看菜单中的原因，核对人员、位置和手中物品。
4. 等设备完成，再取回样品、走回架旁并归位。打开「管理」查找这件物料，点「定位」确认它的位置。

滚轮缩放，中键拖动平移。触控板可点「平移 [H]」后拖动。Esc 优先关闭当前菜单或取消活动工具。空格在运行和暂停之间切换。

| 需要做什么 | 操作 |
| --- | --- |
| 找人或检查房间 | 从「管理」按名称或状态筛选，再定位。洁净度图层同时显示测量值和房间阈值。 |
| 处理故障 | 从告警定位设备，在详情中指定执行者，前往操作位并提交维修。修好后告警才解除。 |
| 比较排程 | 在主菜单打开[经营挑战](campaign.md)，放大一路，点「决策」逐次检查命令。 |
| 试试自己的安排 | 在主菜单打开[经营练习](operations.md)。操作前先留一个保存点，尝试不同安排后再返回。 |
| 单步或查看原始事件 | 在会话菜单打开开发工具。开发窗口与当前世界共用时钟。 |

## 保存进度和修改布局

**下次接着运行**　在会话菜单保存或另存为。重开后选「继续」，确认世界与时间再恢复运行。「载入运行存档」也可导入、导出文件。Windows 存档位于 `%LOCALAPPDATA%/Labcosm/saves`，浏览器按网站来源保存，换端口前建议导出备份。

**重新布置房间**　从主菜单或会话菜单打开「布局编辑器」。左栏选工具，地图会预览落点。尝试移动设备、砌墙或开门，可撤销。保存布局后可以返回原现场，或选择「用此布局新建世界」。[五区合图场景](../scenarios/maps/five_suite_lab.json)包含独立展厅，适合试验较大的布局。

运行存档记录正在进行的作业和控制方式。布局只记录开局配置。旧版快照的兼容性见[版本与范围](status.md)。

## 无头模拟与复现

```sh
cargo run --release --locked -p sim-cli -- validate scenarios/s17_physical.json
cargo run --release --locked -p sim-cli -- run scenarios/s17_physical.json --physical-only --until-tick 12
```

第一条应输出 `OK s17_physical`。第二条只推进时钟，结果中 `now_tick` 为 12，`has_workflow` 为 `false`。如果希望看到人员执行动作，在 Bash 中传入一份命令脚本。

```sh
cargo run --release --locked -p sim-cli -- run \
  scenarios/demos/s20_facilities.json --physical-only \
  --commands-json "$(cat scenarios/demos/s20_commands.json)" \
  --until-tick 10
```

CLI 支持 `--save-snapshot`、`--load-snapshot` 和 `--commands-json`；WASM 也提供纯物理构造入口。普通运行无需安装 RimWorld。

## 无头运营实验

```sh
cargo test --locked -p sim-cli --test operations
cargo run --locked -p sim-cli -- shift scenarios/shifts/team.json team-trace.json
```

第一条检查物理释放、延迟报告、截止边界和无效动作。第二条生成单步班次轨迹。多人协作、预演与共享工位各自的观察和命令格式见[协议指南](shift.md)。这些检查无需联网调用模型。
