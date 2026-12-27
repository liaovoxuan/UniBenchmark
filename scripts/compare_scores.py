#!/usr/bin/env python3
"""生成 Legacy(0.1/UBS-legacy) 与 UBP-1.0/UBS-1.0 新旧评分对比报告。
用法: python3 scripts/compare_scores.py"""
import json
from pathlib import Path

R = Path(__file__).resolve().parents[1]
legacy = json.load(open(f"{R}/reports/m4_app_run1.json"))
new = json.load(open(f"{R}/reports/ubp1_official_m4_cpu.json"))
metal = json.load(open(f"{R}/reports/ubp1_official_m4_metal.json"))

lm = {m["id"]: m for m in legacy["modules"]}
nm = {m["id"]: m for m in new["modules"]}

lines = []
lines.append("# 新旧评分对比报告（Legacy 0.1 vs UBP-1.0 / UBS-1.0）\n")
lines.append("设备：Apple MacBook Air M4 ｜ 日期：2026-12-27\n")
lines.append("**两套成绩均为真实测量，评分体系不同，数值不可直接互比。**")
lines.append("Legacy 成绩保留原样（score_schema: legacy-0.1, algo v1），未被重算或覆盖。\n")
lines.append("## 总览\n")
lines.append("| 体系 | 综合分 | 公式 | AI 后端 |")
lines.append("|---|---|---|---|")
lines.append(f"| Legacy 0.1 | {legacy['scores']['total']:.1f} | 已运行模块等权几何平均；参考常数为公开标度常数 | CPU |")
lines.append(f"| UBS-1.0 Overall v1 | {new['scores']['overall_v1']:.1f} | (CPU×Mem×Storage×AI_CPU)^0.25，四模块必须全部有效；参考值=M4 实测中位数（冻结） | CPU |")
ma = metal["scores"]["modules"].get("ai_accel_metal")
lines.append(f"| UBS-1.0 AI-Metal（独立计分） | {ma:.1f} | 不参与 Overall v1 | Metal |")
lines.append("")
lines.append("## 模块分对比\n")
lines.append("| 模块 | Legacy | UBS-1.0 | 差异原因 |")
lines.append("|---|---|---|---|")
reasons = {
    "cpu": "浮点 FP64→FP32；参考常数→M4 实测基准；5 次独立测量中位数",
    "memory": "工作集 256→512MiB；Cache 项移出计分（单独记录）；5 项各 20% 加权",
    "storage": "持久化随机写拆出为 Durable Write（不计分）；普通随机写计分；4 项各 25%；3 次测量",
    "ai": "新增 Prefill 20% 项；多轮改固定回放；稳定性公式改 1000×(1+RefCV)/(1+CV)；5 次测量",
}
for k in ["cpu", "memory", "storage", "ai"]:
    lines.append(f"| {k} | {lm[k]['score']:.1f} | {nm[k]['score']:.1f} | {reasons[k]} |")
lines.append("")
lines.append("## 关键单项对比（测量值）\n")
lines.append("| 指标 | Legacy | UBP-1.0 | 说明 |")
lines.append("|---|---|---|---|")
def lt(m, t): return next(x for x in lm[m]["tests"] if x["id"] == t)["value"]
def nt(m, t): return next(x for x in nm[m]["tests"] if x["id"] == t)["value"]
lines.append(f"| CPU 单核浮点 | {lt('cpu','single_float'):.2f} GFLOPS (FP64) | {nt('cpu','single_fp32'):.2f} GFLOPS (FP32) | 精度与算法版本不同 |")
lines.append(f"| RAM 顺序读 | {lt('memory','seq_read_ram'):.2f} GB/s (256MiB) | {nt('memory','seq_read'):.2f} GB/s (512MiB) | 工作集不同 |")
lines.append(f"| 随机写 IOPS | {lt('storage','rand_write_iops'):.1f} (逐次 F_FULLFSYNC) | {nt('storage','rand_write_iops'):.1f} (普通+末尾sync) | I/O 语义拆分；Durable={nt('storage','durable_write_iops'):.1f} IOPS 独立记录 |")
lines.append(f"| AI Decode | {lt('ai','generation'):.1f} tok/s (3次中位) | {nt('ai','decode'):.1f} tok/s (5次中位) | 重复测量次数提升 |")
lines.append(f"| AI 多轮 | {lt('ai','multiturn'):.1f} tok/s (生成追加) | {nt('ai','multiturn'):.1f} tok/s (固定回放) | 上下文确定性保证 |")
lines.append("")
lines.append("## 兼容性结论\n")
lines.append("- Legacy 与 UBS-1.0 成绩**不在同一排行榜组**（protocol/score_schema/algo/参考基准均不同）。")
lines.append("- UBS-1.0 内部：CPU 与 Metal 后端分组独立；Storage cache_mode、模型 SHA-256、量化、工作负载配置一致才可同组。")
lines.append("- 参考基准 UB-REF-M4-v1 已冻结（SHA-256 见 manifest），M4 正式成绩围绕 1000 波动属正常测量噪声。")
lines.append("- 历史 run #1（1565.5）原样保留于 SQLite 与 reports/，标记 legacy-0.1。")

out = f"{R}/reports/SCORE_COMPARISON.md"
open(out, "w").write("\n".join(lines) + "\n")
print("written", out)