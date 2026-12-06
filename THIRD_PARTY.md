# Third-party notices and dependency register

项目整体许可证尚未确定。机制研究与代码/资产复用是不同事项，研究资料见 [docs/research/source-register.md](docs/research/source-register.md)。

## 已记录的依赖

| 组件 | 版本 | 许可证（既有记录） | 用途 |
| --- | --- | --- | --- |
| serde | 1.0.x | MIT OR Apache-2.0 | 序列化 |
| serde_json | 1.0.x | MIT OR Apache-2.0 | JSON 编解码 |
| wasm-bindgen | 0.2.130 | MIT OR Apache-2.0 | WASM 绑定 |
| TypeScript | 7.0.2 | Apache-2.0 | Web 宿主和测试工具 |

## 新增客户端依赖

当前 sim-app manifest 还声明 egui、eframe（0.29.1）、log、png、windows-sys、wasm-bindgen-futures、js-sys 和 web-sys；见 [Cargo.toml](crates/sim-app/Cargo.toml) 与 [Cargo.lock](Cargo.lock)。上述表格不是完整的传递依赖或许可清单，发布前需补充实际构建依赖的许可证和通知。

## 代码与资产边界

- 按项目既有来源记录，本项目不包含 RimWorld 游戏本体 DLL、XML、纹理、音频或反编译源码，也未复制或逐行翻译 GPL 代码。RimWorld 和 Factorio 为机制设计参考。
- 当前客户端通过 Rust egui/eframe 与 OpenGL/WebGL2 渲染；不再使用旧版 Canvas 2D UI。
- Web 构建脚本可能从宿主系统复制中文字体到 web/dist/fonts/cjk-ui.ttf。该字体不随源码提交；不能据此认为任意系统字体均可再分发。分发前确认字体许可（可通过 PD_WORLD_FONT 指定具有适当授权的字体），并随产物保留所需通知。

本文件保留已有来源声明及当前依赖线索，不构成完整的许可证审计。
