//! UBP-1.0 Memory：桌面标准档 512MiB 固定工作集。
//! 计分项：seq_read / seq_write / copy / bandwidth / latency_ram 各 20%。
//! Cache 档（4MiB + 1MiB 延迟）单独记录，不计入模块分。每项 5 次独立测量。
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx};
use crate::modules::memory::{alloc_buf, chase, chase_cycle, seq_copy, seq_read, seq_write};
use super::{chunked_rate, measure, module_score, result, unscored};

const N_MEASURE: usize = 5;
const RAM_BUF: usize = 512 * 1024 * 1024; // 协议固定工作集
const CACHE_BUF: usize = 4 * 1024 * 1024;

pub struct MemoryV2;

impl crate::registry::BenchmarkModule for MemoryV2 {
    fn id(&self) -> &'static str { "memory" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["seq_read", "seq_write", "copy", "bandwidth", "latency_ram"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, _cfg: &Value) -> Result<ModuleResult> {
        let mut m = ModuleResult::new("memory", "rust-native-ubp1");

        // —— RAM 标准档 512MiB ——
        let mut buf = alloc_buf(RAM_BUF);
        let mut dst = alloc_buf(RAM_BUF);

        let s = measure(ctx, "seq_read", N_MEASURE, 0.0, 0.2, || {
            let (med, _) = chunked_rate(0.3, || {
                let t = Instant::now();
                seq_read(&buf);
                (RAM_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        let t = result("memory", "seq_read", "read", "GB/s", &s, json!({"working_set_bytes": RAM_BUF}));
        ctx.test_done(&t); m.tests.push(t);

        let s = measure(ctx, "seq_write", N_MEASURE, 0.2, 0.2, || {
            let (med, _) = chunked_rate(0.3, || {
                let t = Instant::now();
                seq_write(&mut buf, 7);
                (RAM_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        let t = result("memory", "seq_write", "write", "GB/s", &s, json!({"working_set_bytes": RAM_BUF}));
        ctx.test_done(&t); m.tests.push(t);

        let s = measure(ctx, "copy", N_MEASURE, 0.4, 0.2, || {
            let (med, _) = chunked_rate(0.3, || {
                let t = Instant::now();
                seq_copy(&buf, &mut dst);
                (RAM_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
            });
            Ok(med)
        })?;
        let t = result("memory", "copy", "memcpy", "GB/s", &s, json!({"working_set_bytes": RAM_BUF}));
        ctx.test_done(&t); m.tests.push(t);
        drop(buf); drop(dst);

        // —— 多线程带宽：4 线程 × 128MiB（合计 512MiB）——
        const NT: usize = 4;
        const PER: usize = 128 * 1024 * 1024;
        let bufs: Vec<Arc<Vec<u64>>> = (0..NT).map(|_| Arc::new(alloc_buf(PER))).collect();
        let mut bw_details = Vec::new();
        let cancel_outer = ctx.cancel.clone();
        let s = measure(ctx, "bandwidth", N_MEASURE, 0.6, 0.2, || {
            let barrier = Arc::new(Barrier::new(NT));
            let mut handles = Vec::new();
            for b in bufs.clone() {
                let bar = barrier.clone();
                let cancel = cancel_outer.clone();
                handles.push(std::thread::spawn(move || {
                    bar.wait();
                    let start = Instant::now();
                    let mut bytes = 0u64;
                    loop {
                        if cancel.load(Ordering::Relaxed) { break; }
                        seq_read(&b);
                        bytes += PER as u64;
                        if start.elapsed().as_secs_f64() >= 0.5 { break; }
                    }
                    bytes
                }));
            }
            let wall_start = Instant::now();
            let mut total = 0u64;
            for h in handles {
                total += h.join().map_err(|_| UbError::Internal("bandwidth thread panicked".into()))?;
            }
            let wall = wall_start.elapsed().as_secs_f64();
            if cancel_outer.load(Ordering::Relaxed) { return Err(UbError::Cancelled); }
            bw_details.push(json!({"wall_s": wall, "total_bytes": total}));
            Ok(total as f64 / 1e9 / wall)
        })?;
        let t = result("memory", "bandwidth", "mt_stream_read", "GB/s", &s,
            json!({"threads": NT, "buffer_per_thread_bytes": PER, "runs": bw_details}));
        ctx.test_done(&t); m.tests.push(t);
        drop(bufs);

        // —— 随机 DRAM 延迟：512MiB Sattolo 追逐，64B 步长 ——
        ctx.check_cancel()?;
        ctx.report("latency_ram", 0.8);
        let chase_buf = chase_cycle(RAM_BUF / 64, 0xDEADBEEF);
        chase(&chase_buf, 200_000); // 预热（页错误排除）
        let s = measure(ctx, "latency_ram", N_MEASURE, 0.8, 0.2, || {
            let hops = 2_000_000u64;
            let t = Instant::now();
            chase(&chase_buf, hops);
            Ok(t.elapsed().as_nanos() as f64 / hops as f64)
        })?;
        let t = result("memory", "latency_ram", "dependent_load_latency", "ns", &s,
            json!({"working_set_bytes": RAM_BUF, "stride_bytes": 64, "hops_per_measurement": 2_000_000}));
        ctx.test_done(&t); m.tests.push(t);
        drop(chase_buf);

        // —— Cache 档：单独记录，不计分 ——
        let mut cbuf = alloc_buf(CACHE_BUF);
        let mut cdst = alloc_buf(CACHE_BUF);
        let (r, _) = chunked_rate(0.2, || {
            let t = Instant::now(); seq_read(&cbuf);
            (CACHE_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
        });
        let (w, _) = chunked_rate(0.2, || {
            let t = Instant::now(); seq_write(&mut cbuf, 3);
            (CACHE_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
        });
        let (c, _) = chunked_rate(0.2, || {
            let t = Instant::now(); seq_copy(&cbuf, &mut cdst);
            (CACHE_BUF as f64 / 1e9, t.elapsed().as_secs_f64())
        });
        drop(cbuf); drop(cdst);
        let lbuf = chase_cycle(1024 * 1024 / 64, 42);
        chase(&lbuf, 100_000);
        let t0 = Instant::now();
        chase(&lbuf, 10_000_000);
        let lat = t0.elapsed().as_nanos() as f64 / 10_000_000.0;
        m.tests.push(unscored("cache_seq_read", "cache_read", "GB/s", r, json!({"tier": "cache", "bytes": CACHE_BUF})));
        m.tests.push(unscored("cache_seq_write", "cache_write", "GB/s", w, json!({"tier": "cache", "bytes": CACHE_BUF})));
        m.tests.push(unscored("cache_copy", "cache_memcpy", "GB/s", c, json!({"tier": "cache", "bytes": CACHE_BUF})));
        m.tests.push(unscored("cache_latency", "cache_load_latency", "ns", lat, json!({"tier": "cache", "bytes": 1048576})));

        m.score = module_score(&m);
        m.extra = json!({
            "protocol": "UBP-1.0", "profile": "desktop-512MiB",
            "working_set_bytes": RAM_BUF, "measurements_per_test": N_MEASURE,
            "cache_tier_scored": false,
        });
        if !crate::ubs1::profile().frozen() {
            m.warnings.push("reference profile not frozen: scores pending (raw measurements valid)".into());
        }
        Ok(m)
    }
}