#!/bin/bash
# Linux llama.cpp 构建（CPU，PIC，供 .so 链接）+ 桥接层 + 构建信息
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SRC="${1:-$ROOT/llama.cpp-master}"
BUILD="$ROOT/ai/build"
BRIDGE="$ROOT/ai/bridge"
cmake -S "$SRC" -B "$BUILD" \
  -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
  -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DGGML_NATIVE=ON -DGGML_METAL=OFF -DGGML_BLAS=OFF \
  -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
  -DLLAMA_BUILD_TOOLS=OFF -DLLAMA_BUILD_COMMON=OFF -DLLAMA_CURL=OFF
cmake --build "$BUILD" -j "$(nproc)" --target llama ggml
g++ -std=c++17 -O2 -fPIC -c "$BRIDGE/ub_ai_bridge.cpp" \
  -I"$SRC/include" -I"$SRC/ggml/include" -o "$BRIDGE/ub_ai_bridge.o"
ar rcs "$BRIDGE/libub_ai_bridge.a" "$BRIDGE/ub_ai_bridge.o"
TREE="$(cat "$SRC/CMakeLists.txt" "$SRC/include/llama.h" "$SRC/src/llama-model.cpp" | sha256sum | cut -d' ' -f1)"
COMMIT="$(git -C "$SRC" rev-parse HEAD 2>/dev/null || echo 'unknown (source snapshot, no .git)')"
cat > "$BRIDGE/ub_ai_build_info_linux.json" <<JSON
{
  "engine": "llama.cpp",
  "commit": "$COMMIT",
  "source_tree_sha256": "$TREE",
  "ggml_version": "0.19.0",
  "cmake_args": "-DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DGGML_NATIVE=ON -DGGML_METAL=OFF -DGGML_BLAS=OFF",
  "compiler": "$(g++ --version | head -1)",
  "backends": ["cpu(native)"],
  "target": "$(uname -m)-unknown-linux-gnu",
  "mem_metric": "RSS via /proc/self/statm",
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
JSON
echo "LINUX LLAMA BUILD OK"
