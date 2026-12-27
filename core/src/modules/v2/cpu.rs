//! UBP-1.0 CPU：单核/多核整数、单核/多核 FP32、FP32 矩阵、压缩。
//! 每项 5 次独立测量取中位数；固定输入与算法语义；结果校验；记录 SIMD 路径与线程数。
use std::hint::black_box;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use flate2::read::{DeflateDecoder, DeflateEncoder};
use flate2::Compression;
use serde_json::{json, Value};
use std::io::Read;

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx};
use crate::modules::cpu::{int_kernel, make_corpus};
use super::{chunked_rate, measure, module_score, result, simd_path};

const N_MEASURE: usize = 5;

/// FP32 点积，4 累加器；FLOPs = 2*len*reps
fn dot_fp32(a: &[f32], b: &[f32], reps: u64) -> f32 {
    let mut s = 0.0f32;
    for _ in 0..reps {
        let (mut s0, mut s1, mut s2, mut s3) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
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

/// FP32 256×256 矩阵乘（i-k-j）；FLOPs = 2*n^3
fn matmul_fp32(a: &[f32], b: &[f32], c: &mut [f32], n: usize) {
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

fn dot_inputs() -> (Vec<f32>, Vec<f32>) {
    let a: Vec<f32> = (0..1024).map(|i| (i as f32) * 1e-3 + 0.5).collect();
    let b: Vec<f32> = (0..1024).map(|i| 1.0 / (i as f32 + 1.0)).collect();
    (a, b)
}

/// 独立标量参考校验（f64 累加，相对容差）
fn verify_dot(a: &[f32], b: &[f32], got: f32) -> bool {
    let ref_val: f64 = a.iter().zip(b).map(|(x, y)| (*x as f64) * (*y as f64)).sum();
    ((got as f64 - ref_val).abs() / ref_val.abs()) < 1e-3
}

fn verify_matmul(a: &[f32], b: &[f32], c: &[f32], n: usize) -> bool {
    // 校验 c[0] 与 c[n+1]（独立标量点积）
    for (idx, (row, col)) in [(0usize, (0usize, 0usize)), (n + 1, (1, 1))] {
        let ref_val: f64 = (0..n).map(|k| (a[row * n + k] as f64) * (b[k * n + col] as f64)).sum();
        let rel = ((c[idx] as f64 - ref_val).abs()) / ref_val.abs().max(1e-9);
        if rel > 1e-2 { return false; }
    }
    true
}

fn logical_cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(256)
}

/// 全逻辑处理器并行一次测量（≥1s），聚合吞吐
fn threaded_once(cancel: Arc<std::sync::atomic::AtomicBool>, float: bool) -> Result<(f64, Value)> {
    let n = logical_cores();
    let barrier = Arc::new(Barrier::new(n));
    let (a, b) = dot_inputs();
    let mut handles = Vec::new();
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
                    dot_fp32(&a, &b, reps);
                    amount += (2 * 1024 * reps as usize) as f64;
                } else {
                    let iters = 20_000_000u64;
                    int_kernel(iters, 0x1234 + t as u64);
                    amount += iters as f64;
                }
                if start.elapsed().as_secs_f64() >= 1.0 { break; }
            }
            amount
        }));
    }
    let wall_start = Instant::now();
    let mut total = 0.0;
    for h in handles {
        total += h.join().map_err(|_| UbError::Internal("cpu worker panicked".into()))?;
    }
    let wall = wall_start.elapsed().as_secs_f64();
    if cancel.load(Ordering::Relaxed) { return Err(UbError::Cancelled); }
    let value = if float { total / wall / 1e9 } else { total / wall / 1e6 };
    Ok((value, json!({"threads": n, "wall_s": wall})))
}

pub struct CpuV2;

impl crate::registry::BenchmarkModule for CpuV2 {
    fn id(&self) -> &'static str { "cpu" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["single_int", "multi_int", "single_fp32", "multi_fp32", "matrix", "compression"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, _cfg: &Value) -> Result<ModuleResult> {
        let mut m = ModuleResult::new("cpu", "rust-native-ubp1");
        let (a, b) = dot_inputs();
        const N: usize = 256;
        let ma: Vec<f32> = (0..N * N).map(|i| ((i % 97) as f32) * 0.01).collect();
        let mb: Vec<f32> = (0..N * N).map(|i| ((i % 89) as f32) * 0.02).collect();
        let mut mc = vec![0.0f32; N * N];
        let corpus = make_corpus(8 * 1024 * 1024);
        let mut verified = json!({});

        // 1. 单核整数
        let s = measure(ctx, "single_int", N_MEASURE, 0.0, 1.0 / 6.0, || {
            let (med, _) = chunked_rate(1.0, || {
                let iters = 20_000_000u64;
                let t = Instant::now();
                int_kernel(iters, 0xABCDEF);
                (iters as f64 / 1e6, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        let t = result("cpu", "single_int", "int_iterations", "Miter/s", &s, json!({"threads": 1}));
        ctx.test_done(&t); m.tests.push(t);

        // 2. 多核整数
        let mut details = Vec::new();
        let cancel = ctx.cancel.clone();
        let s = measure(ctx, "multi_int", N_MEASURE, 1.0 / 6.0, 1.0 / 6.0, || {
            let (v, d) = threaded_once(cancel.clone(), false)?;
            details.push(d);
            Ok(v)
        })?;
        let t = result("cpu", "multi_int", "aggregate_int", "Miter/s", &s, json!({"runs": details}));
        ctx.test_done(&t); m.tests.push(t);

        // 3. 单核 FP32
        let s = measure(ctx, "single_fp32", N_MEASURE, 2.0 / 6.0, 1.0 / 6.0, || {
            let (med, _) = chunked_rate(1.0, || {
                let reps = 20_000u64;
                let t = Instant::now();
                let _got = dot_fp32(&a, &b, reps);
                ((2 * 1024 * reps as usize) as f64 / 1e9, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        verified["fp32_dot"] = json!(verify_dot(&a, &b, dot_fp32(&a, &b, 1)));
        if verified["fp32_dot"] != json!(true) {
            return Err(UbError::Internal("fp32 dot verification failed".into()));
        }
        let t = result("cpu", "single_fp32", "fp32_flops", "GFLOPS", &s, json!({"threads": 1, "precision": "f32"}));
        ctx.test_done(&t); m.tests.push(t);

        // 4. 多核 FP32
        let mut details = Vec::new();
        let cancel = ctx.cancel.clone();
        let s = measure(ctx, "multi_fp32", N_MEASURE, 3.0 / 6.0, 1.0 / 6.0, || {
            let (v, d) = threaded_once(cancel.clone(), true)?;
            details.push(d);
            Ok(v)
        })?;
        let t = result("cpu", "multi_fp32", "aggregate_fp32_flops", "GFLOPS", &s, json!({"runs": details, "precision": "f32"}));
        ctx.test_done(&t); m.tests.push(t);

        // 5. FP32 矩阵 256×256
        let s = measure(ctx, "matrix", N_MEASURE, 4.0 / 6.0, 1.0 / 6.0, || {
            let (med, _) = chunked_rate(1.0, || {
                let reps = 16u32;
                let t = Instant::now();
                for _ in 0..reps { matmul_fp32(&ma, &mb, &mut mc, N); }
                ((2 * N * N * N * reps as usize) as f64 / 1e9, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        matmul_fp32(&ma, &mb, &mut mc, N);
        verified["matmul"] = json!(verify_matmul(&ma, &mb, &mc, N));
        if verified["matmul"] != json!(true) {
            return Err(UbError::Internal("matmul verification failed".into()));
        }
        let t = result("cpu", "matrix", "matmul_256_fp32", "GFLOPS", &s, json!({"n": N, "precision": "f32"}));
        ctx.test_done(&t); m.tests.push(t);

        // 6. 压缩（deflate L6，8MiB 确定性语料，往返校验）
        let mut comp_sizes = Vec::new();
        let s = measure(ctx, "compression", N_MEASURE, 5.0 / 6.0, 1.0 / 6.0, || {
            let t = Instant::now();
            let mut enc = DeflateEncoder::new(&corpus[..], Compression::new(6));
            let mut out = Vec::with_capacity(corpus.len() / 2);
            enc.read_to_end(&mut out).unwrap();
            let secs = t.elapsed().as_secs_f64();
            comp_sizes.push(out.len());
            let mut dec = DeflateDecoder::new(&out[..]);
            let mut rt = Vec::with_capacity(corpus.len());
            dec.read_to_end(&mut rt).unwrap();
            if rt != corpus { return Err(UbError::Internal("compression roundtrip mismatch".into())); }
            Ok(corpus.len() as f64 / 1e6 / secs)
        })?;
        verified["compression_roundtrip"] = json!(true);
        let t = result("cpu", "compression", "deflate_input", "MB/s", &s,
            json!({"codec": "deflate(level=6)", "corpus_bytes": corpus.len(), "compressed_sizes": comp_sizes}));
        ctx.test_done(&t); m.tests.push(t);

        m.score = module_score(&m);
        m.extra = json!({
            "protocol": "UBP-1.0", "measurements_per_test": N_MEASURE,
            "threads_total": logical_cores(), "simd_path": simd_path(),
            "verified": verified, "min_secs_per_measurement": 1.0,
        });
        if !crate::ubs1::profile().frozen() {
            m.warnings.push("reference profile not frozen: scores pending (raw measurements valid)".into());
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fp32_dot_correct() {
        let a = vec![1.0f32, 2.0, 3.0, 4.0];
        let b = vec![2.0f32, 2.0, 2.0, 2.0];
        assert!((dot_fp32(&a, &b, 1) - 20.0).abs() < 1e-5);
        assert!(verify_dot(&a, &b, dot_fp32(&a, &b, 1)));
    }

    #[test]
    fn fp32_matmul_correct() {
        let a = vec![1.0f32, 2.0, 3.0, 4.0];
        let b = vec![5.0f32, 6.0, 7.0, 8.0];
        let mut c = vec![0.0f32; 4];
        matmul_fp32(&a, &b, &mut c, 2);
        assert_eq!(c, vec![19.0, 22.0, 43.0, 50.0]);
        assert!(verify_matmul(&a, &b, &c, 2));
    }

    #[test]
    fn verify_rejects_wrong() {
        let a = vec![1.0f32; 8];
        let b = vec![1.0f32; 8];
        assert!(!verify_dot(&a, &b, 999.0));
    }
}