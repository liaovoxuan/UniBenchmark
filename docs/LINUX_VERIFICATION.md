# Linux 阶段验收报告（V0.2 阶段二）

日期：2026-12-27 ｜ 环境：Ubuntu 22.04.5 LTS 云主机（x86_64，AMD EPYC 9Y24，4 vCPU，8GiB）
**运行环境为云虚拟机，已如实标记 virtual_machine，非物理设备。**

## 已完成
| 项目 | 结果 |
|---|---|
| Rust Core 原生编译（含 AI，PIC） | ✅ libub_core.so 8.7MB |
| llama.cpp Linux CPU 编译 | ✅ ggml 0.19.0，PIC，编译参数记录于 ub_ai_build_info_linux.json |
| GTK4 原生应用（7 页面） | ✅ 编译运行，Xvfb 截图验证（reports/linux_gtk_*.png） |
| FFI 全量冒烟（原生） | ✅ PASS |
| FFI 取消冒烟（原生） | ✅ PASS |
| AI CPU 推理（原生） | ✅ PASS：TTFT 4.72ms，Decode 1346.5 tok/s，SHA 校验一致 |
| UBP-1.0 全模块 + UBS-1.0 计分 | ✅ PASS：Overall v1 = 689.0（CPU 526 / Mem 523 / Storage 1443 / AI 567） |
| 存储 Direct I/O | ✅ O_DIRECT 生效，cache_mode 如实记录；durable 独立 |
| macOS 回归 | ✅ 50/50 单元测试通过 |

## 实测数据（虚拟机，计入排行榜时须标注 VM 环境）
- reports/linux_ubp_full.json（完整原始数据 + UBS-1.0 成绩）
- reports/linux_ai_cpu.json（AI 单场景原始数据）
- 设备：AMD EPYC 9Y24 96-Core（4 vCPU 可见），virtualization=virtual_machine

## 发现与修复
1. GTK 4.6 无 GtkFileDialog（4.10+）→ 改用 GtkFileChooserNative。
2. GLib 2.72 无 G_APPLICATION_DEFAULT_FLAGS → G_APPLICATION_FLAGS_NONE。
3. 静态 llama 库链入 .so 需 -fPIC → CMAKE_POSITION_INDEPENDENT_CODE=ON。
4. ggml 默认 OpenMP → 链接 gomp（记录于构建）。
5. macOS tar 的 AppleDouble `._*` 文件污染 cmake 源码列表 → 清除。
6. 桥接层内存统计三平台分支：macOS phys_footprint / Windows PrivateUsage / Linux RSS(statm)。

## 未完成
- Debian / Fedora 实机编译验证（构建路径已按通用 GTK4/pkg-config 设计）
- Vulkan 后端（UI 预留，待驱动适配）
- ARM64 Linux 实机验证
- GUI 交互自动化（Xvfb 输入交付受限；引擎闭环已由 FFI 完整验证）
- 物理 Linux 设备正式跑分

## 下一步
阶段三 Android（Kotlin + Compose + JNI + NDK）。