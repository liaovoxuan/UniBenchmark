# UniBenchmark V0.2 多平台移植 — 总验收报告

日期：2026-12-27 · 宿主：MacBook Air M4（ARM64）+ 云主机（Ubuntu 22.04 x86_64）。
协议：**UBP-1.0 / UBS-1.0**，参考设备 **UB-REF-M4-v1**（已冻结）。
统一 Rust Core + C ABI v1 + 同一 LocalAI 模型（SHA-256 `f84112155ccfadb5…`）。

## 1. 平台验收矩阵
| 平台 | 原生 UI | 核心调用 | 构建 | 运行验证 | AI | Git Commit |
|---|---|---|---|---|---|---|
| macOS（参考） | SwiftUI | Rust FFI | ✅ | ✅ M4 实机 Overall 1000.7 | ✅ CPU+Metal | 既有 0.1 |
| Windows | WinUI 3 + C# | P/Invoke | ✅ 交叉 DLL | ✅ Wine6 全量+AI+取消（**模拟，非物理 Windows**） | ✅ CPU | `fce2147` |
| Linux | GTK4 | C ABI | ✅ 原生 .so | ✅ 云 VM 实跑 Overall 689.0 + 截图 | ✅ CPU | `406d115` |
| Android | Kotlin+Compose | JNI | ✅ APK 49MB | ✅ arm64 模拟器 Overall 1065.2（**模拟器，非物理设备**） | ✅ CPU NEON | `43f852d` |
| iOS | SwiftUI | C ABI | ✅ arm64 sim .app | ⏳ 构建+链接验证；运行待 9GB 运行时 | ⏳ Unsupported | `fe53902` |
| HarmonyOS | ArkTS+ArkUI | NAPI | ✅ HAP 2.3MB | ⏳ 构建验证；安装待签名 | ⏳ Unsupported | `7046b0f` |

**诚实标注**：Windows 为 Wine 兼容层验证（非物理 Windows）；Android 为模拟器（非物理设备）；
iOS/HarmonyOS 当前为构建验证，未声称实机运行通过。所有成绩来自真实计算，无模拟/随机/假数据。

## 2. 真实成绩摘录（UBS-1.0，参考 M4=1000）
- **macOS M4 实机**：Overall v1 = 1000.7（参考基准）。
- **Linux 云 VM（EPYC 9Y24）**：Overall v1 = 689.0；AI Decode 1346 tok/s。
- **Android 模拟器（arm64）**：Overall v1 = 1065.2（CPU 703.7 / Mem 853.7 / Sto 6835.5 / AI 313.5）；
  AI TTFT 9.45ms / Prefill 2938.7 / Decode 451.9 / Multi-turn 512.6 tok/s。
- **Windows Wine**：AI CPU TTFT 110ms / 74.2 tok/s（兼容层，仅供功能验证）。

不同环境/Profile/后端不混合排名；AI 加速后端独立计分；缺失模块标 Unsupported，综合分置 null。

## 3. 统一性保证
- 六平台共享同一 Rust Core（调度/注册/执行/硬件检测/结果/计分/报告/插件）与 C ABI v1。
- 同一模型权重 + SHA-256 + Tokenizer + 量化 + llama.cpp commit + Prompt + 采样参数。
- 同一 JSON Schema 报告 + SQLite 历史结构；原始测量完整保留（n=5 CPU/Mem/AI，n=3 Storage）。
- 计分公式公开（`core/src/ubs1.rs`）：高优 1000·A/R，低优 1000·R/A，稳定性 1000·(1+Rcv)/(1+cv)，
  模块加权几何平均，Overall=(CPU·Mem·Sto·AI_CPU)^0.25。

## 4. 跨平台关键修复（已固化进源码/脚本）
- ARM Linux/Android `c_char=u8`（macOS i8）：ai.rs 缓冲区统一 `libc::c_char`。
- `libsqlite3-sys` 交叉：各目标需 `CC_*` + `AR_*`/`RANLIB_*`（iOS 另需 isysroot CFLAGS）。
- Android 桥接独立命名 `libub_ai_bridge_android.a` + `ai/build-android` + `c++_shared`。
- Windows mingw 静态 stdc++/winpthread；ggml `SetThreadInformation` 动态解析补丁（Wine6）。
- Linux .so 需 -fPIC + gomp；GTK4.6 用 GtkFileChooserNative。
- HarmonyOS：私有 hvigor 插件 file: 路径、modelVersion 5.0.0、ASCII 路径、资源引用、去重 so、JDK17。
- iOS：部署目标 16.0、ARCHS=arm64、@State 单变量、ForEach.indices。

## 5. 单元测试
`cargo test --release --features ai`：**50 passed / 0 failed**（含 AI 计分、取消、进度、稳定性）。
跨平台修改后无回归。

## 6. 许可证
- 仓库**无 LICENSE 文件**；`core/Cargo.toml` 标 MIT，与指令所述 MITNC-1.1 不一致。
- 未擅自创建/替换许可证；已建 `THIRD_PARTY_NOTICES.md` 声明依赖归属，待所有者确认正式许可证。

## 7. 已知问题与下一阶段
1. **iOS 运行验证**：装 iOS 27.3 模拟器运行时（~9GB）后 boot/install/launch + 截图。
2. **HarmonyOS 签名+运行**：DevEco 调试签名后安装到模拟器/真机。
3. **AI 后端补全**：iOS（Metal）、HarmonyOS（llama.cpp OHOS）、Windows/Linux/Android Vulkan。
4. **硬件识别**：Android（Build.SOC_MODEL）、iOS（sysctl）、HarmonyOS（deviceInfo）补全 Unknown 字段。
5. **WinUI3 运行时**：需真实 Windows 验证 UI（当前 Wine 验证引擎闭环）。
6. **排行榜**：统一 JSON 接口已预留；在线排行榜与用户授权提交待开发。
7. 移动/沙盒存储 Profile 与桌面分离，排行榜分组按协议第十一节匹配。

## 8. 交付物索引
- 源码：`core/`、`app/{macos,windows,linux,android,ios,harmonyos}/`、`ai/`。
- 文档：`docs/{UBP-1.0,SCORING,RESULT_SCHEMA*,WINDOWS/LINUX/ANDROID/IOS/HARMONYOS_VERIFICATION}.md`、各平台 README。
- 报告：`reports/{android_ubp_full,linux_ubp_full,windows_wine_ai_cpu}.json`、各平台截图、`harmonyos_entry_unsigned.hap`。
- 参考基准：`assets/reference/UB-REF-M4-v1.json`（冻结，SHA d84f4460…）。
- 许可：`THIRD_PARTY_NOTICES.md`。