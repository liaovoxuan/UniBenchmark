# UniBenchmark Android 验证报告（V0.2）

日期：2026-12-27 · 环境：**Android 模拟器（arm64-v8a，API 35，google_apis）**，宿主 MacBook Air M4。
**明确标注：以下为模拟器验证，非物理设备实测。**

## 1. 构建验证
| 项 | 结果 |
|---|---|
| Rust 核心 `libub_core.so`（arm64，含 ai feature） | ✅ 7.5MB |
| Rust 核心（x86_64，无 ai） | ✅ |
| llama.cpp Android CPU（GGML_CPU，NEON） | ✅ libllama/libggml*.a |
| JNI 桥接 `libub_jni.so` | ✅ |
| NDK `libc++_shared.so` 打包 | ✅ |
| Gradle `assembleDebug`（Compose） | ✅ BUILD SUCCESSFUL，APK 49MB |

交叉编译要点（已固化进脚本）：
- `libsqlite3-sys` 需 `CC_*` + `AR_*`/`RANLIB_*`（NDK llvm-ar）。
- ARM Linux/Android `c_char = u8`（macOS 为 i8）：ai.rs 缓冲区统一改用 `libc::c_char`。
- Android 桥接独立命名 `libub_ai_bridge_android.a`，避免覆盖 macOS 同名库；llama 库路径 `ai/build-android`。
- Android 用 `c++_shared`（NDK libc++），随 APK 打包 `libc++_shared.so`。

## 2. 运行时验证（模拟器）
- APK 安装 Success，启动无崩溃（logcat 无 FATAL/dlopen 错误）。
- 首页显示 `Core 0.1.0 · ABI 1` → **JNI 成功加载 Rust 核心并调用版本接口**。
- Compose 7 屏导航正常（首页/设备/跑分/结果/历史/AI 详情/设置）。
- 取消 AI 勾选跑 CPU/内存/存储：真实计算，进度实时刷新，自动跳转结果页。
- 完整四模块（含 AI）跑分完成，AI 推理真实执行（NEON=1 ARM_FMA=1 LLAMAFILE=1）。

## 3. 真实成绩（UBP-1.0 / UBS-1.0，参考 UB-REF-M4-v1）
完整四模块运行（`reports/android_ubp_full.json`）：

| 模块 | 分数 |
|---|---|
| **Overall v1** | **1065.2** |
| CPU | 703.7 |
| Memory | 853.7 |
| Storage | 6835.5 |
| AI（CPU） | 313.5 |

AI 原始指标（CPU 后端，Micro-Model 28M 档）：
| 指标 | 值 | 单位 | 得分 |
|---|---|---|---|
| TTFT | 9.45 | ms | 572.4 |
| Prefill | 2938.68 | tok/s | 214.3 |
| Decode | 451.89 | tok/s | 216.2 |
| Multi-turn | 512.56 | tok/s | 266.6 |
| Stability CV | 0.214 | — | 849.9 |

元数据：模型 SHA-256 `f84112155ccfadb5…`（与冻结参考一致）；llama.cpp `ggml-0.19.0`，
commit `master-snapshot-20261227`；后端 cpu；精度 Q4_K_M 权重 / F32 计算；warnings 空。

仅 CPU/内存/存储运行（`reports/android_ubp_cpu_mem_sto.json`）：Overall=null
（协议要求四模块齐全，AI 缺失时综合分置空，**正确行为**）。

## 4. 截图
- `reports/android_results.png`：CPU/内存/存储结果页。
- `reports/android_full_results.png`：完整四模块结果页（Overall 1065.2）。

## 5. 已知问题
- 硬件型号/GPU 在 Android 部分 Unknown（待 JNI 补 `Build.SOC_MODEL` 等）。
- x86_64 切片无 AI。
- 沙盒存储 I/O 语义独立，不与桌面混合排名。
- 模拟器成绩仅供功能验证。