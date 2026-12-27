//! CPU Benchmark：单核/多核整数、单核/多核浮点、矩阵运算、数据压缩。
//! 方法：固定工作量分块执行，累计 ≥1s，取各块速率中位数；全部真实计算，无模拟。
use std::hint::black_box;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use flate2::read::{DeflateDecoder, DeflateEncoder};
use flate2::Compression;
use serde_json::{json, Value};
use std::io::Read;

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::scoring;

const MIN_SECS: f64 = 1.0;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() { return 0.0; }
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// 依赖链混合整数迭代（xorshift64 + 乘法/旋转/异或），1 iter ≈ 7 条整数指令
pub(crate) fn int_kernel(iters: u64, seed: u64) -> u64 {
    let mut x = black_box(seed) | 1;
    let mut acc = 0x9E3779B97F4A7C15u64;
    for _ in 0..iters {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        acc = acc.wrapping_mul(0x100000001B3).rotate_left(5) ^ x;
    }
    black_box(acc)
}

/// f64 点积，4 累加器打断依赖链；FLOPs = 2 * len
fn dot_kernel(a: &[f64], b: &[f64], reps: u64) -> f64 {
    let mut s = 0.0;
    for _ in 0..reps {
        let (mut s0, mut s1, mut s2, mut s3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut i = 0;
        while i + 4 <= a.len() {
            s0 += a[i] * b[i];
            s1 += a[i + 1] * b[i + 1];
            s2 += a[i + 2] * b[i + 2];
            s3 += a[i + 3] * b[i + 3];
            i += 4;
        }
        s += black_box(s0 + s1 + s2 + s3);
    }
    black_box(s)
}

/// 256×256 f64 矩阵乘（i-k-j 序，可自动向量化）；FLOPs = 2*n^3
fn matmul_kernel(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
    c.fill(0.0);
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            let crow = &mut c[i * n..(i + 1) * n];
            let brow = &b[k * n..(k + 1) * n];
            for j in 0..n {
                crow[j] += aik * brow[j];
            }
        }
    }
    black_box(c[0]);
}

/// 确定性可压缩语料（种子 LCG 选词），8 MiB
pub(crate) fn make_corpus(size: usize) -> Vec<u8> {
    const WORDS: &[&str] = &[
        "benchmark ", "universal ", "performance ", "cpu ", "memory ", "storage ",
        "apple ", "silicon ", "rust ", "swift ", "metal ", "llama ", "token ",
        "latency ", "bandwidth ", "score ", "the ", "quick ", "brown ", "fox ",
    ];
    let mut out = Vec::with_capacity(size + 32);
    let mut state = 0x123456789ABCDEFu64;
    while out.len() < size {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let w = WORDS[((state >> 33) as usize) % WORDS.len()];
        out.extend_from_slice(w.as_bytes());
    }
    out.truncate(size);
    out
}

struct ChunkRunner<'a> {
    ctx: &'a mut RunCtx,
    test: &'static str,
}

impl<'a> ChunkRunner<'a> {
    /// 重复执行 work（返回 (工作量, 单位耗时秒)），直到累计 ≥ MIN_SECS；返回 (中位速率, 原始样本)
    fn run(&mut self, mut work: impl FnMut() -> (f64, f64)) -> Result<(f64, Value)> {
        let mut rates = Vec::new();
        let mut total = 0.0;
        let start = Instant::now();
        while total < MIN_SECS {
            self.ctx.check_cancel()?;
            let (amount, secs) = work();
            if secs > 0.0 { rates.push(amount / secs); }
            total = start.elapsed().as_secs_f64();
            self.ctx.report(self.test, (total / MIN_SECS).min(0.99));
        }
        let med = median(rates.clone());
        Ok((med, json!({"chunk_rates": rates, "elapsed_s": total, "statistic": "median"})))
    }
}

fn make_result(id: &str, metric: &str, unit: &str, value: f64, raw: Value) -> TestResult {
    let score = scoring::score_value("cpu", id, value).unwrap_or(0.0);
    TestResult {
        id: id.into(), metric: metric.into(), value, unit: unit.into(),
        score: Some(score), raw, warnings: vec![],
    }
}

fn logical_cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(256)
}

/// 多线程整数/浮点：每线程独立计时跑 ≥1s，聚合吞吐 = Σ工作量 / 墙钟时间
fn run_threaded(ctx: &mut RunCtx, test: &'static str, float: bool) -> Result<TestResult> {
    let n = logical_cores();
    let barrier = Arc::new(Barrier::new(n));
    let cancel = ctx.cancel.clone();
    let mut handles = Vec::new();
    let a: Vec<f64> = (0..1024).map(|i| (i as f64) * 1e-3 + 0.5).collect();
    let b: Vec<f64> = (0..1024).map(|i| 1.0 / (i as f64 + 1.0)).collect();
    for t in 0..n {
        let bar = barrier.clone();
        let cancel = cancel.clone();
        let (a, b) = (a.clone(), b.clone());
        handles.push(std::thread::spawn(move || {
            bar.wait();
            let start = Instant::now();
            let mut amount = 0.0f64;
            loop {
                if cancel.load(Ordering::Relaxed) { break; }
                if float {
                    let reps = 20_000u64;
                    dot_kernel(&a, &b, reps);
                    amount += (2 * 1024 * reps as usize) as f64;
                } else {
                    let iters = 20_000_000u64;
                    int_kernel(iters, 0x1234 + t as u64);
                    amount += iters as f64;
                }
                if start.elapsed().as_secs_f64() >= MIN_SECS { break; }
            }
            (amount, start.elapsed().as_secs_f64())
        }));
    }
    let wall_start = Instant::now();
    let mut total_amount = 0.0;
    let mut per_thread = Vec::new();
    for h in handles {
        let (amount, secs) = h.join().map_err(|_| UbError::Internal("worker thread panicked".into()))?;
        total_amount += amount;
        per_thread.push(json!({"work": amount, "secs": secs}));
    }
    let wall = wall_start.elapsed().as_secs_f64();
    ctx.check_cancel()?;
    let (value, unit, metric) = if float {
        (total_amount / wall / 1e9, "GFLOPS", "aggregate_fp64_flops")
    } else {
        (total_amount / wall / 1e6, "Miter/s", "aggregate_int_iterations")
    };
    Ok(make_result(test, metric, unit, value,
        json!({"threads": n, "wall_s": wall, "per_thread": per_thread, "statistic": "aggregate"})))
}

pub struct CpuModule;

impl crate::registry::BenchmarkModule for CpuModule {
    fn id(&self) -> &'static str { "cpu" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["single_int", "multi_int", "single_float", "multi_float", "matrix", "compression"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, _cfg: &Value) -> Result<ModuleResult> {
        let mut m = ModuleResult::new("cpu", "rust-native");

        // 1. 单核整数
        let mut r = ChunkRunner { ctx, test: "single_int" };
        let (v, raw) = r.run(|| {
            let iters = 20_000_000u64;
            let t = Instant::now();
            int_kernel(iters, 0xABCDEF);
            (iters as f64 / 1e6, t.elapsed().as_secs_f64())
        })?;
        let t = make_result("single_int", "int_iterations", "Miter/s", v, raw);
        ctx.test_done(&t); m.tests.push(t);

        // 2. 多核整数
        let t = run_threaded(ctx, "multi_int", false)?;
        ctx.test_done(&t); m.tests.push(t);

        // 3. 单核浮点
        let a: Vec<f64> = (0..1024).map(|i| (i as f64) * 1e-3 + 0.5).collect();
        let b: Vec<f64> = (0..1024).map(|i| 1.0 / (i as f64 + 1.0)).collect();
        let mut r = ChunkRunner { ctx, test: "single_float" };
        let (v, raw) = r.run(|| {
            let reps = 20_000u64;
            let t = Instant::now();
            dot_kernel(&a, &b, reps);
            ((2 * 1024 * reps as usize) as f64 / 1e9, t.elapsed().as_secs_f64())
        })?;
        let t = make_result("single_float", "fp64_flops", "GFLOPS", v, raw);
        ctx.test_done(&t); m.tests.push(t);

        // 4. 多核浮点
        let t = run_threaded(ctx, "multi_float", true)?;
        ctx.test_done(&t); m.tests.push(t);

        // 5. 矩阵 256×256
        const N: usize = 256;
        let ma: Vec<f64> = (0..N * N).map(|i| ((i % 97) as f64) * 0.01).collect();
        let mb: Vec<f64> = (0..N * N).map(|i| ((i % 89) as f64) * 0.02).collect();
        let mut mc = vec![0.0f64; N * N];
        let mut r = ChunkRunner { ctx, test: "matrix" };
        let (v, raw) = r.run(|| {
            let t = Instant::now();
            matmul_kernel(&ma, &mb, &mut mc, N);
            ((2 * N * N * N) as f64 / 1e9, t.elapsed().as_secs_f64())
        })?;
        let t = make_result("matrix", "matmul_256_fp64", "GFLOPS", v, raw);
        ctx.test_done(&t); m.tests.push(t);

        // 6. 压缩（deflate level 6，8 MiB 确定性语料）+ 解压验证
        let corpus = make_corpus(8 * 1024 * 1024);
        let mut r = ChunkRunner { ctx, test: "compression" };
        let mut compressed_sizes = Vec::new();
        let (v, raw) = r.run(|| {
            let t = Instant::now();
            let mut enc = DeflateEncoder::new(&corpus[..], Compression::new(6));
            let mut out = Vec::with_capacity(corpus.len() / 2);
            enc.read_to_end(&mut out).unwrap();
            let secs = t.elapsed().as_secs_f64();
            compressed_sizes.push(out.len());
            black_box(&out);
            (corpus.len() as f64 / 1e6, secs)
        })?;
        // 解压吞吐 + 往返一致性验证
        let mut enc = DeflateEncoder::new(&corpus[..], Compression::new(6));
        let mut comp = Vec::new();
        enc.read_to_end(&mut comp).unwrap();
        let t = Instant::now();
        let mut dec = DeflateDecoder::new(&comp[..]);
        let mut roundtrip = Vec::with_capacity(corpus.len());
        dec.read_to_end(&mut roundtrip).unwrap();
        let decomp_secs = t.elapsed().as_secs_f64();
        if roundtrip != corpus {
            return Err(UbError::Internal("compression roundtrip mismatch".into()));
        }
        let raw = json!({
            "compress": raw, "compressed_sizes": compressed_sizes,
            "decompress_mbps": corpus.len() as f64 / 1e6 / decomp_secs,
            "codec": "deflate(level=6)", "corpus_bytes": corpus.len(), "roundtrip_ok": true,
        });
        let t = make_result("compression", "deflate_input", "MB/s", v, raw);
        ctx.test_done(&t); m.tests.push(t);

        m.score = scoring::geomean(&m.tests.iter().filter_map(|t| t.score).collect::<Vec<_>>());
        m.extra = json!({"threads": logical_cores(), "min_secs_per_test": MIN_SECS});
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_kernel_deterministic() {
        assert_eq!(int_kernel(1000, 42), int_kernel(1000, 42));
        assert_ne!(int_kernel(1000, 43), int_kernel(1000, 45));
    }

    #[test]
    fn dot_correct() {
        let a = vec![1.0, 2.0, 3.0, 4.0];
        let b = vec![2.0, 2.0, 2.0, 2.0];
        assert!((dot_kernel(&a, &b, 1) - 20.0).abs() < 1e-12);
    }

    #[test]
    fn matmul_correct() {
        // 2x2: [[1,2],[3,4]] * [[5,6],[7,8]] = [[19,22],[43,50]]
        let a = vec![1.0, 2.0, 3.0, 4.0];
        let b = vec![5.0, 6.0, 7.0, 8.0];
        let mut c = vec![0.0; 4];
        matmul_kernel(&a, &b, &mut c, 2);
        assert_eq!(c, vec![19.0, 22.0, 43.0, 50.0]);
    }

    #[test]
    fn corpus_deterministic_and_compressible() {
        let c1 = make_corpus(65536);
        let c2 = make_corpus(65536);
        assert_eq!(c1, c2);
        let mut enc = DeflateEncoder::new(&c1[..], Compression::new(6));
        let mut out = Vec::new();
        enc.read_to_end(&mut out).unwrap();
        assert!(out.len() < c1.len() / 2);
    }

    #[test]
    fn median_works() {
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![4.0, 1.0, 3.0, 2.0]), 2.5);
    }
}