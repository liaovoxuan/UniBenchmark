# UniBenchmark Linux（GTK4 原生）

图标：安装桌面入口时，将 `com.localai.unibenchmark.desktop` 放入应用目录，将 `icons/com.localai.unibenchmark.png` 放入 hicolor/256x256/apps 图标目录，并确保 ub_linux 位于 PATH（或修改 Exec）。

## 技术栈
- GTK4 原生 C 界面（GtkApplication / GtkStack / GtkStackSidebar，7 页面）
- Rust Core（`libub_core.so`，C ABI v1，直接链接）
- SQLite 离线历史（核心内置，XDG 数据目录）
- AI：统一 LocalAI 模型 + llama.cpp CPU（原生编译，PIC）

## 构建
依赖：gcc、pkg-config、GTK4 开发包、Rust、cmake。
```bash
# Ubuntu/Debian: sudo apt install libgtk-4-dev build-essential pkg-config cmake
# Fedora:        sudo dnf install gtk4-devel gcc pkgconf-pkg-config cmake
ai/scripts/build_llama_linux.sh        # llama.cpp CPU + PIC + 桥接
app/linux/build_linux.sh               # 核心 + GTK4 应用
cd app/linux && ./ub_linux
```
AI 模型：`Assets/` 目录或 `UB_MODEL` 环境变量。仅 CPU/内存/存储：`SKIP_AI=1 app/linux/build_linux.sh`。

## 发行版兼容
- 核心跑分不依赖任何发行版专属接口（纯 POSIX + 标准 C ABI）。
- 设备识别：/proc/cpuinfo、/proc/meminfo、/etc/os-release（通用）。
- 存储：O_DIRECT（ext4/xfs 等支持时）；tmpfs 等不支持时自动回退 buffered 并如实记录 cache_mode。
- GUI：GTK4 ≥ 4.6（Ubuntu 22.04 实测）；使用 4.6 兼容 API（GtkFileChooserNative，非 4.10 GtkFileDialog）。
- 已在 Ubuntu 22.04 实测；Debian/Fedora 通过标准 GTK4/pkg-config 构建路径支持（未逐发行版实测）。

## 验证状态
- ✅ 核心 .so 原生编译（x86_64，含 AI）
- ✅ FFI 全量冒烟 PASS、取消冒烟 PASS（原生 Linux）
- ✅ AI CPU 推理 PASS（EPYC 9Y24 云 VM，TTFT 4.72ms，1346.5 tok/s）
- ✅ UBP-1.0 全模块 + UBS-1.0 正式计分 PASS（Overall v1 = 689.0，虚拟机环境）
- ✅ GTK4 应用编译运行，Xvfb 截图验证首页/跑分页渲染
- ⚠️ Xvfb 无真实输入会话，GUI 交互自动化受限（引擎闭环经 FFI 验证）
- 详见 docs/LINUX_VERIFICATION.md