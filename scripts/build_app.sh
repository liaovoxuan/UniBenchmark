#!/bin/bash
# 构建 UniBenchmark macOS 原生应用（SwiftUI + Rust Core）
# 前置: core 已用 --features ai 构建；模型已放入 assets/models/
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH=/opt/homebrew/bin:$PATH
APP="$ROOT/app/macos/UniBenchmark.app"

[ -f "$ROOT/core/target/release/libub_core.dylib" ] || { echo "先构建 Rust core"; exit 1; }

# 同步最新 C 头文件
cp "$ROOT/core/include/ub_core.h" "$ROOT/app/macos/Sources/CUBCore/include/ub_core.h"

(cd "$ROOT/app/macos" && swift build -c release)
BIN="$(cd "$ROOT/app/macos" && swift build -c release --show-bin-path)"

mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/UniversalBenchmark" "$APP/Contents/MacOS/"
cp "$ROOT/core/target/release/libub_core.dylib" "$APP/Contents/MacOS/"
# 将 dylib 引用改为 @rpath，保证 .app 可移动分发
OLD_REF="$(otool -L "$APP/Contents/MacOS/UniversalBenchmark" | grep 'libub_core.dylib' | awk '{print $1}' | head -1)"
install_name_tool -change "$OLD_REF" "@rpath/libub_core.dylib" "$APP/Contents/MacOS/UniversalBenchmark"
install_name_tool -id "@rpath/libub_core.dylib" "$APP/Contents/MacOS/libub_core.dylib"
cp "$ROOT/assets/models/localai-pro-birthday-q4_k_m.gguf" "$APP/Contents/Resources/"
cp "$ROOT/assets/branding/UniBenchmark.icns" "$APP/Contents/Resources/"

cat > "$APP/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIconFile</key><string>UniBenchmark.icns</string>
  <key>CFBundleName</key><string>UniBenchmark</string>
  <key>CFBundleDisplayName</key><string>UniBenchmark</string>
  <key>CFBundleIdentifier</key><string>com.localai.universalbenchmark</string>
  <key>CFBundleVersion</key><string>0.1.0</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleExecutable</key><string>UniversalBenchmark</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>UniBenchmark 0.1</string>
</dict></plist>
EOF

# ad-hoc 签名（本机运行）
codesign --force --deep -s - "$APP" 2>/dev/null || true
echo "APP OK: $APP"