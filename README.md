# UniBenchmark 0.2（UBP-1.0）

> [!IMPORTANT]
> ⚠️ Development Build — Signing Configuration Required
>
> UniBenchmark is currently under active development. Some platform builds require users to configure their own development signing certificates, provisioning profiles, or debug signing settings before installation.
>
> 目前为开发测试版本。部分平台在安装或运行前，需要用户自行配置开发签名、证书或调试签名设置。
>
> Pre-signed release packages are not yet provided for all platforms.

<img src="assets/branding/unibenchmark.png" width="128" alt="UniBenchmark logo">

面向多操作系统、多硬件架构的综合性能测试软件。**统一测试算法与计分规则，各平台原生 UI，成绩跨平台可比。**

当前版本：**V0.2 多平台**（macOS 参考实现 + Windows / Linux / Android / iOS / HarmonyOS）。
统一 Rust Core + C ABI v1 + 同一 LocalAI 模型，禁止网页套壳，禁止假成绩。

## 多平台状态（V0.2）
| 平台 | 原生 UI | 核心调用 | 验证状态 |
|---|---|---|---|
| macOS | SwiftUI | Rust FFI | ✅ M4 实机 Overall 1000.7（参考） |
| Windows | WinUI 3 + C# | P/Invoke | ✅ 交叉 DLL + Wine 全量/AI/取消（模拟，非物理 Windows） |
| Linux | GTK4 | C ABI | ✅ 云 VM 实跑 Overall 689.0 + 截图 |
| Android | Kotlin + Compose | JNI | ✅ arm64 模拟器 Overall 1065.2（模拟器，非物理设备） |
| iOS | SwiftUI | C ABI | ⏳ 构建+链接验证；运行待模拟器运行时（~9GB） |
| HarmonyOS | ArkTS + ArkUI | NAPI | ⏳ HAP 构建验证；安装待签名 |

详见 `docs/MULTIPLATFORM_V0.2_SUMMARY.md` 与各平台 `*_VERIFICATION.md`。
VM/模拟器/兼容层均如实标注，未声称物理设备通过；所有成绩来自真实计算。

## 正式协议：UBP-1.0 / UBS-1.0

- 协议规范：`docs/UBP-1.0.md`；评分引擎：`core/src/ubs1.rs`
- 参考基准：**UB-REF-M4-v1**（M4 实测中位数，已冻结，SHA-256 manifest 见 `assets/reference/`）
- Overall v1 = (CPU×Memory×Storage×AI_CPU)^0.25，四模块全部有效；AI 加速后端独立计分
- 重复测量：CPU/Memory/AI ≥5 次、Storage ≥3 次，中位数为正式值，全样本保留
- 旧 0.1 成绩标记 legacy-0.1 原样保留；应用内可切换协议
- M4 正式成绩：Overall v1 ≈ 1000.7（参考设备）；对比报告 `reports/SCORE_COMPARISON.md`

## 架构

```
跑分软件/
├── core/                  Rust 核心引擎（libub_core.dylib）
│   ├── include/ub_core.h  C ABI v1（UB-FFI-1）
│   └── src/
│       ├── scheduler.rs   调度器：工作线程/原子取消/进度事件
│       ├── registry.rs    模块注册（内置；插件契约见 plugin.rs）
│       ├── hwinfo.rs      硬件/虚拟化识别（Unknown 不猜测）
│       ├── scoring.rs     公开计分引擎
│       ├── db.rs          SQLite 历史
│       ├── report.rs      JSON/HTML 报告
│       ├── ffi.rs         C ABI 实现（panic 防护/错误码）
│       └── modules/       cpu / memory / storage / ai
├── ai/
│   ├── bridge/            llama.cpp C++ 桥接（计时/取消/模板，各平台独立命名）
│   └── scripts/           build_llama{,_windows,_linux,_android}.sh
├── app/macos/             SwiftUI 原生应用（SwiftPM，参考实现）
├── app/windows/           WinUI 3 + C#（P/Invoke）
├── app/linux/             GTK4（C ABI）
├── app/android/           Kotlin + Jetpack Compose（JNI）
├── app/ios/               SwiftUI（C ABI，xcodegen）
├── app/harmonyos/         ArkTS + ArkUI（NAPI，hvigor）
├── assets/models/         LocalAI-Pro-Birthday-28M Q4_K_M（SHA-256 校验）
├── assets/reference/      UB-REF-M4-v1 冻结基准 + manifest
├── tests/                 FFI 冒烟 / AI 冒烟 / 独立参考推理 / 报告导出
├── docs/                  协议 / 计分 / Schema / 各平台验证报告 / 总验收
├── reports/               各平台实测报告、截图、HAP 存证
├── THIRD_PARTY_NOTICES.md 第三方依赖许可证归属
└── scripts/build_app.sh   一键打包 macOS .app
```

## 构建与运行（macOS，Apple Silicon）

依赖：Xcode Command Line Tools（Swift 5.9+）、Rust（`brew install rust`）、CMake（`brew install cmake`）、llama.cpp 源码（默认 `~/Downloads/llama.cpp-master`）。

```bash
# 1. 构建 llama.cpp 静态库 + 桥接层（Metal + Accelerate，记录构建信息）
ai/scripts/build_llama.sh [llama.cpp源码目录]

# 2. 构建 Rust 核心（含 AI）
cd core && cargo build --release --features ai && cd ..

# 3. 单元测试（50 项）
cd core && cargo test --release --features ai && cd ..

# 4. 打包并运行原生应用
scripts/build_app.sh
open app/macos/UniBenchmark.app
```

应用数据：`~/Library/Application Support/UniversalBenchmark/history.db`（SQLite，离线）。
模型已内置于 .app Resources；也可在界面手动选择其它副本（SHA-256 强校验）。

### 命令行验证

```bash
clang tests/ffi_smoke.c -Icore/include -Lcore/target/release -lub_core -o /tmp/ub_smoke
DYLD_LIBRARY_PATH=core/target/release /tmp/ub_smoke          # 全量 CPU/内存/存储
DYLD_LIBRARY_PATH=core/target/release /tmp/ub_smoke cancel   # 取消路径
clang tests/ai_smoke.c -Icore/include -Lcore/target/release -lub_core -o /tmp/ub_ai_smoke
DYLD_LIBRARY_PATH=core/target/release /tmp/ub_ai_smoke metal single,multi,longctx,sustained 60
```

## 测试模块（v0.1）

| 模块 | 项目 | 状态 |
|---|---|---|
| CPU | 单核/多核整数、单核/多核浮点、256×256 矩阵、deflate 压缩 | ✅ |
| 内存 | 顺序读/写/复制（Cache 4MiB 与 RAM 256MiB 双档）、4 线程聚合带宽、随机延迟（指针追逐） | ✅ |
| 存储 | 顺序读/写（F_NOCACHE）、随机读/写 IOPS（逐次 F_FULLFSYNC）、p50/p99 延迟 | ✅ |
| AI | LocalAI 统一模型 + llama.cpp；single/multi(10轮)/longctx/sustained 四场景；TTFT/Prefill/Decode/内存/稳定性；五项独立评分 | ✅ CPU+Metal |
| GPU / System | 已注册占位，返回 Unsupported，不产生假成绩 | v0.2 |

公平性与可复现性：固定 Prompt/采样/目标 token/预热策略；模型 SHA-256 强校验；
llama.cpp 版本/源码树哈希/编译参数/后端全部写入报告；完整原始数据保留；
CPU 与 Metal 成绩分开记录不混合排名。计分公式公开（`docs/SCORING.md`，并内嵌每份报告）。

## 发布范围

本次公开同步包含源码、冻结参考值、图标和验证文档；原始运行报告、模型权重及构建产物保留在本地。构建 AI 版本前须自行准备匹配 SHA-256 的模型。见 [代码准确性检查](docs/CODE_REVIEW_0.2.md)。

## 文档

- `docs/MULTIPLATFORM_V0.2_SUMMARY.md` — V0.2 多平台总验收（矩阵/成绩/修复/已知问题）
- `docs/UBP-1.0.md` — 统一基准协议规范
- `docs/INTERFACE_SPEC.md` — 跨语言 C ABI 规范（版本/错误码/异步事件/取消语义）
- `docs/SCORING.md` — 公开计分公式与参考常数
- `docs/RESULT_SCHEMA.md` / `RESULT_SCHEMA_V2.md` — 统一结果 JSON Schema
- `docs/{WINDOWS,LINUX,ANDROID,IOS,HARMONYOS}_VERIFICATION.md` — 各平台验证报告
- `docs/TEST_REPORT.md` — 单元测试 + M4 实机测试报告
- `docs/KNOWN_ISSUES.md` — 已知问题与下一阶段计划
- `THIRD_PARTY_NOTICES.md` — 第三方依赖许可证归属（项目许可见 LICENSE）