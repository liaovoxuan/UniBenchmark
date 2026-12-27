# Third-Party Notices — UniBenchmark

UniBenchmark 使用以下第三方组件。各组件版权归其作者所有，许可证如下。
本文件仅为依赖归属声明，**不构成对本项目自身许可证的判定**（见文末说明）。

## 核心引擎（Rust crates）
| 组件 | 许可证 | 用途 |
|---|---|---|
| serde / serde_json | MIT OR Apache-2.0 | JSON 序列化 |
| rusqlite | MIT | SQLite 绑定 |
| libsqlite3-sys（bundled SQLite） | MIT（SQLite 本体 Public Domain） | 历史记录数据库 |
| sha2 | MIT OR Apache-2.0 | 模型 SHA-256 校验 |
| flate2 / miniz_oxide | MIT OR Apache-2.0 | 数据压缩测试 |
| libc | MIT OR Apache-2.0 | 平台 FFI |

## AI 推理
| 组件 | 许可证 | 用途 |
|---|---|---|
| llama.cpp / ggml | MIT（Copyright 2023-2026 The ggml authors） | 统一 AI 推理引擎 |
| LocalAI 测试模型（项目自有） | 项目自有 | 统一测试模型（Micro-Model 28M，Q4_K_M） |

llama.cpp 以静态库链接，按平台独立编译；版本/commit/编译参数记录于每份报告。
对 ggml-cpu.c 的 `SetThreadInformation` 可移植性补丁见 `ai/patches/`（MIT 兼容）。

## 各平台 UI / 系统框架
| 平台 | 组件 | 许可证 |
|---|---|---|
| macOS / iOS | SwiftUI / Foundation / Metal（Apple 系统框架） | Apple 专有（随 SDK 使用） |
| Windows | WinUI 3 / Windows App SDK | MIT（Microsoft） |
| Linux | GTK4 / GLib | LGPL-2.1-or-later（动态链接） |
| Android | Kotlin / Jetpack Compose / AndroidX | Apache-2.0 |
| Android | NDK libc++_shared.so | Apache-2.0 WITH LLVM-exception（NDK） |
| HarmonyOS | ArkTS / ArkUI / NAPI（OpenHarmony） | Apache-2.0 |
| HarmonyOS | OHOS NDK libc++_shared.so | Apache-2.0 WITH LLVM-exception |

## 构建工具（不分发）
Gradle（Apache-2.0）、xcodegen（MIT）、hvigor/ohpm（华为专有，随 DevEco）、
Rust toolchain（MIT/Apache-2.0）、CMake（BSD-3）。

## 本项目许可证说明
- GitHub 仓库既有 LICENSE 为 MITNC-1.1（source-available，不是 OSI 开源许可证），原文保持不变。
- Cargo manifest 引用根目录 LICENSE；第三方依赖仍按其各自许可证使用。
