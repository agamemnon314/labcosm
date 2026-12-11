# 旧路径退役与独立使用者复验

候选 faacaaa9033752f60af2dfc07019be746e32e6a0。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

与 UX6 接受提交 dc68b7a5 比较，客户端源码 40 个文件净减 3,102 行。8 个旧 HUD 和专用绘制文件已删除。对 14 个旧符号逐一执行 git grep 均无命中。M01–M11 的最终调用路径见 docs/ux/DECISIONS.md，18 个关键实现的行号、Git blob 与构建产物标识随附。

两个平台的普通和开发界面都构建同一 PdLabApp；开发任务图、物料与排班仍有实际调用方。设备定位使用同一选择类型，失效目标跳过标记。测试中保留旧 import 地址，重导出同一个枚举。相机的公开兼容入口委托同一投影与输入实现。世界与编辑草稿共享画布，显式平移工具和中键使用同一相机。布局与世界存档在安装前按文档种类校验。

独立评审员在 R6 先仅凭界面完成样品、保存、维修、布局和查找，并指出布局工具随长详情滚出屏幕。最终候选在新浏览器来源重做五类任务。家具 83 → 84 → 83，滚动长列表时撤销仍在固定位置；样品已完成处理并归架，第 21 拍命名保存，整页刷新后恢复同一人物、样品与时刻；维修成功解除持续故障。大厂深层过滤撬、洁净车间的林岚与其房间均可通过普通界面定位。浏览器在暂停和运行时都验证 Alt+Space 保持原状态，裸 Space 正常切换。Windows 操作系统菜单回归见 native-J08.md。

三处轻微体验问题仍可观察：地图房名像按钮，可靠入口在对象详情的“所在房间”；连续放置时原格立即显示下一次放置的红色重叠提示；主菜单在读取存档完成时可能重排。五类任务均能完成。覆盖范围为 Windows 11 与 Chrome WebGL2；macOS、Linux、Safari、Firefox、移动端、实体触控板和稳定帧率上限未经本轮测试。

- cleanup-audit.json · 7c1029005b7a447e076f48a5428ae8013b5ca0a65aa8eb8edefb7d54f3d2734a
- build-identity.json · 620c97b06ba29f0754b5641d99304ee21154d23f0f50bf37dcc53f8b4eb15626
- blind-index.json · a27d45c6685c7f93252d7e7f8ed0c18182cb7b4536c2321bfa9994c98d5d08b8
- blind/r6/17-editor-entry.png · 6f7d10528abb1da7f770c16053681a0c322da72643872448e0800ccc2316bfa9
- blind/r6/18-furnish-options.png · 823a61c5cdf4690324a82acc5c8df08f7b283b9dac159dcb8a0dbe1e91d3380d
- blind/r6/20-new-layout.png · 8c8248ee4411a53e96c6c5494d1538b43760eed1f4403e1f185bdc092c3b4f4d
- blind/r6/21-preview-valid.png · 05be58a1bf0c4fd15cba55099d982b77aa0a76c53649643fbaaf8b17059b8528
- blind/r6/23-chair.png · 6e1c1faacbb03f664400b2ce067846f9b97e63f3959fd32261d4d493a215cd81
- blind/r6/actions.jsonl · 0ebcd2a66c2727e87d58773b5ef985ef122eb4a09bb9aa04bf8be61a868668cb
- blind/r6/observations.md · a7c52d9f9ce0c1694598e28ba7d72e46c803863fce1bee5023611621a451f364
- blind/faacaaa/03-scroll-tools.png · 7b366a1d0ade659653e21e64c85dbb93eb7c46b885ef65e2b7a05009441150bb
- blind/faacaaa/04-undone-83.png · 40d5a9b3be3c1a549361f430020a8f129a510f9c93db2d7c3971b96f40d8a241
- blind/faacaaa/05-layout-world.png · 0d36b6557f7b18ab1cf0064da3fcfb5b0af9ce868d5c1749bf76fd651b6ca903
- blind/faacaaa/07-device.png · a53c4bd9adc3d52f33a217de9faa53d4a15d312c89fbe003b376cd7b0d995e4f
- blind/faacaaa/09-lin.png · 90f31f5537b4a678a37126990b68e10c3241f3a82d432e59d70b8811520bfc70
- blind/faacaaa/10-room.png · 5023717af390d4938ff69a43b8a2f9aa571e3c5bd649cceaafc2948255037a13
- blind/faacaaa/11-physical-t0.png · 72e4dd61afa39c07ede13f0a42a3082fc16db4f70f92e38fed1b23211a778f1a
- blind/faacaaa/12-alt-paused.png · abd370a8438ce8e3dceb65dfdfa96d96009ac63bb60479e16245b631d05464bf
- blind/faacaaa/13-space-playing.png · a5138b74d93ec59b601b580287d5d6b79d4431202f7d313407ed0c75e981526e
- blind/faacaaa/14-alt-keeps-playing.png · fccbdfa68fce5ff0ff2bc5ccb3f4fc0cca5929bb8d67ade6c8da0a936880235e
- blind/faacaaa/15-space-paused.png · cbd85db09f5c6c56d1ed4a193fa7d75db028093ec811f141999fd906f3bc6c70
- blind/faacaaa/19-process-complete.png · a64488f249feed79fb343c23d48f4cad1cec26cb060b02cbfc4d70e112a7d9aa
- blind/faacaaa/20-returned.png · 3d8cbe177569422f90e0cf927af3fd9795d2e9a347540ad51bdece6e026b22b0
- blind/faacaaa/21-saved.png · 68e9771c0bc474e4031087b24feb1ad6fd67ff4e3dc3ab96662fa2e86a43fae9
- blind/faacaaa/22-continue.png · a38ae6d989b599660d6c7c62c43355aaee283714cd5c2e218310132b9e8a447b
- blind/faacaaa/23-restored.png · ba0a8c89622ec43b7ef56e970a76e859d53bf52ec94cf9c208635b56ba9f0be2
- blind/faacaaa/24-fault.png · 3a11a22fd367c5b0e047b710eeac1ca42726a7ef31199da63189ee9f705a31c3
- blind/faacaaa/25-repair-started.png · 820fe11d1a1f7ac9363416ef370de40b23b3c3c8f79e8fd3455748dc5e5cb73f
- blind/faacaaa/26-repair-complete.png · 15fa86392a94ccfded49a5fc759d83174c2edd739d02001a15b9ddcd68c55598
- blind/faacaaa/actions.jsonl · aa866d08be9599d5677d81f8f9db15c82e713e15dd1f88c3234e5defb137d7a7
- blind/faacaaa/observations.md · 032ffdc3edb13269fa37968a607b6ceda6d29110e91c016a2af6a7b69b06c1eb
