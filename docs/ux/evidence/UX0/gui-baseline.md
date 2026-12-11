# UX0 平台基线

候选 8569d78acb80fdda0b385eaac2614e09a612cf3e。合同 1.0.0-proposed。

Windows，Chrome，WebGL2，1440×900，100%。启动初始 S16，t0 暂停，默认选中设备，左侧为工艺图谱。真实鼠标在 (780,854) 点击“物料样本”，同一世界显示冷藏原液 S1/S2、SLOT1/SLOT2。人工查看前后两图，可见底栏高亮变化，t 仍为 0。

浏览器运行输出：

    {
      gl: 'WebGL 2.0 (OpenGL ES 3.0 Chromium)',
      w: 1440,
      h: 900,
      failed: false
    }

原生构建启动成功。Windows 窗口采集返回白色客户区；这里只记录环境探测，原生实际点击待 UX1 双端复验。两端使用同一基线产品源。构建记录：

Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.46s

> pd-world-web@0.3.0 build:wasm
> node scripts/build-wasm.mjs

[build:wasm] Building sim-wasm (wasm32-unknown-unknown --release --locked)...
    Finished `release` profile [optimized] target(s) in 0.53s
[build:wasm] Running wasm-bindgen --target web for sim-wasm...
[build:wasm] Building sim-app (wasm32-unknown-unknown --release --locked cdylib)...
    Finished `release` profile [optimized] target(s) in 0.88s
[build:wasm] Running wasm-bindgen --target web for sim-app...
[build:wasm] Outputs ready in C:\Users\agame\Documents\Codex\projects\pd-world\web\pkg and C:\Users\agame\Documents\Codex\projects\pd-world\web\pkg_app

> pd-world-web@0.3.0 build
> node scripts/build-web.mjs

[build] Bundled CJK font from C:\Windows\Fonts\simhei.ttf
[build] Static Web bundle built at C:\Users\agame\Documents\Codex\projects\pd-world\web\dist

- docs/ux/evidence/UX0/web-baseline.cjs，SHA-256 761dd2dd6840421df10d47366eb84dc441ea02e1ee954012f220a2fde5d0dbe5
- docs/ux/evidence/UX0/before.png，SHA-256 0532a03bc5392b4a07b64a5574ada25f44a7701a8a3c52b7e4354e112f5d7275
- docs/ux/evidence/UX0/materials.png，SHA-256 7ddd88dd57ab31179bb3e80d68bf0b7f67bf47f93d16e35bd0e2565d183a42e6

Windows 仓库根可直接执行：

    scripts\dev-run.cmd cargo build -p sim-app --bin labcosm --locked --offline
    scripts\dev-run.cmd npm --prefix web run build:wasm
    scripts\dev-run.cmd npm --prefix web run build
    scripts\dev-run.cmd node docs/ux/evidence/UX0/web-baseline.cjs

浏览器脚本需要已安装 Chrome 与指向 Playwright 模块目录的 PD_MAP_PLAYWRIGHT。
