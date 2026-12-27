#!/bin/bash
# UniBenchmark iOS 构建（SwiftUI + Rust 静态库 C ABI）
# 前置: Xcode, xcodegen, Rust (aarch64-apple-ios / -sim targets)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
cd "$ROOT/app/ios"
mkdir -p lib
# 模拟器构建用 sim 切片；真机用 device 切片
SLICE="${IOS_SLICE:-sim}"
if [ "$SLICE" = "sim" ]; then
  cp "$ROOT/core/target/aarch64-apple-ios-sim/release/libub_core.a" lib/
else
  cp "$ROOT/core/target/aarch64-apple-ios/release/libub_core.a" lib/
fi
xcodegen generate
xcodebuild -project UniBenchmark.xcodeproj -scheme UniBenchmark \
  -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
  -configuration Release CODE_SIGNING_ALLOWED=NO build
echo "iOS BUILD OK"