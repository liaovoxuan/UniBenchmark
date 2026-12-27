#!/usr/bin/env python3
"""从 UBP-1.0 采集运行构建 M4 参考基准（UB-REF-M4-v1）并生成 SHA-256 Manifest。
用法: python3 scripts/build_reference.py reports/ubp1_reference_acquire.json
规则：参考值 = 各测试有效测量的中位数（全精度，来自 raw.stats.median）；
CPU/Memory/AI n≥5、Storage n≥3 校验；禁止使用取整显示值。"""
import json, hashlib, sys, datetime

SRC = sys.argv[1] if len(sys.argv) > 1 else "reports/ubp1_reference_acquire.json"
OUT = "assets/reference/UB-REF-M4-v1.json"
MANIFEST = "assets/reference/UB-REF-M4-v1.manifest.json"

# (module, test, lower_better, min_n)
SPEC = [
    ("cpu", "single_int", False, 5), ("cpu", "multi_int", False, 5),
    ("cpu", "single_fp32", False, 5), ("cpu", "multi_fp32", False, 5),
    ("cpu", "matrix", False, 5), ("cpu", "compression", False, 5),
    ("memory", "seq_read", False, 5), ("memory", "seq_write", False, 5),
    ("memory", "copy", False, 5), ("memory", "bandwidth", False, 5),
    ("memory", "latency_ram", True, 5),
    ("storage", "seq_read", False, 3), ("storage", "seq_write", False, 3),
    ("storage", "rand_read_iops", False, 3), ("storage", "rand_write_iops", False, 3),
    ("ai", "ttft", True, 5), ("ai", "prefill", False, 5),
    ("ai", "decode", False, 5), ("ai", "multiturn", False, 5),
]

d = json.load(open(SRC))
assert d["protocol_id"] == "UBP-1.0" and d["status"] == "completed", "acquisition run invalid"
assert d["request"]["ai"]["backend"] == "cpu", "reference AI must be CPU backend"
mods = {m["id"]: m for m in d["modules"]}

tests = {}
import statistics
for mod, tid, lower, min_n in SPEC:
    t = next(t for t in mods[mod]["tests"] if t["id"] == tid)
    if mod == "ai":
        # AI 组件值已是全精度中位数；从原始样本重建统计
        raw = t["raw"]
        if tid == "ttft":
            samples = [r["ttft_ms"] for r in raw["runs"]]
        elif tid == "decode":
            samples = raw["stats"]["samples"]
        elif tid == "prefill":
            samples = [r["prefill_tps"] for tier in raw["tiers"] for r in tier["runs"]]
        elif tid == "multiturn":
            samples = [r["avg_decode_tps"] for r in raw["replays"]]
        assert len(samples) >= min_n, f"ai.{tid}: n={len(samples)} < {min_n}"
        stats = {
            "median": statistics.median(samples), "n": len(samples),
            "mean": statistics.mean(samples),
            "std": statistics.pstdev(samples),
            "min": min(samples), "max": max(samples),
        }
        # 组件值必须与样本中位数一致（全精度核验）
        assert abs(stats["median"] - t["value"]) < 1e-9, f"ai.{tid} value mismatch"
    else:
        stats = t["raw"]["stats"]
        assert stats["n"] >= min_n, f"{mod}.{tid}: n={stats['n']} < {min_n}"
    # 参考值取全精度中位数（raw.stats.median），绝不使用显示取整值
    tests[f"{mod}.{tid}"] = {
        "value": stats["median"], "unit": t["unit"], "lower_better": lower,
        "n": stats["n"], "mean": stats["mean"], "std": stats["std"],
        "min": stats["min"], "max": stats["max"],
    }

stab = next(t for t in mods["ai"]["tests"] if t["id"] == "stability")
ref_cv = stab["value"]

profile = {
    "id": "UB-REF-M4-v1",
    "status": "frozen",
    "protocol_id": "UBP-1.0",
    "score_schema_id": "UBS-1.0",
    "device": d["device"],
    "acquired_at": d["finished_at"],
    "source_run": SRC,
    "source_run_sha256": hashlib.sha256(open(SRC, "rb").read()).hexdigest(),
    "tests": tests,
    "stability_ref_cv": ref_cv,
    "note": "参考值=参考设备有效测量中位数（全精度）。发布后冻结，不得修改。",
}
data = json.dumps(profile, ensure_ascii=False, indent=2) + "\n"
open(OUT, "w").write(data)
sha = hashlib.sha256(data.encode()).hexdigest()
manifest = {
    "reference_profile_id": "UB-REF-M4-v1",
    "file": "UB-REF-M4-v1.json",
    "sha256": sha,
    "frozen_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "acquisition_source": SRC,
    "acquisition_sha256": profile["source_run_sha256"],
}
open(MANIFEST, "w").write(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n")
print(f"FROZEN {OUT}\nSHA-256: {sha}")
for k, v in tests.items():
    print(f"  {k:26s} ref={v['value']:.6g} {v['unit']:8s} n={v['n']}")
print(f"  stability_ref_cv = {ref_cv:.6f}")