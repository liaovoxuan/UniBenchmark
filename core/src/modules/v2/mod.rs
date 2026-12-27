//! UBP-1.0 (algo v2) 测试模块。与 v1 并存：请求携带 protocol:"UBP-1.0" 时启用。
//! 重复测量：CPU/Memory/AI ≥5 次、Storage ≥3 次独立有效测量，中位数为正式值，
//! 保存 mean/std/min/max 与全部样本；基准未冻结时 score=None（不产出假成绩）。
pub mod cpu;
pub mod memory;
pub mod storage;
#[cfg(feature = "ai")]
pub mod ai;

use serde_json::{json, Value};

use crate::error::Result;
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::ubs1;

/// 执行 n 次独立测量，返回统计 JSON（median/mean/std/min/max/samples）
pub(crate) fn measure<F>(ctx: &mut RunCtx, test: &str, n: usize,
                         base: f64, span: f64, mut f: F) -> Result<Value>
where F: FnMut() -> Result<f64>
{
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        ctx.check_cancel()?;
        let v = f()?;
        samples.push(v);
        ctx.report(test, base + span * (i + 1) as f64 / n as f64);
    }
    ubs1::measure_stats(&samples)
        .ok_or_else(|| crate::error::UbError::Internal(format!("no valid samples for {test}")))
}

/// 由统计构造 TestResult；score 来自冻结基准（未冻结 → None）
pub(crate) fn result(module: &str, id: &str, metric: &str, unit: &str,
                     stats: &Value, extra_raw: Value) -> TestResult {
    let value = stats["median"].as_f64().unwrap_or(0.0);
    let score = ubs1::profile().score_test(&format!("{module}.{id}"), value);
    TestResult {
        id: id.into(), metric: metric.into(), value, unit: unit.into(),
        score, raw: json!({"stats": stats, "detail": extra_raw}), warnings: vec![],
    }
}

/// 不计分的独立记录项（Durable Write、Cache 档、延迟样本等）
pub(crate) fn unscored(id: &str, metric: &str, unit: &str, value: f64, raw: Value) -> TestResult {
    TestResult {
        id: id.into(), metric: metric.into(), value, unit: unit.into(),
        score: None, raw, warnings: vec![],
    }
}

/// 模块分 = 协议权重的加权几何平均；任一项无分 → None
pub(crate) fn module_score(m: &ModuleResult) -> Option<f64> {
    let items: Vec<(Option<f64>, f64)> = ubs1::weights(&m.id).iter().map(|(tid, w)| {
        let s = m.tests.iter().find(|t| t.id == *tid).and_then(|t| t.score);
        (s, *w)
    }).collect();
    ubs1::weighted_geomean(&items)
}

/// 单次测量内：重复执行固定工作量块直到 min_secs，返回 (中位块速率, 块样本)
pub(crate) fn chunked_rate(min_secs: f64, mut work: impl FnMut() -> (f64, f64)) -> (f64, Vec<f64>) {
    let mut rates = Vec::new();
    let start = std::time::Instant::now();
    loop {
        let (amount, secs) = work();
        if secs > 0.0 { rates.push(amount / secs); }
        if start.elapsed().as_secs_f64() >= min_secs { break; }
    }
    let mut s = rates.clone();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    let med = if n == 0 { 0.0 } else if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    (med, rates)
}

pub(crate) fn simd_path() -> String {
    #[cfg(target_arch = "aarch64")]
    {
        let neon = std::arch::is_aarch64_feature_detected!("neon");
        return format!("aarch64 NEON={neon} (compiler auto-vectorization, release -O)");
    }
    #[cfg(target_arch = "x86_64")]
    {
        let avx2 = std::arch::is_x86_feature_detected!("avx2");
        let sse42 = std::arch::is_x86_feature_detected!("sse4.2");
        return format!("x86_64 AVX2={avx2} SSE4.2={sse42} (compiler auto-vectorization)");
    }
    #[allow(unreachable_code)]
    "unknown".to_string()
}