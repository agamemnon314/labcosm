# ADR-0002：统一原生与浏览器客户端

- 状态：已实现
- 基线：2026-12-06，commit dc393446
- 关联：[ADR-0001](0001-architecture-and-determinism.md)

## 背景

v0.2 使用 Rust 内核与 TypeScript / Canvas 2D 浏览器客户端。随着原生桌面客户端加入，维护两套 UI 和交互逻辑造成重复实现。

## 决策

- sim-core 保持唯一的业务规则和世界状态来源。
- 新增 sim-app，共用 egui/eframe + glow 的渲染和交互；原生通过 OpenGL，浏览器通过 WebGL2。
- 平台适配层处理字体、本地文件和浏览器存储等 OS 差异。
- Web 仅保留宿主、构建及无界面测试代码。sim-wasm 继续提供独立的无界面 WASM API；sim-cli 提供无界面 native 与 Agent 会话。

## 影响

此决策取代 ADR-0001 的三 crate workspace 与 TypeScript Canvas 2D UI 选择，不改变其确定性、快照、命令边界及 native/WASM 一致性原则。GUI 构建依赖与工具链见[开发指南](../development.md)。
