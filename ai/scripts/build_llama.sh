#!/bin/bash
# 构建优化版 llama.cpp（静态库，Metal + Accelerate）并记录完整构建信息。
# 用法: ai/scripts/build_llama.sh [llama.cpp源码目录]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="${1:-$HOME/Downloads/llama.cpp-master}"
BUILD="$ROOT/ai/build"
BRIDGE="$ROOT/ai/bridge"
export PATH=/opt/homebrew/bin:$PATH

[ -f "$SRC/include/llama.h" ] || { echo "llama.cpp source not found: $SRC"; exit 1; }

CMAKE_ARGS=(
  -S "$SRC" -B "$BUILD"
  -DCMAKE_BUILD_TYPE=Release
  -DBUILD_SHARED_LIBS=OFF
  -DGGML_NATIVE=ON
  -DGGML_METAL=ON
  -DGGML_METAL_EMBED_LIBRARY=ON
  -DGGML_BLAS=ON
  -DGGML_BLAS_VENDOR=Apple
  -DGGML_ACCELERATE=ON
  -DLLAMA_BUILD_TESTS=OFF
  -DLLAMA_BUILD_EXAMPLES=OFF
  -DLLAMA_BUILD_TOOLS=OFF
  -DLLAMA_BUILD_COMMON=OFF
  -DLLAMA_CURL=OFF
)
cmake "${CMAKE_ARGS[@]}"
cmake --build "$BUILD" --config Release -j 8 --target llama ggml

# 桥接层静态库
clang++ -std=c++17 -O2 -c "$BRIDGE/ub_ai_bridge.cpp" \
  -I"$SRC/include" -I"$SRC/ggml/include" -o "$BRIDGE/ub_ai_bridge.o"
ar rcs "$BRIDGE/libub_ai_bridge.a" "$BRIDGE/ub_ai_bridge.o"

# 构建信息（供 Rust include_str! 嵌入报告）
COMMIT="$(git -C "$SRC" rev-parse HEAD 2>/dev/null || echo 'unknown (source snapshot, no .git)')"
TREE_HASH="$(cat "$SRC/CMakeLists.txt" "$SRC/include/llama.h" "$SRC/src/llama-model.cpp" 2>/dev/null | shasum -a 256 | cut -d' ' -f1)"
GGML_VER="$(grep -h 'set(GGML_VERSION_' "$SRC/ggml/CMakeLists.txt" | grep -o '[0-9]*' | paste -sd. -)"
COMPILER="$(clang --version | head -1)"
cat > "$BRIDGE/ub_ai_build_info.json" <<EOF
{
  "engine": "llama.cpp",
  "source_dir": "$SRC",
  "commit": "$COMMIT",
  "source_tree_sha256": "$TREE_HASH",
  "ggml_version": "$GGML_VER",
  "cmake_args": "$(printf '%s ' "${CMAKE_ARGS[@]}" | sed 's/"/\\\\"/g')",
  "compiler": "$COMPILER",
  "backends": ["cpu(NEON,Accelerate)", "metal"],
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
EOF
echo "BUILD OK: $BUILD"