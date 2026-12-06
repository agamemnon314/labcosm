# PD Lab World 开发环境

当前只完成环境和 Git 初始化。根目录保留计划包的四份原始文件，任务表未勾选，尚未创建 Cargo workspace 或 Web 应用。

## 本机启动

双击 dev.cmd，在打开的终端中使用 Git、Cargo、npm 和 gh。输入 exit 退出。也可从仓库根目录运行 `.\dev.cmd check` 查看工具版本。要使用 VS Code，可先退出所有 VS Code 窗口，再从开发终端执行 `code .`。

工具保存在仓库外的 `../../tools/pd-world`。启动脚本只设置当前终端及子进程的环境。换机器克隆时，需要另装下列工具。使用系统安装的工具时可直接从仓库目录工作。

| 工具 | 本机版本 |
|---|---|
| Rust / Cargo | 1.100.1，Windows x64 GNU |
| Rust 组件 | rustfmt、Clippy、rust-analyzer |
| WASM 目标 | wasm32-unknown-unknown |
| wasm-bindgen CLI | 0.2.130，后续 crate 使用同版 |
| Node.js / npm | 24.23.0 / 11.21.3 |
| TypeScript | 7.0.2 |
| Git for Windows / GitHub CLI | 2.56.1.windows.2 / 2.106.1 |

本机未安装 MSVC 或完整 C/C++ 构建工具。将来引入原生库时需另查其要求。项目依赖及锁文件留待开工时创建。

## 验证范围

在仓库外用临时样例通过本机编译运行、单元测试、rustfmt、Clippy、WASM 编译、Web 绑定生成和 TypeScript 类型检查。在 Node.js 中调用生成的 WASM，结果与本机一致。未进行游戏或浏览器验收。
