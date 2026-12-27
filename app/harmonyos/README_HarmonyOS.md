# UniBenchmark HarmonyOS（V0.2）

原生 **ArkTS + ArkUI** 界面，通过 **NAPI（Native C/C++）** 调用统一 **Rust Core**（C ABI v1），
遵守 **UBP-1.0 / UBS-1.0**。AI 以实际兼容性为准（当前核心已交叉编译，AI 推理后端待接入）。

## 技术栈
| 层 | 技术 |
|---|---|
| UI | ArkTS + ArkUI（Tabs 7 屏） |
| 桥接 | NAPI（`entry/src/main/cpp/napi_init.cpp`，模块名 `ub_napi`） |
| 核心 | Rust `libub_core.so`（`aarch64-unknown-linux-ohos`，OHOS NDK 交叉） |
| 构建 | hvigor 6.26.8 + CMake/Ninja（OHOS NDK llvm），DevEco Studio SDK API 26 |
| 历史 | SQLite（应用沙盒 `filesDir/unibenchmark/history.db`） |

## 工程结构
```
app/harmonyos/
├── AppScope/app.json5 + resources（app_name/app_icon）
├── build-profile.json5 / oh-package.json5 / hvigorfile.ts
├── hvigor/hvigor-config.json5（modelVersion 5.0.0，本地插件）
└── entry/
    ├── build-profile.json5（externalNativeOptions → CMakeLists）
    ├── src/main/module.json5 / resources
    ├── src/main/ets/{entryability/EntryAbility.ets, pages/Index.ets, engine/Engine.ets}
    ├── src/main/cpp/{CMakeLists.txt, napi_init.cpp, types/libub_napi/Index.d.ts}
    └── libs/arm64-v8a/libub_core.so（预编译 Rust 核心）
```

## 构建
前置：DevEco Studio（含 SDK API 26、hvigor、ohpm、node）、JDK17、
Rust `aarch64-unknown-linux-ohos` 目标。

```bash
./build_harmonyos.sh        # 交叉编译 Rust .so + NAPI 桥接 + 模型入 rawfile
```
HAP 打包（hvigor）：
```bash
export NODE_HOME=/Applications/DevEco-Studio.app/Contents/tools/node
export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
export PATH=$JAVA_HOME/bin:$NODE_HOME/bin:/Applications/DevEco-Studio.app/Contents/tools/hvigor/bin:$PATH
export DEVECO_SDK_HOME=/Applications/DevEco-Studio.app/Contents/sdk
# 注意：hvigor 要求项目路径仅含 ASCII（字母/数字/-_./空格/@），中文路径会报 00306003。
# 若在中文路径下，先复制到纯 ASCII 路径再构建。
hvigorw --mode module -p product=default -p buildMode=debug assembleHap --no-daemon
```
产物：`entry/build/default/outputs/default/entry-default-unsigned.hap`。

## 关键适配点（已验证）
- OHOS `target_os="ohos"`：核心 `platform.rs` 走 unix 路径（POSIX open/pread/pwrite）。
- NAPI 桥接独立编译为 `libub_napi.so`（CMake/Ninja），链接 `libub_core.so` + `libace_napi.z.so`。
- `hvigor-config.json5` 与根 `oh-package.json5` 均需 `modelVersion: "5.0.0"`。
- `@ohos/hvigor-ohos-plugin` 为华为私有包，公网 npm 无；用 `file:` 指向 DevEco 内置插件。
- `app.label`/`module.description` 必须用 `$string:`/`$media:` 资源引用，不能字面量。
- `libub_napi.so` 由 CMake 生成，**不要**再预置到 `libs/`（否则 ProcessLibs 报重复）。
- 打包工具需 Java（JDK17）。

## 已知限制
- 当前 HAP 为 **unsigned**（未配置 signingConfigs）；安装到设备/模拟器需 DevEco 调试签名。
- AI 推理后端（llama.cpp OHOS）尚未接入；核心已具备，AI 模块标记 Unsupported，不伪造成绩。
- 硬件识别在 OHOS 上部分 Unknown（待 NAPI 补 deviceInfo）。
- 存储为沙盒 I/O，独立配置，不与桌面混合排名。