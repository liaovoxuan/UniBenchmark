# UniBenchmark Windows（WinUI 3 + C#）

## 技术栈
- WinUI 3（Windows App SDK 1.6）+ C# / .NET 8
- Rust Core DLL（`ub_core.dll`，C ABI v1，P/Invoke）
- SQLite 离线历史（核心内置）
- AI：统一 LocalAI 模型 + llama.cpp CPU（mingw 交叉编译验证；MSVC 构建脚本就绪）

## 工程结构
```
app/windows/
├── UniBenchmark.sln
├── build_windows.ps1              Windows 本机构建脚本（MSVC + dotnet publish）
└── UniBenchmark/
    ├── UniBenchmark.csproj        x64 / ARM64，WinUI 3，自包含
    ├── Native/UbNative.cs         P/Invoke（UTF-8  marshaling，内存所有权明确）
    ├── Services/EngineService.cs  后台执行 + 事件切 UI 线程 + 错误码
    ├── Services/AppState.cs       跨页面状态与请求构造
    └── Views/                     首页/设备/跑分/结果/历史/AI详情/设置（7 页）
```

## 在 Windows 上构建（x86-64 / ARM64）
前置：Visual Studio 2022（.NET 桌面 + WinUI 工作负载）、.NET 8 SDK、Rust（MSVC toolchain）、CMake。
```powershell
powershell -ExecutionPolicy Bypass -File app\windows\build_windows.ps1
# AI 后端：先运行 llama.cpp MSVC 构建（脚本内提示），或 -SkipAI 仅 CPU/内存/存储
```
产物：`UniBenchmark\bin\x64\Release\...\publish\UniBenchmark.exe`（自包含，含 ub_core.dll 与模型）。

## 交叉编译验证（本仓库已完成，macOS 主机）
```bash
brew install rustup mingw-w64
rustup target add x86_64-pc-windows-gnu
ai/scripts/build_llama_windows.sh          # llama.cpp mingw CPU + 桥接
cd core && cargo build --release --target x86_64-pc-windows-gnu --features ai
x86_64-w64-mingw32-gcc tests/win_smoke.c -Icore/include \
  core/target/x86_64-pc-windows-gnu/release/ub_core.dll -o ub_win_smoke.exe -static
```
DLL 仅依赖 Windows 系统 API（libstdc++/winpthread 全静态）；Win10 1809+ 原生运行。

## 验证状态（诚实标注）
- ✅ DLL 交叉编译成功，14 个 ABI 函数全部导出
- ✅ Wine 6.0（Ubuntu 22.04 云主机，**模拟环境，非物理 Windows**）：
  - UBP-1.0 全量冒烟（CPU/内存/存储真实跑分）PASS
  - 取消冒烟 PASS
  - AI CPU 推理 PASS（TTFT 110ms，Decode 74.2 tok/s，模型 SHA 校验一致）
- ⏳ WinUI 3 UI 运行时验证：需真实 Windows 设备（本环境无 Windows，未声称已验证）
- 详见 `docs/WINDOWS_VERIFICATION.md`

## 已知限制
- Wine 6.0 缺 `SetThreadInformation`（Win10 1809+ API）→ ggml 已加动态解析补丁（记录于构建信息）
- Wine 6.0 缺 `bcryptprimitives.dll` → 测试环境用兼容垫片（真实 Windows 自带，无需垫片）
- Vulkan 后端：UI 已预留选项（禁用态），待 Windows 实机适配
- ARM64 Windows：csproj 已配置 ARM64；DLL 需 `aarch64-pc-windows-gnullvm` 或 MSVC ARM64 构建