@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

set "EXE=target\debug\chaptune.exe"

rem 用法：
rem   start.bat        有构建产物就直接启动，没有则先构建
rem   start.bat build  强制重新构建后启动
rem   start.bat dev    开发模式（Vite 热更新，首次启动较慢）
rem   start.bat check  只检查环境，不启动

if /I "%~1"=="check" goto check
if /I "%~1"=="dev" goto dev
if /I "%~1"=="build" goto build
goto run

:run
if exist "%EXE%" (
  echo [start] 启动 %EXE%
  start "" "%EXE%"
  exit /b 0
)
echo [start] 还没有构建产物，先构建一次...
goto build

:build
call :ensure_npm
if errorlevel 1 exit /b 1
if not exist "node_modules" (
  echo [start] 安装前端依赖...
  call npm ci
  if errorlevel 1 (
    echo [start] 依赖安装失败，请查看上面的报错
    pause
    exit /b 1
  )
)
echo [start] 构建 debug 版（前端打包进 exe，首次约 1-3 分钟）...
call npm run tauri build -- --debug --no-bundle
if errorlevel 1 (
  echo [start] 构建失败，请查看上面的报错
  pause
  exit /b 1
)
if not exist "%EXE%" (
  echo [start] 构建结束但没找到 %EXE%
  pause
  exit /b 1
)
echo [start] 构建完成，启动...
start "" "%EXE%"
exit /b 0

:dev
call :ensure_npm
if errorlevel 1 exit /b 1
if not exist "node_modules" (
  echo [start] 安装前端依赖...
  call npm ci
  if errorlevel 1 (
    echo [start] 依赖安装失败，请查看上面的报错
    pause
    exit /b 1
  )
)
echo [start] 开发模式：改代码会自动刷新，首次启动可能较慢
call npm run tauri dev
exit /b %errorlevel%

:check
echo [check] 目录: %CD%
if exist "%EXE%" (echo [check] 构建产物: 已存在) else (echo [check] 构建产物: 缺失，运行 start.bat 会自动构建)
if exist "node_modules" (echo [check] 依赖: 已存在) else (echo [check] 依赖: 缺失，会自动 npm ci)
call :ensure_npm
if errorlevel 1 (echo [check] npm: 未找到) else (echo [check] npm: 可用)
echo [check] 检查完成
exit /b 0

:ensure_npm
where npm >nul 2>nul
if errorlevel 1 (
  echo [start] 没找到 npm，请先安装 Node.js 后重新打开命令行
  pause
  exit /b 1
)
exit /b 0