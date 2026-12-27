#!/bin/bash
# UniBenchmark HarmonyOS 构建：Rust .so（OHOS NDK 交叉）+ NAPI 桥接
# 前置: DevEco Studio SDK (openharmony/native, API 12+), Rust aarch64-unknown-linux-ohos 目标
# ArkTS/ArkUI HAP 打包需在 DevEco Studio 中用 hvigor 构建并签名（见 README_HarmonyOS.md）。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
OH="${OHOS_SDK:-/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native}"
CC="$OH/llvm/bin/aarch64-unknown-linux-ohos-clang"
CXX="$OH/llvm/bin/aarch64-unknown-linux-ohos-clang++"
SYS="$OH/sysroot"
rustup target add aarch64-unknown-linux-ohos 2>/dev/null || true

# 1. Rust 核心 .so
cd "$ROOT/core"
export CC_aarch64_unknown_linux_ohos="$CC"
export CXX_aarch64_unknown_linux_ohos="$CXX"
export AR_aarch64_unknown_linux_ohos="$OH/llvm/bin/llvm-ar"
export RANLIB_aarch64_unknown_linux_ohos="$OH/llvm/bin/llvm-ranlib"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_LINKER="$CC"
cargo build --release --target aarch64-unknown-linux-ohos

# 2. NAPI 桥接 + 部署
LIBS="$ROOT/app/harmonyos/entry/libs/arm64-v8a"
CPP="$ROOT/app/harmonyos/entry/src/main/cpp"
mkdir -p "$LIBS" "$CPP/include"
cp "$ROOT/core/target/aarch64-unknown-linux-ohos/release/libub_core.so" "$LIBS/"
cp "$ROOT/core/include/ub_core.h" "$CPP/include/"
"$CXX" -shared -O2 -fPIC -std=c++17 "$CPP/napi_init.cpp" \
  -I"$CPP/include" -I"$SYS/usr/include" \
  -L"$LIBS" -L"$SYS/usr/lib/aarch64-linux-ohos" \
  -lub_core -lace_napi.z -lhilog_ndk.z -o "$LIBS/libub_napi.so"

# 3. 模型入 rawfile
RF="$ROOT/app/harmonyos/entry/src/main/resources/rawfile"
mkdir -p "$RF"
cp "$ROOT/assets/models/localai-pro-birthday-q4_k_m.gguf" "$RF/"
echo "HarmonyOS native libs OK."

# 4. HAP 打包（hvigor）。hvigor 要求纯 ASCII 项目路径；中文路径需先复制。
DE="${DEVECO_HOME:-/Applications/DevEco-Studio.app/Contents}"
export NODE_HOME="$DE/tools/node"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"
export PATH="$JAVA_HOME/bin:$DE/tools/node/bin:$DE/tools/hvigor/bin:$DE/tools/ohpm/bin:$PATH"
export DEVECO_SDK_HOME="$DE/sdk"
HMOS="$ROOT/app/harmonyos"
BUILD_DIR="$HMOS"
case "$HMOS" in
  *[!a-zA-Z0-9._/@\ -]*)
    BUILD_DIR="/tmp/ub_hmos_build"
    rm -rf "$BUILD_DIR"; mkdir -p "$BUILD_DIR"; cp -R "$HMOS/" "$BUILD_DIR/"
    rm -rf "$BUILD_DIR/.hvigor" "$BUILD_DIR/build" "$BUILD_DIR/entry/build" "$BUILD_DIR/entry/.cxx"
    echo "中文路径 → 复制到 $BUILD_DIR 构建" ;;
esac
cd "$BUILD_DIR"
hvigorw --mode module -p product=default -p buildMode=debug assembleHap --no-daemon
echo "HAP: $BUILD_DIR/entry/build/default/outputs/default/entry-default-unsigned.hap（unsigned，安装需 DevEco 签名）"