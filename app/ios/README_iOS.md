# UniBenchmark iOS（V0.2）

原生 **SwiftUI** 界面，通过 **C ABI v1** 调用统一 **Rust Core**（静态库 `libub_core.a`），
遵守 **UBP-1.0 / UBS-1.0**。AI 优先 llama.cpp CPU，支持条件下接入 Metal（待接入）。

## 技术栈
| 层 | 技术 |
|---|---|
| UI | SwiftUI（TabView 7 屏：首页/设备/跑分/结果/历史/AI/设置） |
| 桥接 | C ABI（BridgingHeader.h → ub_core.h），Engine.swift 轮询封装 |
| 核心 | Rust `libub_core.a`（aarch64-apple-ios / aarch64-apple-ios-sim） |
| 工程 | xcodegen（project.yml）+ xcodebuild |
| 历史 | SQLite（应用 Documents/history.db） |

## 构建
前置：Xcode（DEVELOPER_DIR 指向 Xcode.app）、xcodegen、Rust iOS 目标。

```bash
# 1. Rust 静态库（device + sim）。libsqlite3-sys 交叉需 SDK clang + isysroot：
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
SDKP=$(xcrun --sdk iphonesimulator --show-sdk-path)
export CC_aarch64_apple_ios_sim=$(xcrun --sdk iphonesimulator -f clang)
export CFLAGS_aarch64_apple_ios_sim="-arch arm64 -isysroot $SDKP -mios-version-min=16.0"
cd core && cargo build --release --target aarch64-apple-ios-sim

# 2. App（默认 sim 切片）
cd app/ios && ./build_ios.sh
# 或手动：
mkdir -p lib && cp ../../core/target/aarch64-apple-ios-sim/release/libub_core.a lib/
xcodegen generate
xcodebuild -project UniBenchmark.xcodeproj -scheme UniBenchmark \
  -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
  -configuration Release CODE_SIGNING_ALLOWED=NO ARCHS=arm64 ONLY_ACTIVE_ARCH=YES build
```

## 关键适配点（已验证）
- 部署目标需 ≥15.0（Xcode 27.3 范围 15.0–27.3）；本工程设 16.0。
- 模拟器默认含 x86_64，需 `ARCHS=arm64 ONLY_ACTIVE_ARCH=YES`（M4 模拟器为 arm64）。
- `libsqlite3-sys` 交叉编译需 `CC_<target>` + `CFLAGS`（-isysroot SDK）。
- SwiftUI `@State` 不允许多变量同行声明；字典数组 ForEach 用 `.indices`。
- Rust 核心符号（_ub_create/_ub_start/_ub_get_device_info）静态链接进 app 二进制。

## 沙盒与限制
- 模型从 Bundle 提取到 Documents；历史库同在 Documents；无额外权限。
- **iOS 沙盒存储测试为独立配置**，I/O 语义与桌面不同，不与桌面混合排名（UBP-1.0）。
- 后台运行/内存/温度受 iOS 限制；测试在后台队列执行，UI 轮询，支持取消。

## 已知限制
- AI 推理后端（llama.cpp iOS/Metal）尚未接入；核心已编译，AI 模块当前 Unsupported。
- 硬件识别在 iOS 部分 Unknown（hwinfo 待 iOS sysctl 适配）。
- **运行时验证待完成**：iOS 27.3 模拟器运行时约 9GB，本环境下载过慢未装；
  当前为构建+链接验证（arm64 模拟器 .app 已产出），未声称实机/模拟器运行通过。