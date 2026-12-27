# Universal Benchmark 0.1 — 测试报告

日期：2026-12-27 ｜ 设备：MacBook Air M4（10 核 CPU：4P+6E，10 核 GPU，16 GiB 统一内存）
系统：macOS 27.3（26C60）｜ 进程架构：arm64 ｜ 运行环境：物理机

## 一、单元测试

`cargo test --release --features ai`：**34 通过 / 0 失败**（明细见 `reports/unit_tests.txt`）。

覆盖：计分公式（吞吐/延迟/几何平均/AI 五项）、取消令牌、进度折算、请求参数验证、
SQLite 往返、报告渲染与导出、插件契约校验、CPU 内核确定性与正确性（点积/矩阵乘/压缩往返）、
内存追逐单循环覆盖性、存储百分位/临时文件清理/16MiB 真实 IO 冒烟、
AI 构建信息解析/SHA-256 标准向量/指标序列化、硬件识别实机断言。

## 二、FFI 集成冒烟（C 语言直接调用 ABI）

- 全量 CPU+内存+存储：**PASS**（事件回调、结果、历史、JSON/HTML 导出、参数验证、Busy/Unsupported/NotFound 错误码全部断言通过）
- 取消路径：**PASS**（0.3s 后取消，状态 cancelled，已完成结果保留）

## 三、M4 实机正式跑分（通过 SwiftUI 应用 UI 启动，run #1，86s）

原始数据：`reports/m4_app_run1.json` / `reports/m4_app_run1.html`（含全部原始测量）。

**总分 1565.5**（模块几何平均）

| 模块 | 得分 | 关键实测值 |
|---|---|---|
| CPU | 619.1 | 单核整数 654.6 Miter/s；多核整数 3933.5 Miter/s；单核 FP64 7.65 GFLOPS；多核 39.9 GFLOPS；矩阵 16.1 GFLOPS；压缩 40.1 MB/s |
| 内存 | 1056.3 | Cache 读 110.6 GB/s；RAM 读 57.9 GB/s / 写 68.3 GB/s / 复制 40.7 GB/s；4 线程带宽 76.0 GB/s；Cache 延迟 6.26 ns；RAM 延迟 92.1 ns |
| 存储 | 561.5 | 顺序读 2451 MB/s / 写 1657 MB/s；随机读 15435 IOPS（p50 62.3 µs）；随机写（逐次 F_FULLFSYNC）249 IOPS |
| AI（CPU） | 16359.9 | TTFT 6.73 ms；Decode 1842 tok/s；多轮平均 1545 tok/s；持续 60s CV 0.048 |

AI 五项独立子分：Latency 74317 ｜ Generation 36843 ｜ Multi-turn 38632 ｜ Stability 677 ｜ Overall 16360。
（AI 分数偏高是 28M 极小模型相对公开参考常数的自然结果，公式见 docs/SCORING.md。）

### AI Metal 后端（CLI 冒烟，20s sustained，reports/m4_ai_metal_smoke.json）

| 指标 | CPU | Metal |
|---|---|---|
| Single TTFT | 7.0 ms | 6.4 ms |
| Single Decode | 1505 tok/s | 321 tok/s |
| Multi 平均 Decode | 1475 tok/s | 973 tok/s |
| Longctx Prefill（795 tok） | 9920 tok/s | **72129 tok/s** |
| Sustained CV | 0.113 | 0.407 |

结论：28M 小模型逐 token 解码受 GPU 提交开销主导，CPU 更快；大批量预填充 Metal 优势约 7×。
两后端成绩分开记录，不混合排名。多轮上下文增长 68→646 token，符合 10 轮累积预期。

### AI 引擎与模型记录（写入每份报告）

- 模型：LocalAI-Pro-Birthday-28M（qwen3 架构，10 层，训练上下文 1024）
  SHA-256 `f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c`（与官方 checksums 一致）
- 引擎：llama.cpp master 源码快照（无 .git，commit 标记 unknown，
  源码树 SHA-256 `41f922ebea0acb42…` 用于复现），ggml 0.19.0
- 编译：Apple clang 21，Release，GGML_NATIVE/METAL(嵌入 metallib)/BLAS(Accelerate)，静态链接
- 协议：模型自带 chat template（phi3 渲染）、greedy、固定目标 token（忽略 EOS）、
  每场景 16-token 预热丢弃、single×3 取中位数

### 正确性交叉验证

独立参考程序（tests/ref_infer.cpp，按官方 API 示例独立实现）与桥接层在相同协议下
输出一致；模型在 greedy/固定种子采样下均产生退化文本，经 f16 原版对照确认为
**28M 模型自身能力特性**，非引擎缺陷（详见 KNOWN_ISSUES）。性能测量不受影响：
每 token 计算图与 token 内容无关。

## 四、取消与异常

- 所有模块支持取消（≤100ms 粒度；AI 在 token 边界），取消后已完成结果保留、临时文件必删。
- 单模块失败不中断其余模块，错误与警告写入报告。
- 温度/功耗/频率：macOS 需 root 的 powermetrics，v0.1 标记 Unknown 并记录警告。