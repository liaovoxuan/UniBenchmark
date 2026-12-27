# 新旧评分对比报告（Legacy 0.1 vs UBP-1.0 / UBS-1.0）

设备：Apple MacBook Air M4 ｜ 日期：2026-12-27

**两套成绩均为真实测量，评分体系不同，数值不可直接互比。**
Legacy 成绩保留原样（score_schema: legacy-0.1, algo v1），未被重算或覆盖。

## 总览

| 体系 | 综合分 | 公式 | AI 后端 |
|---|---|---|---|
| Legacy 0.1 | 1565.5 | 已运行模块等权几何平均；参考常数为公开标度常数 | CPU |
| UBS-1.0 Overall v1 | 1000.7 | (CPU×Mem×Storage×AI_CPU)^0.25，四模块必须全部有效；参考值=M4 实测中位数（冻结） | CPU |
| UBS-1.0 AI-Metal（独立计分） | 528.9 | 不参与 Overall v1 | Metal |

## 模块分对比

| 模块 | Legacy | UBS-1.0 | 差异原因 |
|---|---|---|---|
| cpu | 619.1 | 1001.9 | 浮点 FP64→FP32；参考常数→M4 实测基准；5 次独立测量中位数 |
| memory | 1056.3 | 993.8 | 工作集 256→512MiB；Cache 项移出计分（单独记录）；5 项各 20% 加权 |
| storage | 561.5 | 1016.3 | 持久化随机写拆出为 Durable Write（不计分）；普通随机写计分；4 项各 25%；3 次测量 |
| ai | 16359.9 | 991.0 | 新增 Prefill 20% 项；多轮改固定回放；稳定性公式改 1000×(1+RefCV)/(1+CV)；5 次测量 |

## 关键单项对比（测量值）

| 指标 | Legacy | UBP-1.0 | 说明 |
|---|---|---|---|
| CPU 单核浮点 | 7.65 GFLOPS (FP64) | 10.81 GFLOPS (FP32) | 精度与算法版本不同 |
| RAM 顺序读 | 57.86 GB/s (256MiB) | 66.32 GB/s (512MiB) | 工作集不同 |
| 随机写 IOPS | 249.3 (逐次 F_FULLFSYNC) | 9755.9 (普通+末尾sync) | I/O 语义拆分；Durable=248.9 IOPS 独立记录 |
| AI Decode | 1842.1 tok/s (3次中位) | 2050.7 tok/s (5次中位) | 重复测量次数提升 |
| AI 多轮 | 1545.3 tok/s (生成追加) | 1911.2 tok/s (固定回放) | 上下文确定性保证 |

## 兼容性结论

- Legacy 与 UBS-1.0 成绩**不在同一排行榜组**（protocol/score_schema/algo/参考基准均不同）。
- UBS-1.0 内部：CPU 与 Metal 后端分组独立；Storage cache_mode、模型 SHA-256、量化、工作负载配置一致才可同组。
- 参考基准 UB-REF-M4-v1 已冻结（SHA-256 见 manifest），M4 正式成绩围绕 1000 波动属正常测量噪声。
- 历史 run #1（1565.5）原样保留于 SQLite 与 reports/，标记 legacy-0.1。
