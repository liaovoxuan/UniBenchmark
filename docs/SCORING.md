# Universal Benchmark 计分规则（公开）

版本：算法 v1 ｜ 适用：UB 0.1

## 1. 基本公式

- **吞吐类指标**（越大越好）：`score = 1000 × value / REF`
- **延迟类指标**（越小越好）：`score = 1000 × REF / value`
- **稳定性**：`score = 1000 / (1 + 10 × CV)`，CV 为持续负载下 Decode TPS 的变异系数（σ/μ）
- **模块分** = 该模块全部测试分的**几何平均**
- **总分** = 各模块分的**几何平均**（缺席模块不参与）

REF 是公开的固定标度常数（1000 分 ≈ 参考水平），**不是任何机器的实测数据**，
不随版本 secretly 调整；调整必须递增算法版本并使旧成绩不可比。

## 2. 参考常数表

| 模块 | 测试 | 指标 | REF | 方向 |
|---|---|---|---|---|
| CPU | single_int | M iter/s（xorshift+乘法混合迭代） | 500 | 高好 |
| CPU | multi_int | M iter/s（全核聚合） | 3000 | 高好 |
| CPU | single_float | GFLOPS（f64 点积） | 20 | 高好 |
| CPU | multi_float | GFLOPS（全核聚合） | 100 | 高好 |
| CPU | matrix | GFLOPS（256×256 f64 乘法） | 30 | 高好 |
| CPU | compression | MB/s（deflate L6，8MiB 确定性语料） | 100 | 高好 |
| 内存 | seq_read_cache / seq_write_cache / copy_cache | GB/s（4MiB 缓冲） | 100/60/60 | 高好 |
| 内存 | seq_read_ram / seq_write_ram / copy_ram | GB/s（256MiB 缓冲） | 60/40/40 | 高好 |
| 内存 | bandwidth | GB/s（4 线程×128MiB 聚合流式读） | 100 | 高好 |
| 内存 | latency_cache / latency_ram | ns（指针追逐，1MiB/64MiB） | 5/100 | 低好 |
| 存储 | seq_read / seq_write | MB/s（F_NOCACHE，含持久化） | 3000/2500 | 高好 |
| 存储 | rand_read_iops | IOPS（4KiB×4096） | 30000 | 高好 |
| 存储 | rand_write_iops | IOPS（4KiB×1024，逐次 F_FULLFSYNC） | 2000 | 高好 |
| 存储 | rand_read_lat | µs（随机读 p50） | 100 | 低好 |
| AI | latency | ms（single 场景 TTFT 中位数） | 500 | 低好 |
| AI | generation | tok/s（single 场景 Decode 中位数） | 50 | 高好 |
| AI | multiturn | tok/s（10 轮对话平均 Decode） | 40 | 高好 |
| AI | stability | CV（sustained Decode TPS） | 公式见上 | 低好 |

AI Overall = latency / generation / multiturn / stability 四项几何平均。

## 3. 测量协议

- CPU/内存：固定工作量分块重复执行 ≥1s（内存 ≥0.7s），取各块速率**中位数**；全部原始分块速率保留。
- 存储：受控临时文件（默认 256MiB + 4MiB 随机写），macOS 用 F_NOCACHE 绕页缓存、F_FULLFSYNC 真实落盘；测试后必删文件。
- AI：统一 LocalAI-Pro-Birthday-28M Q4_K_M 模型（SHA-256 强校验）、优化版 llama.cpp、
  greedy 采样、固定目标 token 数（忽略 EOS）、每场景 1 次 16-token 预热丢弃、
  single 3 次取中位数、multi 10 轮保留上下文、longctx 档位 256/512/768（受模型 1024 训练上下文约束）、
  sustained 默认 60s。CPU 与 Metal 后端成绩**分开记录，不混合排名**。
- 完整公式与常数同时写入每份报告的 `scores.scoring` 字段，可离线复核。

## 4. 可比性声明

- 不同 `algo_version` 的成绩不可直接对比。
- 虚拟机 / Rosetta 转译环境会被标记在设备信息中，对比时须注意。
- AI 成绩依赖模型文件、llama.cpp 构建（commit/参数记录于报告）与后端，三者任一不同即不可直接对比。