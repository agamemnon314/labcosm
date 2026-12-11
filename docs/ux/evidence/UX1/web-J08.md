# UX1 浏览器输入与视口

候选 825c2ebe8251406c0c03a60b9411ac614a670c6b。政策 7069af5f69f27dff43ae0cdaf8a52205045b71db。合同 1.0.0-proposed。

分别以 1280×720（100%）与 1920×1080（150%，逻辑视口 1280×720）进入同一物理世界。输入名称、使用 H 与左拖平移，Esc 只取消该工具，再按 Esc 打开菜单。菜单上滚轮、Space、点击背景均保留菜单；Esc 返回后，调整逻辑视口至 1120×730，保留地图中心与格子尺寸。当前实现涉及的 J08 文本、模态、平移及窗口遮挡在真实 UI 检验。目标模式在 UX2，完整编辑器工具在 UX6。

在最初的 150% 试验中，只设置 Playwright 的 deviceScaleFactor，实际 Chromium 图形设备仍以 1 倍分配画布，固定坐标没有选中场景。正式复测同时设置浏览器进程的设备倍率；末帧 canvas 为 1680×1095、CSS 为 1120×730、devicePixelRatio=1.5。100% 末帧为 1120×730。脚本和 JSON 输入可在同一 Chrome 安装复跑；用户点击直接送往渲染画布。

- web-100-menu.png，SHA-256 9fa65c8d3d0aa03d9ef1d505deba3d8a1647fe7ca242636b5f55b71b4efea7eb
- web-150-menu.png，SHA-256 7e3ef6d57bcb3602c1717bcd79c23584b9840292d5dfbc0beabea6791f082623
- web-100-resize.png，SHA-256 43edad178e494a9564d1cd77739316c3a380044cb6fd270debfb9e65d678b02e
- web-150-resize.png，SHA-256 fc4102718e7b85127beeee92c238187d0868cba57a11c76991bf7587fc5aec11
- web-journey.cjs，SHA-256 7aabfcfc87913dd1bcf2167d359a1096b27ba038124d650177ed5119e864c44a
- web-100.json，SHA-256 1e333dbedcb58729656239cc33e99130941e270cf56f3817718330210ce0e551
- web-150.json，SHA-256 638320229c30d8df57f3adbe9c15a9b036ea65a46f01ca8fb8915757b1607a34
