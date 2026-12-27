#!/bin/bash
# UniBenchmark Android 构建：Rust .so（NDK 交叉）+ JNI + Compose APK
# 前置: JDK17, Android SDK (cmdline-tools, ndk;29, platforms;android-35), Gradle 8.9+
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
NDK="$SDK/ndk/29.0.14206865"
TC="$NDK/toolchains/llvm/prebuilt/darwin-x86_64/bin"
[ -d "$TC" ] || TC="$NDK/toolchains/llvm/prebuilt/darwin-aarch64/bin"
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home}"

# 1. AI 后端（llama.cpp CPU，arm64）+ Rust 核心 .so
#    arm64-v8a 含 AI feature；x86_64 仅 CPU/内存/存储（模拟器兼容，AI 标记 Unsupported）
bash "$ROOT/ai/scripts/build_llama_android.sh"
for T in aarch64-linux-android x86_64-linux-android; do
  rustup target add "$T" 2>/dev/null || true
done
cd "$ROOT/core"
CC_aarch64="$TC/aarch64-linux-android26-clang"
CC_x86="$TC/x86_64-linux-android26-clang"
export CC_aarch64_linux_android="$CC_aarch64"
export CXX_aarch64_linux_android="$TC/aarch64-linux-android26-clang++"
export CC_x86_64_linux_android="$CC_x86"
export CXX_x86_64_linux_android="$TC/x86_64-linux-android26-clang++"
export AR_aarch64_linux_android="$TC/llvm-ar"
export RANLIB_aarch64_linux_android="$TC/llvm-ranlib"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64"
export AR_x86_64_linux_android="$TC/llvm-ar"
export RANLIB_x86_64_linux_android="$TC/llvm-ranlib"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$CC_x86"
export UB_AI_BUILD_INFO="$ROOT/ai/bridge/ub_ai_build_info_android.json"
cargo build --release --features ai --target aarch64-linux-android
cargo build --release --target x86_64-linux-android

# 2. JNI 桥接 .so
JNI="$ROOT/app/android/app/src/main/jniLibs"
mkdir -p "$JNI/arm64-v8a" "$JNI/x86_64"
for ABI in arm64-v8a x86_64; do
  case $ABI in
    arm64-v8a) CC="$CC_aarch64"; RUST=aarch64-linux-android;;
    x86_64) CC="$CC_x86"; RUST=x86_64-linux-android;;
  esac
  "$CC" -shared -O2 -fPIC "$ROOT/app/android/app/src/main/cpp/ub_jni.c" \
    -I"$ROOT/core/include" -I"$NDK/toolchains/llvm/prebuilt/"*/sysroot/usr/include \
    -L"$ROOT/core/target/$RUST/release" -lub_core -llog \
    -o "$JNI/$ABI/libub_jni.so" -Wl,-rpath,'$ORIGIN'
  cp "$ROOT/core/target/$RUST/release/libub_core.so" "$JNI/$ABI/"
  # arm64 含 AI（C++），需打包 NDK 共享 libc++
  if [ "$ABI" = "arm64-v8a" ]; then
    cp "$NDK/toolchains/llvm/prebuilt/"*/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so "$JNI/$ABI/"
  fi
done

# 3. 模型入 assets
ASSETS="$ROOT/app/android/app/src/main/assets"
mkdir -p "$ASSETS"
cp "$ROOT/assets/models/localai-pro-birthday-q4_k_m.gguf" "$ASSETS/"

# 4. APK
cd "$ROOT/app/android"
gradle assembleDebug --no-daemon
echo "APK: app/build/outputs/apk/debug/app-debug.apk"