# UniBenchmark HarmonyOS 验证报告（V0.2）

日期：2026-12-27 · 工具链：DevEco Studio SDK **HarmonyOS 26.0.0（API 26）**，hvigor 6.26.8，
OHOS NDK llvm，宿主 MacBook Air M4。**明确标注：HAP 构建验证，未在物理设备/模拟器安装运行（需签名）。**

## 1. 原生层交叉编译 ✅
| 项 | 结果 |
|---|---|
| Rust 核心 `aarch64-unknown-linux-ohos` | ✅ libub_core.so 1.4MB（OHOS NDK clang） |
| NAPI 桥接 `libub_napi.so`（独立编译） | ✅ 链接 libace_napi.z.so / hilog_ndk.z |
| platform.rs OHOS unix 路径 | ✅ POSIX open/pread/pwrite |

## 2. HAP 构建 ✅（hvigor assembleHap）
`BUILD SUCCESSFUL`，33 任务。关键阶段全部通过：
- ArkTS 编译 → `ets/modules.abc`（49KB 字节码）
- `BuildNativeWithNinja`（CMake/Ninja 编译 NAPI 桥接）
- `ProcessLibs` / `DoNativeStrip` / `CacheNativeLibs`
- `ProcessCompiledResources` / `PackageHap` / `PackingCheck`
- `SignHap`：**跳过签名**（未配置 signingConfigs，产出 unsigned HAP）

产物 `reports/harmonyos_entry_unsigned.hap`（2.3MB），内容核验：
```
libs/arm64-v8a/libub_napi.so    55704   (NAPI 桥接)
libs/arm64-v8a/libub_core.so  1058608   (Rust 核心)
libs/arm64-v8a/libc++_shared.so 1262504 (OHOS C++ 运行时)
ets/modules.abc               49240    (ArkTS 字节码)
module.json / pack.info
```

## 3. 构建过程修复的问题
1. 私有插件 `@ohos/hvigor-ohos-plugin` 公网 npm 404 → `file:` 指向 DevEco 内置插件。
2. `modelVersion` 缺失（00303024）→ hvigor-config 与根 oh-package 均设 `"5.0.0"`。
3. 中文项目路径（00306003）→ 复制到纯 ASCII 路径 `/tmp/ub_hmos` 构建。
4. `app.label` 字面量不合 pattern → 改 `$string:app_name` + 字符串/图标资源。
5. `execution.analyzeFiles` 等字段不合 schema → 简化 execution 块。
6. `libub_napi.so` 重复（CMake 生成 + 预置）→ 移除 libs/ 预置副本。
7. 打包工具缺 Java → 设 JAVA_HOME=openjdk@17。

## 4. 待完成（下一阶段）
- **签名 + 安装运行**：需 DevEco 调试证书（自动签名）或手动 keystore；当前 unsigned 无法安装。
- **AI 推理后端**：llama.cpp OHOS 交叉编译接入（核心已就绪，AI 模块当前 Unsupported）。
- 硬件识别 NAPI 补充（deviceInfo）。
- 模拟器/真机实测成绩（当前无 HarmonyOS 实测分数，不伪造）。

## 5. 结论
HarmonyOS 原生应用工程完整、ArkTS+NAPI+Rust 核心全链路**编译打包成功**，HAP 含全部原生库与
ArkTS 字节码。安装运行受签名阻塞，如实记录为待验证，未声称实机通过。