#!/bin/bash
# UniBenchmark Linux 构建（GTK4 原生 + Rust Core）
# 依赖: gcc, pkg-config, libgtk-4-dev (Ubuntu/Debian: apt install libgtk-4-dev;
#       Fedora: dnf install gtk4-devel), Rust, cmake (AI)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT/core"
if [ "${SKIP_AI:-0}" = "1" ]; then
  cargo build --release
else
  [ -f "$ROOT/ai/bridge/libub_ai_bridge.a" ] || "$ROOT/ai/scripts/build_llama_linux.sh"
  cargo build --release --features ai
fi
cd "$ROOT/app/linux"
gcc main.c -o ub_linux -O2 $(pkg-config --cflags --libs gtk4) \
  -I"$ROOT/core/include" -L"$ROOT/core/target/release" -lub_core \
  -Wl,-rpath,'$ORIGIN' -Wl,-rpath,"$ROOT/core/target/release"
cp "$ROOT/core/target/release/libub_core.so" . 2>/dev/null || true
mkdir -p Assets
cp "$ROOT/assets/models/localai-pro-birthday-q4_k_m.gguf" Assets/ 2>/dev/null || true
echo "BUILD OK: $ROOT/app/linux/ub_linux"
echo "运行: ./ub_linux   (AI 模型: Assets/ 或 UB_MODEL 环境变量)"