@echo off
setlocal
cd /d "%~dp0"
for %%I in ("%~dp0..\..\tools\pd-world") do set "PD_TOOLS=%%~fI"
if not exist "%PD_TOOLS%\cargo\bin\rustup.exe" (
  echo Portable tools missing. See docs/development.md.
  exit /b 1
)
set "CARGO_HOME=%PD_TOOLS%\cargo"
set "RUSTUP_HOME=%PD_TOOLS%\rustup"
set "GH_CONFIG_DIR=%PD_TOOLS%\gh-config"
set "npm_config_cache=%PD_TOOLS%\npm-cache"
set "PATH=%CARGO_HOME%\bin;%PD_TOOLS%\bin;%PD_TOOLS%\node;%PD_TOOLS%\ts\node_modules\.bin;%PD_TOOLS%\git\cmd;%PATH%"
if /i "%~1"=="check" goto check
echo PD Lab World ^| %CD%
echo Type exit to leave this environment.
"%ComSpec%" /d /k
exit /b %errorlevel%

:check
rustc -V || exit /b 1
cargo -V || exit /b 1
rustfmt -V || exit /b 1
cargo clippy -V || exit /b 1
rust-analyzer -V || exit /b 1
rustup target list --installed | findstr /l wasm32-unknown-unknown || exit /b 1
wasm-bindgen -V || exit /b 1
node -v || exit /b 1
call npm.cmd -v || exit /b 1
call tsc.cmd -v || exit /b 1
git --version || exit /b 1
call gh.cmd --version || exit /b 1
exit /b 0
