# UniBenchmark Android（V0.2）

原生 **Kotlin + Jetpack Compose** 界面，通过 **JNI** 调用统一 **Rust Core**（C ABI v1），
遵守 **UBP-1.0 / UBS-1.0**，AI 采用统一 **LocalAI 模型 + llama.cpp CPU 后端（NEON）**。

## 技术栈
| 层 | 技术 |
|---|---|
| UI | Kotlin + Jetpack Compose（Material3，7 屏底部导航） |
| 桥接 | JNI（`app/src/main/cpp/ub_jni.c`，轮询式进度） |
| 核心 | Rust `libub_core.so`（C ABI v1，与 macOS/Windows/Linux 同源） |
| AI | llama.cpp CPU（GGML_CPU，NEON/ARM_FMA），`libub_ai_bridge_android.a` |
| C++ 运行时 | NDK `libc++_shared.so`（随 APK 打包） |
| 历史 | SQLite（应用沙盒 `filesDir/unibenchmark/history.db`） |

## 目标架构
- `arm64-v8a`：完整功能（CPU/内存/存储/AI）。
- `x86_64`：模拟器兼容，CPU/内存/存储；AI 标记 Unsupported（未交叉编译 x86_64 llama）。

## 构建
前置：JDK17、Android SDK（cmdline-tools、`ndk;29.0.14206865`、`platforms;android-35`）、Gradle 8.9、
Rust（`aarch64-linux-android` / `x86_64-linux-android` 目标）、llama.cpp 源码（`~/Downloads/llama.cpp-master`）。

```bash
export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
export ANDROID_HOME=$HOME/Library/Android/sdk
./build_android.sh          # 交叉编译 .so + JNI + 模型入 assets + assembleDebug
```
产物：`app/build/outputs/apk/debug/app-debug.apk`。

NDK 下载若 dl.google.com 缓慢，可用腾讯镜像：
`https://mirrors.cloud.tencent.com/AndroidSDK/android-ndk-r29-darwin.zip`（实测 ~4MB/s）。

## 运行与测试
```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.localai.unibenchmark/.MainActivity
```
模拟器（arm64 镜像）：
```bash
avdmanager create avd -n ub -k "system-images;android-35;google_apis;arm64-v8a" -d pixel_6
emulator -avd ub -no-window -gpu swiftshader_indirect
```

## 沙盒与权限
- 模型从 `assets` 提取到应用私有 `filesDir`；历史库同在私有目录。
- **不申请任何危险权限**；存储测试仅在应用沙盒内进行。
- 后台测试通过协程在 IO 线程执行，UI 轮询进度，支持取消。

## 已知限制
- x86_64 切片不含 AI。
- 硬件识别（CPU 型号/GPU）在 Android 上部分为 Unknown（需 `Build.SOC_MODEL` 等 JNI 补充，下一阶段）。
- 存储为沙盒缓冲 I/O，与桌面 Direct I/O 语义不同，**不得混合排名**（UBP-1.0 要求）。
- 模拟器成绩仅作功能验证，不代表物理设备性能。