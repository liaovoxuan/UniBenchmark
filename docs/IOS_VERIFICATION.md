# UniBenchmark iOS 验证报告（V0.2）

日期：2026-12-27 · 工具链：Xcode 27.3（DEVELOPER_DIR 切换），xcodegen 2.49.1，
Rust stable，宿主 MacBook Air M4。**明确标注：构建+链接验证；模拟器运行验证待运行时下载（约 9GB）。**

## 1. Rust 核心静态库 ✅
| 目标 | 结果 |
|---|---|
| `aarch64-apple-ios`（真机） | ✅ libub_core.a 26MB |
| `aarch64-apple-ios-sim`（模拟器） | ✅ libub_core.a 26MB |

交叉要点：`libsqlite3-sys` 需 `CC_<target>`=SDK clang + `CFLAGS`（`-arch arm64 -isysroot <SDK> -mios-version-min=16.0`）。

## 2. App 构建+链接 ✅
`xcodebuild ... -sdk iphonesimulator ARCHS=arm64 ONLY_ACTIVE_ARCH=YES` → **BUILD SUCCEEDED**。

产物 `UniBenchmark.app`（Release-iphonesimulator）核验：
- 二进制 `UniBenchmark`：3.1MB，`lipo -info` = **arm64**（Non-fat）。
- Rust 核心符号静态链接：`nm` 显示 `T _ub_create`、`T _ub_start`、`T _ub_get_device_info`。
- Bundle ID `com.localai.unibenchmark`；Info.plist/PkgInfo 齐全。

## 3. 构建过程修复的问题
1. 部署目标 14.0 过低（Xcode 27.3 支持 15.0–27.3）→ 16.0。
2. 模拟器链接报 `required architecture x86_64`（默认含 x86_64）→ `ARCHS=arm64 ONLY_ACTIVE_ARCH=YES`。
3. SwiftUI `@State private var a=..., b=...` 多变量同行 → 拆分独立声明。
4. 字典数组 `ForEach(_, id: \.self as ...)` 非法 → 改 `ForEach(_.indices, id: \.self)`。
5. `libsqlite3-sys` 交叉失败 → SDK clang + isysroot CFLAGS。

## 4. 待完成（下一阶段）
- **模拟器运行验证**：iOS 27.3 模拟器运行时约 9GB，本环境下载速率 ~0.6MB/s（约 4h），
  本会话未安装；已停止下载。装好后可 `simctl boot/install/launch` + 截图验证。
- **AI 推理后端**：llama.cpp iOS CPU/Metal 接入（核心已就绪，AI 模块当前 Unsupported）。
- 硬件识别 iOS sysctl 适配。
- 真机测试（需签名 + 设备）。

## 5. 结论
iOS 原生 SwiftUI 应用工程完整，Rust 核心静态库双切片编译成功，app 构建链接通过（arm64 模拟器
二进制含核心符号）。运行验证受模拟器运行时下载阻塞，如实记录为待验证，未声称运行通过。