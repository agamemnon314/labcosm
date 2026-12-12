# Third-party notices and dependency register

项目可授权的原创软件及文档采用 [Apache License 2.0](LICENSE)，参见 [NOTICE](NOTICE)。本许可证不覆盖任何第三方权利。机制研究与代码/资产复用是不同事项，研究资料见 [docs/research/source-register.md](docs/research/source-register.md)。

## 已记录的依赖

| 组件 | 版本 | 许可证（既有记录） | 用途 |
| --- | --- | --- | --- |
| serde | 1.0.x | MIT OR Apache-2.0 | 序列化 |
| serde_json | 1.0.x | MIT OR Apache-2.0 | JSON 编解码 |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | WASM 绑定 |
| TypeScript | 7.0.2 | Apache-2.0 | Web 宿主和测试工具 |
| Playwright Core | 1.62.1 | Apache-2.0 | Chrome 集成测试驱动，仅用于测试 |

## 新增客户端依赖

当前 sim-app manifest 还声明 egui、eframe（0.29.1）、log、png、windows-sys、wasm-bindgen-futures、js-sys 和 web-sys；见 [Cargo.toml](crates/sim-app/Cargo.toml) 与 [Cargo.lock](Cargo.lock)。上述表格不是完整的传递依赖或许可清单，发布前需补充实际构建依赖的许可证和通知。

## 代码与资产边界

美术媒介和制作工具开放。引入原创、授权或生成素材时记录来源和可用范围，按实际分发条件保留署名和通知。

- 按项目既有来源记录，本项目不包含 RimWorld 游戏本体 DLL、XML、纹理、音频或反编译源码，也未复制或逐行翻译 GPL 代码。RimWorld 和 Factorio 为机制设计参考。
- 当前客户端通过 Rust egui/eframe 与 OpenGL/WebGL2 渲染；不再使用旧版 Canvas 2D UI。
- Web 构建脚本可能从宿主系统复制中文字体到 web/dist/fonts/cjk-ui.ttf。该字体不随源码提交；不能据此认为任意系统字体均可再分发。分发前确认字体许可（可通过 PD_WORLD_FONT 指定具有适当授权的字体），并随产物保留所需通知。

本文件保留已有来源声明及当前依赖线索，不构成完整的许可证审计。

## 设施实景、商标与参考场景

- `scenarios/maps/five_suite_lab.json` 与由其派生的 NIBRT 场景依据公开实景导览、平面观察和培训目录制作，出处与游戏化取舍见 [UI3 阶段卡](docs/stages/UI3-facility-map-editor.md)。项目并非 NIBRT 或 Matterport 官方作品，不声称获得其认可。原始导览、平面图、商标、照片及其中可能存在的第三方权利不因本仓库采用 Apache-2.0 而获授权。参考布局数据的权利范围尚未独立核验，公开再分发该布局（包括嵌入二进制与 Web 包）之前应完成来源与授权核查；不能确认时改用原创合成布局。
- RimWorld、Factorio、Oxygen Not Included 等名称仅用于说明机制研究来源。对专有游戏的机制研究不授予复制、改编或再分发其代码、资产的权利。
- 新贡献不得包含未经授权的雇主/客户代码、内部工艺数据、非公开设施信息或第三方材料。贡献者须确认拥有提交与授权所需的权利。

## 发布清单（尚未完成的审计）

源代码许可不等于成品发行审计。发布前应核查实际 Cargo.lock / npm lockfile 构建图、默认内嵌字体与宿主字体、所有第三方通知及参考数据，保留所需 LICENSE/NOTICE 并确认二进制/WASM/静态站点分发权利。当前未完成完整传递依赖、素材、历史提交或权属审计。
