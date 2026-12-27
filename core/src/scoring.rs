//! 计分引擎 — 全部公式公开（docs/SCORING.md）。
//!
//! 吞吐类指标: score = 1000 * value / REF
//! 延迟类指标: score = 1000 * REF / value
//! 模块分 = 各测试分的几何平均；总分 = 各模块分的几何平均。
//! REF 为公开的固定标度常数（1000 分 ≈ 参考水平），不是任何机器的实测数据。

use serde_json::{json, Value};

/// (module, test) -> (参考常数, 是否越低越好)
pub fn reference(module: &str, test: &str) -> Option<(f64, bool)> {
    let r = match (module, test) {
        // CPU
        ("cpu", "single_int") => (500.0, false),      // M iter/s
        ("cpu", "multi_int") => (3000.0, false),      // M iter/s
        ("cpu", "single_float") => (20.0, false),     // GFLOPS
        ("cpu", "multi_float") => (100.0, false),     // GFLOPS
        ("cpu", "matrix") => (30.0, false),           // GFLOPS
        ("cpu", "compression") => (100.0, false),     // MB/s (deflate L6)
        // Memory
        ("memory", "seq_read_cache") => (100.0, false),  // GB/s
        ("memory", "seq_write_cache") => (60.0, false),
        ("memory", "copy_cache") => (60.0, false),
        ("memory", "seq_read_ram") => (60.0, false),
        ("memory", "seq_write_ram") => (40.0, false),
        ("memory", "copy_ram") => (40.0, false),
        ("memory", "bandwidth") => (100.0, false),       // 多线程聚合 GB/s
        ("memory", "latency_cache") => (5.0, true),      // ns
        ("memory", "latency_ram") => (100.0, true),      // ns
        // Storage
        ("storage", "seq_read") => (3000.0, false),      // MB/s
        ("storage", "seq_write") => (2500.0, false),
        ("storage", "rand_read_iops") => (30000.0, false),
        ("storage", "rand_write_iops") => (2000.0, false), // 含 F_FULLFSYNC 持久化
        ("storage", "rand_read_lat") => (100.0, true),   // µs p50
        // AI 聚合指标（见 ai_scores）
        ("ai", "latency") => (500.0, true),              // TTFT ms
        ("ai", "generation") => (50.0, false),           // decode tok/s
        ("ai", "multiturn") => (40.0, false),            // 10 轮平均 decode tok/s
        _ => return None,
    };
    Some(r)
}

pub fn score_value(module: &str, test: &str, value: f64) -> Option<f64> {
    let (r, lower_better) = reference(module, test)?;
    if !value.is_finite() || value <= 0.0 { return Some(0.0); }
    let s = if lower_better { 1000.0 * r / value } else { 1000.0 * value / r };
    Some(s.max(0.0))
}

pub fn geomean(vals: &[f64]) -> Option<f64> {
    let vals: Vec<f64> = vals.iter().copied().filter(|v| *v > 0.0 && v.is_finite()).collect();
    if vals.is_empty() { return None; }
    let log_sum: f64 = vals.iter().map(|v| v.ln()).sum();
    Some((log_sum / vals.len() as f64).exp())
}

/// AI 独立五项评分。输入为聚合指标：
/// ttft_ms（single 场景中位数）、decode_tps（single 中位数）、
/// multiturn_tps（10 轮平均）、cv（sustained decode TPS 变异系数）
pub fn ai_scores(ttft_ms: f64, decode_tps: f64, multiturn_tps: f64, cv: f64) -> Value {
    let latency = score_value("ai", "latency", ttft_ms).unwrap_or(0.0);
    let generation = score_value("ai", "generation", decode_tps).unwrap_or(0.0);
    let multiturn = score_value("ai", "multiturn", multiturn_tps).unwrap_or(0.0);
    // 稳定性: score = 1000 / (1 + 10 * CV)，CV=0 → 1000
    let stability = if cv.is_finite() && cv >= 0.0 { 1000.0 / (1.0 + 10.0 * cv) } else { 0.0 };
    let overall = geomean(&[latency, generation, multiturn, stability]).unwrap_or(0.0);
    json!({
        "latency": latency, "generation": generation,
        "multiturn": multiturn, "stability": stability, "overall": overall,
        "inputs": {"ttft_ms": ttft_ms, "decode_tps": decode_tps,
                    "multiturn_tps": multiturn_tps, "sustained_cv": cv}
    })
}

/// 导出公开计分常数（写入报告）
pub fn constants_json() -> Value {
    let mut map = serde_json::Map::new();
    for (m, t) in [
        ("cpu", "single_int"), ("cpu", "multi_int"), ("cpu", "single_float"),
        ("cpu", "multi_float"), ("cpu", "matrix"), ("cpu", "compression"),
        ("memory", "seq_read_cache"), ("memory", "seq_write_cache"), ("memory", "copy_cache"),
        ("memory", "seq_read_ram"), ("memory", "seq_write_ram"), ("memory", "copy_ram"),
        ("memory", "bandwidth"), ("memory", "latency_cache"), ("memory", "latency_ram"),
        ("storage", "seq_read"), ("storage", "seq_write"),
        ("storage", "rand_read_iops"), ("storage", "rand_write_iops"), ("storage", "rand_read_lat"),
        ("ai", "latency"), ("ai", "generation"), ("ai", "multiturn"),
    ] {
        if let Some((r, lb)) = reference(m, t) {
            map.insert(format!("{m}.{t}"), json!({"ref": r, "lower_better": lb}));
        }
    }
    json!({
        "formula_throughput": "score = 1000 * value / ref",
        "formula_latency": "score = 1000 * ref / value",
        "formula_stability": "score = 1000 / (1 + 10 * CV)",
        "module_score": "geometric mean of test scores",
        "total_score": "geometric mean of module scores",
        "constants": map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throughput_scoring() {
        assert!((score_value("cpu", "single_int", 500.0).unwrap() - 1000.0).abs() < 1e-9);
        assert!((score_value("cpu", "single_int", 1000.0).unwrap() - 2000.0).abs() < 1e-9);
    }

    #[test]
    fn latency_scoring() {
        assert!((score_value("memory", "latency_ram", 100.0).unwrap() - 1000.0).abs() < 1e-9);
        assert!((score_value("memory", "latency_ram", 50.0).unwrap() - 2000.0).abs() < 1e-9);
    }

    #[test]
    fn zero_and_invalid() {
        assert_eq!(score_value("cpu", "single_int", 0.0), Some(0.0));
        assert_eq!(score_value("cpu", "single_int", f64::NAN), Some(0.0));
        assert_eq!(score_value("cpu", "nonexistent", 1.0), None);
    }

    #[test]
    fn geomean_basic() {
        assert!((geomean(&[100.0, 400.0]).unwrap() - 200.0).abs() < 1e-9);
        assert_eq!(geomean(&[]), None);
        assert_eq!(geomean(&[0.0]), None);
    }

    #[test]
    fn ai_scores_shape() {
        let s = ai_scores(500.0, 50.0, 40.0, 0.0);
        assert!((s["latency"].as_f64().unwrap() - 1000.0).abs() < 1e-9);
        assert!((s["stability"].as_f64().unwrap() - 1000.0).abs() < 1e-9);
        assert!((s["overall"].as_f64().unwrap() - 1000.0).abs() < 1e-6);
        let unstable = ai_scores(500.0, 50.0, 40.0, 0.1);
        assert!((unstable["stability"].as_f64().unwrap() - 500.0).abs() < 1e-9);
    }
}