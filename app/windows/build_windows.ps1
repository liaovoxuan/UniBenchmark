# UniBenchmark Windows 构建脚本（在 Windows x64 机器上运行）
# 前置: Rust (rustup, MSVC toolchain), .NET 8 SDK, Visual Studio 2022 (WinUI 3 工作负载),
#       llama.cpp 源码 + CMake (AI 后端)
# 用法: powershell -ExecutionPolicy Bypass -File build_windows.ps1 [-SkipAI]
param([switch]$SkipAI)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

Write-Host "== 1. Rust core DLL (x86-64 MSVC) =="
Set-Location "$Root\core"
if ($SkipAI) {
    cargo build --release --target x86_64-pc-windows-msvc
} else {
    # AI: 先构建 llama.cpp (MSVC, CPU; Vulkan 可选 -DGGML_VULKAN=ON)
    & "$Root\ai\scripts\build_llama_windows_msvc.ps1"
    cargo build --release --target x86_64-pc-windows-msvc --features ai
}
$Dll = "$Root\core\target\x86_64-pc-windows-msvc\release\ub_core.dll"
if (-not (Test-Path $Dll)) { $Dll = "$Root\core\target\release\ub_core.dll" }
Copy-Item $Dll "$Root\app\windows\UniBenchmark\ub_core.dll" -Force

Write-Host "== 2. WinUI 3 app =="
Set-Location "$Root\app\windows"
dotnet publish UniBenchmark\UniBenchmark.csproj -c Release -p:Platform=x64 -r win-x64 --self-contained
Write-Host "APP: UniBenchmark\bin\x64\Release\net8.0-windows10.0.19041.0\win-x64\publish\UniBenchmark.exe"