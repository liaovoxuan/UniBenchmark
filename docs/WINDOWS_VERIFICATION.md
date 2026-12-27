# Windows 阶段验收报告（V0.2 阶段一）

日期：2026-12-27 ｜ 交叉编译主机：MacBook Air M4 ｜ 执行环境：Ubuntu 22.04 云主机 + Wine 6.0.3

## 验证环境声明
**所有 Windows 二进制执行均在 Wine 6.0.3（x86_64 Linux 模拟环境）完成，非物理 Windows 设备。**
WinUI 3 UI 的运行时验证尚未进行（本环境无 Windows 系统），不声称已完成实机验证。

## 已完成
| 项目 | 结果 |
|---|---|
| Rust Core 交叉编译 x86_64-pc-windows-gnu（含 AI） | ✅ ub_core.dll 9.1MB，14 个 ABI 导出 |
| 依赖收敛 | ✅ 仅 Windows 系统 DLL（libstdc++/winpthread 静态） |
| llama.cpp mingw CPU 交叉编译 | ✅ ggml 0.19.0，编译参数记录于 ub_ai_build_info_win.json |
| WinUI 3 + C# 完整工程 | ✅ 7 页面、P/Invoke、异步事件、取消、导出、历史（代码就绪，待 Windows 编译） |
| FFI 全量冒烟（Wine） | ✅ PASS：UBP-1.0 CPU/内存/存储真实跑分，设备识别（AMD64 Family 25，4 核） |
| FFI 取消冒烟（Wine） | ✅ PASS：status=cancelled |
| AI CPU 推理（Wine） | ✅ PASS：TTFT 110.26ms，Decode 74.2 tok/s，SHA-256 校验一致 |
| macOS 回归 | ✅ 50/50 单元测试通过，macOS 应用无破坏 |

## 实测数据（Wine 环境，仅供参考，不计入正式排行榜）
- 证据：`reports/windows_wine_ai_cpu.json`（完整原始数据）
- 设备：AMD64 Family 25 Model 17（Zen3），4 核，Ubuntu 22.04 云虚拟机
- AI：LocalAI-Pro-Birthday-28M Q4_K_M，llama.cpp CPU，greedy，128 token

## 发现与修复
1. **ggml SetThreadInformation**：Win10 1809+ API，Wine 6.0 缺失导致崩溃 →
   动态 GetProcAddress 解析补丁（缺失时优雅跳过），已记录于构建信息 portability_patches。
2. **bcryptprimitives.dll**：Rust std 依赖，Wine 6.0 缺失 → 测试垫片（ProcessPrng→SystemFunction036），
   真实 Windows 10+ 自带，发布无需垫片。
3. **mingw 运行时**：libstdc++/winpthread 改全静态链接，DLL 零第三方运行时依赖。
4. **gmtime_r**：非 Windows API → 改纯算法 UTC 转换（跨平台）。

## 未完成（需 Windows 实机）
- WinUI 3 工程编译与 UI 运行验证（build_windows.ps1 就绪）
- MSVC 版 DLL 构建（当前为 mingw 验证版）
- Vulkan 后端适配
- ARM64 Windows 实机验证
- Windows 物理设备正式跑分（UBS-1.0 成绩）

## 下一步
阶段二 Linux（GTK4，云主机可真实编译运行）。