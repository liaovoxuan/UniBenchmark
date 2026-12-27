#!/bin/bash
# 交叉编译 Windows x86-64 llama.cpp（mingw，CPU only）+ 桥接层 + 构建信息
# 在 macOS/Linux 主机上运行；产物供 Rust --target x86_64-pc-windows-gnu --features ai 链接
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="${1:-$HOME/Downloads/llama.cpp-master}"
BUILD="$ROOT/ai/build-windows"
BRIDGE="$ROOT/ai/bridge"
export PATH=/opt/homebrew/bin:$PATH
TC="$BUILD/mingw-toolchain.cmake"
mkdir -p "$BUILD"
cat > "$TC" <<'EOF'
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR AMD64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH /opt/homebrew/opt/mingw-w64/toolchain-x86_64)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
EOF
CMAKE_ARGS=(
  -S "$SRC" -B "$BUILD"
  -DCMAKE_TOOLCHAIN_FILE="$TC"
  -DCMAKE_BUILD_TYPE=Release
  -DBUILD_SHARED_LIBS=OFF
  -DGGML_NATIVE=OFF
  -DGGML_METAL=OFF
  -DGGML_BLAS=OFF
  -DGGML_ACCELERATE=OFF
  -DGGML_OPENMP=OFF
  -DLLAMA_BUILD_TESTS=OFF
  -DLLAMA_BUILD_EXAMPLES=OFF
  -DLLAMA_BUILD_TOOLS=OFF
  -DLLAMA_BUILD_COMMON=OFF
  -DLLAMA_CURL=OFF
)
cmake "${CMAKE_ARGS[@]}"
cmake --build "$BUILD" --config Release -j 8 --target llama ggml
# mingw ld 需要 lib 前缀
for f in ggml ggml-base ggml-cpu; do ln -sf "$f.a" "$BUILD/ggml/src/lib$f.a"; done
x86_64-w64-mingw32-g++ -std=c++17 -O2 -c "$BRIDGE/ub_ai_bridge.cpp" \
  -I"$SRC/include" -I"$SRC/ggml/include" -o "$BRIDGE/ub_ai_bridge_win.o"
x86_64-w64-mingw32-ar rcs "$BRIDGE/libub_ai_bridge_win.a" "$BRIDGE/ub_ai_bridge_win.o"
COMMIT="$(git -C "$SRC" rev-parse HEAD 2>/dev/null || echo 'unknown (source snapshot, no .git)')"
TREE_HASH="$(cat "$SRC/CMakeLists.txt" "$SRC/include/llama.h" "$SRC/src/llama-model.cpp" 2>/dev/null | shasum -a 256 | cut -d' ' -f1)"
GGML_VER="$(grep -h 'set(GGML_VERSION_' "$SRC/ggml/CMakeLists.txt" | grep -o '[0-9]*' | paste -sd. -)"
COMPILER="$(x86_64-w64-mingw32-g++ --version | head -1)"
cat > "$BRIDGE/ub_ai_build_info_win.json" <<EOF
{
  "engine": "llama.cpp",
  "source_dir": "$SRC",
  "commit": "$COMMIT",
  "source_tree_sha256": "$TREE_HASH",
  "ggml_version": "$GGML_VER",
  "cmake_args": "$(printf '%s ' "${CMAKE_ARGS[@]}" | sed 's/"/\\\\"/g')",
  "compiler": "$COMPILER",
  "backends": ["cpu(mingw, portable x86-64)"],
  "target": "x86_64-pc-windows-gnu",
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
EOF
echo "WINDOWS LLAMA BUILD OK"