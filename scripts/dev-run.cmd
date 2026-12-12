@echo off
setlocal
cd /d "%~dp0.."
for %%I in ("%~dp0..\..\..\tools\pd-world") do set "PD_TOOLS=%%~fI"
if not exist "%PD_TOOLS%\cargo\bin\rustup.exe" (
  echo Portable tools missing at "%PD_TOOLS%".
  exit /b 1
)
set "CARGO_HOME=%PD_TOOLS%\cargo"
set "RUSTUP_HOME=%PD_TOOLS%\rustup"
set "GH_CONFIG_DIR=%PD_TOOLS%\gh-config"
set "npm_config_cache=%PD_TOOLS%\npm-cache"
rem Prefer the configured or project-local browser driver. Reuse Codex's driver offline.
set "BUNDLED_DRIVER=%USERPROFILE%\.cache\codex-runtimes\codex-primary-runtime\dependencies\node\node_modules\playwright-core"
if not defined PD_MAP_PLAYWRIGHT if not exist "web\node_modules\playwright-core\package.json" if exist "%BUNDLED_DRIVER%\package.json" set "PD_MAP_PLAYWRIGHT=%BUNDLED_DRIVER%"
set "PATH=%CARGO_HOME%\bin;%PD_TOOLS%\bin;%PD_TOOLS%\node;%PD_TOOLS%\ts\node_modules\.bin;%PD_TOOLS%\git\cmd;%PATH%"
%*
exit /b %errorlevel%
