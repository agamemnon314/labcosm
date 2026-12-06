# Third-Party Notices & Dependency Register

本项目遵循 `PD_LAB_RUST_CODEX_PLAN.md` 第 2 节与第 15 节要求，只记录**实际进入交付构建或代码依赖**的第三方组件；纯机制研究与建筑格局参考另列于 [docs/research/source-register.md](docs/research/source-register.md)。

| 组件 | 版本 | 生态 | 许可证 | 用途 |
|---|---|---|---|---|
| `serde` | 1.0.x（由 `Cargo.lock` 锁定） | Rust (crates.io) | MIT OR Apache-2.0 | 场景、快照、命令与视图序列化/反序列化 |
| `serde_json` | 1.0.x（由 `Cargo.lock` 锁定） | Rust (crates.io) | MIT OR Apache-2.0 | JSON 编解码（CLI / WASM 边界 / 规范哈希输入） |
| `wasm-bindgen` | `=0.2.130` | Rust / JS | MIT OR Apache-2.0 | WASM 边界绑定生成（与工具链 `wasm-bindgen-cli 0.2.130` 严格同版） |
| `typescript` | `7.0.2`（由 `web/package-lock.json` 锁定） | npm (devDependency) | Apache-2.0 | Web 客户端类型检查与编译 |

说明：
- 本项目**不包含**任何 RimWorld 游戏本体 DLL、XML、纹理、音频或反编译源码。
- 本项目**未复制或逐行翻译**任何 GPL 代码（如 Project Porcupine 或旧版原型）。
- 本项目前端采用零外部 CDN 的原创 HTML5 Canvas 2D 绘制与自包含静态打包。
