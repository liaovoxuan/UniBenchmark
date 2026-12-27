//! UBS-1.0 计分引擎（UniBenchmark Score System 1.0）。
//! 公式公开见 docs/UBP-1.0.md。全精度 f64 计算；参考基准冻结前不产出正式成绩。
use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{json, Value};

pub const PROTOCOL_ID: &str = "UBP-1.0";
pub const SCORE_SCHEMA_ID: &str = "UBS-1.0";
pub const REFERENCE_PROFILE_ID: &str = "UB-REF-M4-v1";
pub const ALGO_VERSION_V2: u32 = 2;

const PROFILE_JSON: &str = include_str!("../../assets/reference/UB-REF-M4-v1.json");

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct RefEntry {
    /// 参考值 = 参考设备有效测量的中位数（全精度）
    pub value: f64,
    pub unit: String,
    pub lower_better: bool,
    pub n: u32,
    pub mean: f64,
    pub std: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReferenceProfile {
    pub id: String,
    pub status: String, // provisional | frozen
    pub device: Value,
    pub tests: HashMap<String, RefEntry>,
    pub stability_ref_cv: Option<f64>,
}

impl ReferenceProfile {
    pub fn frozen(&self) -> bool { self.status == "frozen" }

    /// 单项计分。基准未冻结 / 无参考项 / 数值无效 → None（绝不记零分冒充）。
    pub fn score_test(&self, key: &str, value: f64) -> Option<f64> {
        if !self.frozen() { return None; }
        let e = self.tests.get(key)?;
        if !value.is_finite() || value <= 0.0 || e.value <= 0.0 { return None; }
        Some(if e.lower_better { 1000.0 * e.value / value } else { 1000.0 * value / e.value })
    }

    /// 稳定性: 1000 × (1 + Ref_CV) / (1 + CV)
    pub fn stability_score(&self, cv: f64) -> Option<f64> {
        if !self.frozen() { return None; }
        let ref_cv = self.stability_ref_cv?;
        if !cv.is_finite() || cv < 0.0 || ref_cv < 0.0 { return None; }
        Some(1000.0 * (1.0 + ref_cv) / (1.0 + cv))
    }
}

pub fn profile() -> &'static ReferenceProfile {
    static P: OnceLock<ReferenceProfile> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str(PROFILE_JSON).expect("reference profile JSON invalid"))
}

/// 模块权重表（测试 id, 权重）。顺序即报告顺序。
pub fn weights(module: &str) -> &'static [(&'static str, f64)] {
    match module {
        "cpu" => &[
            ("single_int", 1.0 / 6.0), ("multi_int", 1.0 / 6.0),
            ("single_fp32", 1.0 / 6.0), ("multi_fp32", 1.0 / 6.0),
            ("matrix", 1.0 / 6.0), ("compression", 1.0 / 6.0),
        ],
        "memory" => &[
            ("seq_read", 0.2), ("seq_write", 0.2), ("copy", 0.2),
            ("bandwidth", 0.2), ("latency_ram", 0.2),
        ],
        "storage" => &[
            ("seq_read", 0.25), ("seq_write", 0.25),
            ("rand_read_iops", 0.25), ("rand_write_iops", 0.25),
        ],
        "ai" => &[
            ("ttft", 0.2), ("prefill", 0.2), ("decode", 0.3),
            ("multiturn", 0.2), ("stability", 0.1),
        ],
        _ => &[],
    }
}

/// 加权几何平均: exp(Σ w·ln(s) / Σ w)。任一分项缺失/非正 → None（模块无效，不记零）。
pub fn weighted_geomean(items: &[(Option<f64>, f64)]) -> Option<f64> {
    let mut sum_w = 0.0;
    let mut sum_wln = 0.0;
    for (s, w) in items {
        let s = (*s)?;
        if !s.is_finite() || s <= 0.0 || *w <= 0.0 { return None; }
        sum_w += w;
        sum_wln += w * s.ln();
    }
    if sum_w <= 0.0 { return None; }
    Some((sum_wln / sum_w).exp())
}

/// UB Overall Score v1：四模块等权几何平均，全部有效才计算。
/// ai_cpu 必须是 CPU 后端 AI 模块分；加速后端分不得传入。
pub fn overall_v1(cpu: Option<f64>, memory: Option<f64>, storage: Option<f64>, ai_cpu: Option<f64>) -> Option<f64> {
    weighted_geomean(&[(cpu, 1.0), (memory, 1.0), (storage, 1.0), (ai_cpu, 1.0)])
}

/// 重复测量统计（中位数为正式值；保留 mean/std/min/max）
pub fn measure_stats(samples: &[f64]) -> Option<Value> {
    let valid: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    if valid.is_empty() { return None; }
    let mut sorted = valid.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = sorted.len();
    let median = if n % 2 == 1 { sorted[n / 2] } else { (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0 };
    let mean = valid.iter().sum::<f64>() / n as f64;
    let var = valid.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n as f64;
    Some(json!({
        "median": median, "mean": mean, "std": var.sqrt(),
        "min": sorted[0], "max": sorted[n - 1], "n": n,
        "samples": valid,
    }))
}

/// 计分依据快照（写入报告，可离线复核）
pub fn scoring_snapshot() -> Value {
    let p = profile();
    json!({
        "protocol_id": PROTOCOL_ID,
        "score_schema_id": SCORE_SCHEMA_ID,
        "reference_profile_id": p.id,
        "reference_status": p.status,
        "formula_higher": "score = 1000 * actual / reference",
        "formula_lower": "score = 1000 * reference / actual",
        "formula_stability": "score = 1000 * (1 + ref_cv) / (1 + cv)",
        "module_score": "exp(sum(w*ln(s)) / sum(w))",
        "overall_v1": "(cpu * memory * storage * ai_cpu)^0.25, all four required, AI CPU backend only",
        "weights": {
            "cpu": weights("cpu").iter().map(|(t, w)| json!({"test": t, "weight": w})).collect::<Vec<_>>(),
            "memory": weights("memory").iter().map(|(t, w)| json!({"test": t, "weight": w})).collect::<Vec<_>>(),
            "storage": weights("storage").iter().map(|(t, w)| json!({"test": t, "weight": w})).collect::<Vec<_>>(),
            "ai": weights("ai").iter().map(|(t, w)| json!({"test": t, "weight": w})).collect::<Vec<_>>(),
        },
        "references": p.tests,
        "stability_ref_cv": p.stability_ref_cv,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frozen_profile() -> ReferenceProfile {
        let mut tests = HashMap::new();
        tests.insert("cpu.single_int".into(), RefEntry {
            value: 500.0, unit: "Miter/s".into(), lower_better: false,
            n: 5, mean: 500.0, std: 1.0, min: 498.0, max: 502.0,
        });
        tests.insert("ai.ttft".into(), RefEntry {
            value: 10.0, unit: "ms".into(), lower_better: true,
            n: 5, mean: 10.0, std: 0.1, min: 9.8, max: 10.2,
        });
        ReferenceProfile {
            id: "TEST".into(), status: "frozen".into(), device: json!({}),
            tests, stability_ref_cv: Some(0.05),
        }
    }

    #[test]
    fn throughput_and_latency_formulas() {
        let p = frozen_profile();
        assert!((p.score_test("cpu.single_int", 500.0).unwrap() - 1000.0).abs() < 1e-12);
        assert!((p.score_test("cpu.single_int", 1000.0).unwrap() - 2000.0).abs() < 1e-12);
        assert!((p.score_test("ai.ttft", 10.0).unwrap() - 1000.0).abs() < 1e-12);
        assert!((p.score_test("ai.ttft", 5.0).unwrap() - 2000.0).abs() < 1e-12);
    }

    #[test]
    fn stability_formula() {
        let p = frozen_profile();
        // CV == Ref_CV → 1000
        assert!((p.stability_score(0.05).unwrap() - 1000.0).abs() < 1e-12);
        // CV = 0 → 1000 * 1.05
        assert!((p.stability_score(0.0).unwrap() - 1050.0).abs() < 1e-12);
        // CV = 0.105 → 1000*1.05/1.105
        assert!((p.stability_score(0.105).unwrap() - 1000.0 * 1.05 / 1.105).abs() < 1e-12);
    }

    #[test]
    fn provisional_profile_yields_no_scores() {
        let mut p = frozen_profile();
        p.status = "provisional".into();
        assert_eq!(p.score_test("cpu.single_int", 500.0), None);
        assert_eq!(p.stability_score(0.05), None);
    }

    #[test]
    fn unknown_or_invalid_is_none_not_zero() {
        let p = frozen_profile();
        assert_eq!(p.score_test("cpu.nonexistent", 1.0), None);
        assert_eq!(p.score_test("cpu.single_int", 0.0), None);
        assert_eq!(p.score_test("cpu.single_int", f64::NAN), None);
    }

    #[test]
    fn weighted_geomean_math() {
        // 等权 → 普通几何平均
        let g = weighted_geomean(&[(Some(100.0), 1.0), (Some(400.0), 1.0)]).unwrap();
        assert!((g - 200.0).abs() < 1e-9);
        // 加权: w=0.3/0.7 → 100^0.3 * 400^0.7
        let g = weighted_geomean(&[(Some(100.0), 0.3), (Some(400.0), 0.7)]).unwrap();
        let expect = (0.3 * 100f64.ln() + 0.7 * 400f64.ln()).exp();
        assert!((g - expect).abs() < 1e-9);
        // 缺失项 → None（不记零分）
        assert_eq!(weighted_geomean(&[(Some(100.0), 1.0), (None, 1.0)]), None);
        assert_eq!(weighted_geomean(&[(Some(0.0), 1.0)]), None);
    }

    #[test]
    fn overall_requires_all_four() {
        assert!(overall_v1(Some(1000.0), Some(1000.0), Some(1000.0), Some(1000.0)).is_some());
        assert_eq!(overall_v1(Some(1000.0), Some(1000.0), Some(1000.0), None), None);
        let g = overall_v1(Some(16.0), Some(81.0), Some(1.0), Some(1.0)).unwrap();
        assert!((g - (16f64 * 81.0).powf(0.25)).abs() < 1e-9);
    }

    #[test]
    fn weights_sum_to_one() {
        for m in ["cpu", "memory", "storage", "ai"] {
            let s: f64 = weights(m).iter().map(|(_, w)| w).sum();
            assert!((s - 1.0).abs() < 1e-12, "{m} weights sum {s}");
        }
    }

    #[test]
    fn stats_median_and_dispersion() {
        let s = measure_stats(&[3.0, 1.0, 2.0, 100.0, 2.5]).unwrap();
        assert_eq!(s["median"].as_f64(), Some(2.5));
        assert_eq!(s["n"].as_u64(), Some(5));
        assert_eq!(s["min"].as_f64(), Some(1.0));
        assert_eq!(s["max"].as_f64(), Some(100.0));
        // 异常值不得被删除
        assert_eq!(s["samples"].as_array().unwrap().len(), 5);
        let mean = s["mean"].as_f64().unwrap();
        assert!((mean - 21.7).abs() < 1e-9);
        assert!(s["std"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn embedded_profile_parses() {
        let p = profile();
        assert_eq!(p.id, REFERENCE_PROFILE_ID);
        // 冻结状态下参考项必须齐全
        if p.frozen() {
            for m in ["cpu", "memory", "storage", "ai"] {
                for (t, _) in weights(m) {
                    if m == "ai" && *t == "stability" { continue; } // stability 用 stability_ref_cv
                    assert!(p.tests.contains_key(&format!("{m}.{t}")), "missing ref {m}.{t}");
                }
            }
            assert!(p.stability_ref_cv.is_some());
        }
    }
}