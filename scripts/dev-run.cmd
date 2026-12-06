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
set "PATH=%CARGO_HOME%\bin;%PD_TOOLS%\bin;%PD_TOOLS%\node;%PD_TOOLS%\ts\node_modules\.bin;%PD_TOOLS%\git\cmd;%PATH%"
%*
exit /b %errorlevel%
