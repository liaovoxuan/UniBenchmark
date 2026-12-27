#!/bin/bash
# UniBenchmark Android AI：llama.cpp CPU 后端交叉编译（NDK）+ 桥接 + 核心含 ai feature
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
LLAMA_SRC="${LLAMA_SRC:-$HOME/Downloads/llama.cpp-master}"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
NDK="$SDK/ndk/29.0.14206865"
TC="$NDK/toolchains/llvm/prebuilt/darwin-x86_64/bin"
export PATH=/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:$PATH
BUILD="$ROOT/ai/build-android"
mkdir -p "$BUILD"; cd "$BUILD"
cmake "$LLAMA_SRC" -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-26 \
  -DBUILD_SHARED_LIBS=OFF -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF \
  -DGGML_METAL=OFF -DGGML_VULKAN=OFF -DGGML_CUDA=OFF -DGGML_OPENMP=OFF \
  -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_SERVER=OFF \
  -DGGML_NATIVE=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON > cmake.log 2>&1
cmake --build . --target llama ggml -j8 > build.log 2>&1
find "$BUILD" -name "libllama.a" -exec cp {} "$BUILD/libllama.a" \;
find "$BUILD" -name "libggml.a" -exec cp {} "$BUILD/libggml.a" \;
find "$BUILD" -name "libggml-base.a" -exec cp {} "$BUILD/libggml-base.a" \;
find "$BUILD" -name "libggml-cpu.a" -exec cp {} "$BUILD/libggml-cpu.a" \;
COMMIT="master-snapshot-$(date +%Y%m%d)"
[ -d "$LLAMA_SRC/.git" ] && COMMIT=$(git -C "$LLAMA_SRC" rev-parse HEAD)
"$TC/aarch64-linux-android26-clang++" -std=c++17 -O2 -fPIC -c "$ROOT/ai/bridge/ub_ai_bridge.cpp" \
  -I"$LLAMA_SRC/include" -I"$LLAMA_SRC/ggml/include" -I"$ROOT/ai/bridge" -o ub_ai_bridge.o
"$TC/llvm-ar" rcs "$ROOT/ai/bridge/libub_ai_bridge_android.a" ub_ai_bridge.o
cat > "$ROOT/ai/bridge/ub_ai_build_info_android.json" <<EOF
{"llama_cpp_version":"ggml-0.19.0","llama_cpp_commit":"$COMMIT","compile_flags":"-O3 -DNDEBUG GGML_CPU=ON GGML_METAL=OFF GGML_VULKAN=OFF ANDROID_ABI=arm64-v8a android-26","backend_default":"cpu","precision":"Q4_K_M weights / F32 compute","android":true}
EOF
cd "$ROOT/core"
export CC_aarch64_linux_android="$TC/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$TC/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$TC/llvm-ar"
export RANLIB_aarch64_linux_android="$TC/llvm-ranlib"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC/aarch64-linux-android26-clang"
export UB_AI_BUILD_INFO="$ROOT/ai/bridge/ub_ai_build_info_android.json"
cargo build --release --features ai --target aarch64-linux-android
echo "ANDROID AI BUILD OK"