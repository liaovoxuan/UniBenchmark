# UniBenchmark Benchmark Protocol 1.0（UBP-1.0）正式规范

评分体系：UniBenchmark Score System 1.0（UBS-1.0）
参考基准：UB-REF-M4-v1 ｜ 算法版本：2 ｜ 适用：macOS / Windows / Linux / Android / iOS / HarmonyOS

## 1. 最高原则

1. 所有平台使用统一测试定义（算法语义、数据规模、验证规则一致）。
2. 所有成绩来自真实计算；禁止模拟、随机生成或固定假数据。
3. 原始数据完整保存（全部重复测量、逐次样本）。
4. 不同模型、量化、推理后端、测试配置不得混合排名。
5. 缺失模块标记 **Unsupported**，不记零分。
6. 评分公式任何变化必须升级 score_schema 版本；历史成绩不得静默重算或覆盖。
7. 计分使用完整精度（f64），显示层才允许取整（一位小数）。

## 2. 版本标识（每份报告必含）

- `protocol_id: "UBP-1.0"`
- `score_schema_id: "UBS-1.0"`
- `reference_profile_id: "UB-REF-M4-v1"`
- `algo_version: 2`
- 0.1 旧成绩标记 `score_schema_id: "legacy-0.1"`（algo v1），原样保留。

## 3. UBS-1.0 计分公式

参考分数 1000。每个指标有 Reference Value（来自冻结的参考基准）。

- 越大越好：`Score = 1000 × Actual / Reference`
- 越小越好：`Score = 1000 × Reference / Actual`
- 稳定性：`Score = 1000 × (1 + Reference_CV) / (1 + Actual_CV)`，CV = σ/μ
- 模块分（加权几何平均）：`ModuleScore = exp(Σ wᵢ·ln(scoreᵢ) / Σ wᵢ)`

权重：

| 模块 | 测试与权重 |
|---|---|
| CPU | single_int / multi_int / single_fp32 / multi_fp32 / matrix / compression 各 1/6 |
| Memory | seq_read / seq_write / copy / bandwidth / latency_ram 各 20%（Cache 档单独记录，不计分） |
| Storage | seq_read / seq_write / rand_read_iops / rand_write_iops 各 25%（Durable Write 独立记录，不计分） |
| AI | ttft 20% / prefill 20% / decode 30% / multiturn 20% / stability 10% |

模块内任一计分项缺失或无效 → 模块无效（不记零分，Overall 不可计算）。

## 4. UB Overall Score v1

`Overall = (CPU × Memory × Storage × AI_CPU)^0.25`

- 四模块必须全部完成有效测试，且 AI 为 **CPU 后端**。
- AI Metal / Vulkan / DirectX 等加速后端独立计分（`ai_accel`），不参与 Overall v1。
- GPU 暂不入 v1 综合分；未来加入须建立新 Overall 版本，不覆盖旧成绩。

## 5. 参考设备与基准（UB-REF-M4-v1）

- 首个参考设备：Apple MacBook Air M4（10 核 CPU / 10 核 GPU / 16GiB / macOS）。
- 每项基准 = 至少 5 次有效测量的中位数（Storage ≥3 次）。
- 禁止用取整后的显示成绩建立基准；必须用全精度原始测量。
- 基准 JSON + SHA-256 Manifest 保存于 `assets/reference/`，发布后**冻结**。
- 参考基准未冻结前，v2 运行只产出原始测量（scores=null），不产出正式成绩。

## 6. CPU 规范

- 单线程 + 全逻辑处理器并行；固定输入、固定算法语义。
- 浮点 **FP32**（点积 1024 元素×4 累加器；矩阵 256×256）。
- 整数：xorshift64+乘法混合依赖链（与 0.1 语义一致）。
- 压缩：deflate L6，8MiB 确定性语料，往返校验。
- 结果校验：点积/矩阵与独立标量实现对照；压缩往返一致。
- 记录：线程数、实际运行时间、SIMD 路径（NEON/AVX 可用性检测结果）。
- 平台原生优化允许，不得改变语义与计算量。

## 7. Memory 规范

- 桌面标准档：**512MiB** 固定工作集（顺序读/写/复制、随机延迟追逐均用 512MiB；
  多线程带宽 = 4 线程 × 128MiB 独立缓冲）。
- 移动设备使用独立测试档（未来定义，独立 profile，不混排）。
- Cache 档（4MiB 顺序 + 1MiB 延迟）单独记录于 `extra.cache_tier`，不与 RAM 混合计分。
- 随机延迟：Sattolo 单循环指针追逐，64B 步长，破坏预取。

## 8. Storage 规范

- 顺序块 1MiB；随机块 4KiB；**QD1**；临时文件 256MiB，测试后必删。
- 有效测量 ≥3 次；单次测量总写入 ≤1GiB（本协议实际 ≈262MiB/次）。
- 优先 Direct/No-cache I/O（macOS F_NOCACHE），显式记录 `cache_mode`。
- 普通随机写：no-cache、末尾一次持久化；**Durable Write Benchmark**（逐次 F_FULLFSYNC）
  独立命名记录，不计入模块分、不与普通随机写 IOPS 混合。

## 9. AI 规范

- 统一模型：LocalAI 自有模型；当前 28M 模型标记 **Micro-Model 测试档**，
  其结果不得解释为大型模型推理能力。
- 必录：模型名称、SHA-256、Tokenizer、量化格式、llama.cpp 版本、Commit ID（快照则记源码树哈希）、
  编译参数、后端、精度、Prompt/Output Token 数。
- 场景：Single-turn / Multi-turn / Long-context / Sustained（60s）。
- **Multi-turn 正式榜 = 固定对话回放**：10 轮，前序上下文为协议固定的对话记录
  （固定用户输入+固定助手回复），所有设备处理完全相同的上下文；
  真实生成追加模式保留为诊断测试（`multi_diagnostic`，不计分）。
- 测量：TTFT / Prefill TPS / Decode TPS / 多轮总耗时 / 多轮平均 TPS / 稳定性 CV。
- 计分项来源（公开固定）：ttft、decode = single 场景 5 次中位数；
  prefill = longctx 全部档位测量合并中位数；multiturn = 回放 10 轮平均 Decode；
  stability = sustained 60s Decode TPS 的 CV。
- 采样 greedy、固定目标 token（忽略 EOS）、每场景 16-token 预热丢弃。
- CPU / Metal / Vulkan / DirectX 后端独立排名。

## 10. 重复测量与统计

- CPU / Memory / AI：≥5 次独立有效测量；Storage：≥3 次。
- 正式值 = 中位数；同时保存 mean / std / min / max 与全部原始样本。
- 不得无理由删除异常值；已知环境干扰必须记录并说明是否重测。

## 11. 排行榜兼容组

仅当以下全部一致才可同组排名：protocol_id、score_schema_id、algo_version、
AI 模型 SHA-256、量化格式、AI 后端类别、Storage cache_mode、工作负载配置。
跨平台允许不同原生实现，但语义必须一致并记录实现差异。

## 12. 版本管理

任何算法、输入数据、权重、公式的重大变化 → 新版本号；历史成绩保留原版本标记，
不得静默重算。参考基准冻结后不可修改；更换参考设备须新 profile id。