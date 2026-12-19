@echo off
setlocal
cd /d "%~dp0"
chcp 65001 >nul

set "OPEN_FLAG=--open"
if /I "%~1"=="--no-open" set "OPEN_FLAG="
if /I "%~2"=="--no-open" set "OPEN_FLAG="

if /I "%~1"=="--rebuild" (
  echo Rebuilding WASM reader...
  call trunk build --release
  if errorlevel 1 exit /b 1
  call cargo run --quiet --release -p embed-loader
  if errorlevel 1 exit /b 1
  echo Building local server...
  call cargo build --release -p demo-server
  if errorlevel 1 exit /b 1
)

if not exist "dist\index.html" (
  echo Building WASM reader...
  where trunk >nul 2>nul
  if errorlevel 1 (
    echo Trunk is not installed. Run: cargo install trunk
    pause
    exit /b 1
  )
  call trunk build --release
  if errorlevel 1 exit /b 1
)

if not exist "dist\embed.js" (
  call cargo run --quiet --release -p embed-loader
  if errorlevel 1 exit /b 1
)

if not exist "target\release\demo-server.exe" (
  echo Building local server...
  call cargo build --release -p demo-server
  if errorlevel 1 exit /b 1
)

"target\release\demo-server.exe" %OPEN_FLAG%
