//! Memory Benchmark：顺序读/写/复制（Cache 与 RAM 两档）、多线程带宽、随机访问延迟。
//! Cache 档 4 MiB（驻留 L2/L3/SLC），RAM 档 256 MiB（远超缓存）。
//! 随机延迟用 Sattolo 循环指针追逐（64B 步长），破坏预取，测真实依赖加载延迟。
use std::hint::black_box;
use std::sync::{Arc, Barrier};
use std::time::Instant;

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::scoring;

const CACHE_BUF: usize = 4 * 1024 * 1024;
const RAM_BUF: usize = 256 * 1024 * 1024;
const MIN_SECS: f64 = 0.7;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() { return 0.0; }
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub(crate) fn alloc_buf(bytes: usize) -> Vec<u64> {
    let n = bytes / 8;
    let mut v = Vec::with_capacity(n);
    for i in 0..n { v.push(i as u64 ^ 0xA5A5A5A5A5A5A5A5); }
    v
}

pub(crate) fn seq_read(buf: &[u64]) -> u64 {
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut s5, mut s6, mut s7) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut chunks = buf.chunks_exact(8);
    for c in &mut chunks {
        s0 = s0.wrapping_add(c[0]); s1 = s1.wrapping_add(c[1]);
        s2 = s2.wrapping_add(c[2]); s3 = s3.wrapping_add(c[3]);
        s4 = s4.wrapping_add(c[4]); s5 = s5.wrapping_add(c[5]);
        s6 = s6.wrapping_add(c[6]); s7 = s7.wrapping_add(c[7]);
    }
    black_box(s0 ^ s1 ^ s2 ^ s3 ^ s4 ^ s5 ^ s6 ^ s7)
}

pub(crate) fn seq_write(buf: &mut [u64], seed: u64) {
    for (i, x) in buf.iter_mut().enumerate() {
        *x = (i as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ seed;
    }
    black_box(buf.as_ptr());
}

pub(crate) fn seq_copy(src: &[u64], dst: &mut [u64]) {
    unsafe {
        std::ptr::copy_nonoverlapping(src.as_ptr(), dst.as_mut_ptr(), src.len().min(dst.len()));
    }
    black_box(dst.as_ptr());
}

/// Sattolo 洗牌生成单循环置换（步长 8 个 u64 = 64B 缓存行）
pub(crate) fn chase_cycle(slots: usize, seed: u64) -> Vec<u64> {
    let mut perm: Vec<usize> = (0..slots).collect();
    let mut state = seed | 1;
    let mut next = || {
        state ^= state << 13; state ^= state >> 7; state ^= state << 17;
        state
    };
    for i in (1..slots).rev() {
        let j = (next() % i as u64) as usize; // j < i，Sattolo
        perm.swap(i, j);
    }
    // buf[slot*8] = 下一 slot 的 u64 下标
    let mut buf = vec![0u64; slots * 8];
    for i in 0..slots {
        buf[i * 8] = (perm[i] * 8) as u64;
    }
    buf
}

pub(crate) fn chase(buf: &[u64], hops: u64) -> u64 {
    let mut idx = 0u64;
    for _ in 0..hops {
        idx = buf[idx as usize];
    }
    black_box(idx)
}

struct Timer<'a> { ctx: &'a mut RunCtx, test: &'static str }

impl<'a> Timer<'a> {
    fn rate(&mut self, bytes: usize, mut f: impl FnMut()) -> Result<(f64, Value)> {
        let mut rates = Vec::new();
        let start = Instant::now();
        loop {
            self.ctx.check_cancel()?;
            let t = Instant::now();
            f();
            let secs = t.elapsed().as_secs_f64();
            if secs > 0.0 { rates.push(bytes as f64 / 1e9 / secs); }
            let total = start.elapsed().as_secs_f64();
            self.ctx.report(self.test, (total / MIN_SECS).min(0.99));
            if total >= MIN_SECS { break; }
        }
        Ok((median(rates.clone()), json!({"pass_rates_gbps": rates, "statistic": "median"})))
    }
}

fn result(id: &str, metric: &str, unit: &str, value: f64, raw: Value) -> TestResult {
    TestResult {
        id: id.into(), metric: metric.into(), value, unit: unit.into(),
        score: Some(scoring::score_value("memory", id, value).unwrap_or(0.0)),
        raw, warnings: vec![],
    }
}

pub struct MemoryModule;

impl crate::registry::BenchmarkModule for MemoryModule {
    fn id(&self) -> &'static str { "memory" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["seq_read_cache", "seq_write_cache", "copy_cache",
            "seq_read_ram", "seq_write_ram", "copy_ram",
            "bandwidth", "latency_cache", "latency_ram"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, _cfg: &Value) -> Result<ModuleResult> {
        let mut m = ModuleResult::new("memory", "rust-native");

        // —— Cache 档（4 MiB）——
        let mut buf = alloc_buf(CACHE_BUF);
        let mut dst = alloc_buf(CACHE_BUF);
        let mut t = Timer { ctx, test: "seq_read_cache" };
        let (v, raw) = t.rate(CACHE_BUF, || { seq_read(&buf); })?;
        let tr = result("seq_read_cache", "read", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);

        let mut t = Timer { ctx, test: "seq_write_cache" };
        let (v, raw) = t.rate(CACHE_BUF, || seq_write(&mut buf, 7))?;
        let tr = result("seq_write_cache", "write", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);

        let mut t = Timer { ctx, test: "copy_cache" };
        let (v, raw) = t.rate(CACHE_BUF, || seq_copy(&buf, &mut dst))?;
        let tr = result("copy_cache", "memcpy", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);
        drop(buf); drop(dst);

        // —— RAM 档（256 MiB）——
        let mut buf = alloc_buf(RAM_BUF);
        let mut dst = alloc_buf(RAM_BUF);
        let mut t = Timer { ctx, test: "seq_read_ram" };
        let (v, raw) = t.rate(RAM_BUF, || { seq_read(&buf); })?;
        let tr = result("seq_read_ram", "read", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);

        let mut t = Timer { ctx, test: "seq_write_ram" };
        let (v, raw) = t.rate(RAM_BUF, || seq_write(&mut buf, 9))?;
        let tr = result("seq_write_ram", "write", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);

        let mut t = Timer { ctx, test: "copy_ram" };
        let (v, raw) = t.rate(RAM_BUF, || seq_copy(&buf, &mut dst))?;
        let tr = result("copy_ram", "memcpy", "GB/s", v, raw);
        t.ctx.test_done(&tr); m.tests.push(tr);
        drop(buf); drop(dst);

        // —— 多线程聚合带宽（4 线程 × 128 MiB 独立缓冲，流式读）——
        ctx.check_cancel()?;
        const NT: usize = 4;
        const PER: usize = 128 * 1024 * 1024;
        let bufs: Vec<Arc<Vec<u64>>> = (0..NT).map(|_| Arc::new(alloc_buf(PER))).collect();
        let barrier = Arc::new(Barrier::new(NT));
        let cancel = ctx.cancel.clone();
        let mut handles = Vec::new();
        for b in bufs.clone() {
            let bar = barrier.clone();
            let cancel = cancel.clone();
            handles.push(std::thread::spawn(move || {
                bar.wait();
                let start = Instant::now();
                let mut bytes = 0u64;
                loop {
                    if cancel.load(std::sync::atomic::Ordering::Relaxed) { break; }
                    seq_read(&b);
                    bytes += PER as u64;
                    if start.elapsed().as_secs_f64() >= MIN_SECS { break; }
                }
                (bytes, start.elapsed().as_secs_f64())
            }));
        }
        let wall_start = Instant::now();
        let mut total = 0u64;
        for h in handles {
            let (bytes, _) = h.join().map_err(|_| UbError::Internal("bandwidth thread panicked".into()))?;
            total += bytes;
        }
        let wall = wall_start.elapsed().as_secs_f64();
        ctx.check_cancel()?;
        ctx.report("bandwidth", 0.99);
        let v = total as f64 / 1e9 / wall;
        let tr = result("bandwidth", "mt_stream_read", "GB/s", v,
            json!({"threads": NT, "buffer_per_thread_bytes": PER, "wall_s": wall, "total_bytes": total}));
        ctx.test_done(&tr); m.tests.push(tr);
        drop(bufs);

        // —— 随机访问延迟（指针追逐）——
        // Cache: 1 MiB 循环；RAM: 64 MiB 循环
        for (id, bytes, hops) in [
            ("latency_cache", 1024 * 1024usize, 20_000_000u64),
            ("latency_ram", 64 * 1024 * 1024usize, 5_000_000u64),
        ] {
            ctx.check_cancel()?;
            ctx.report(id, 0.1);
            let buf = chase_cycle(bytes / 64, 0xDEADBEEF);
            // 预热一遍短追逐，排除首轮页错误
            chase(&buf, 100_000);
            let mut samples = Vec::new();
            for round in 0..3 {
                ctx.check_cancel()?;
                let t = Instant::now();
                chase(&buf, hops);
                let ns = t.elapsed().as_nanos() as f64 / hops as f64;
                samples.push(ns);
                ctx.report(id, 0.3 + 0.2 * round as f64);
            }
            let v = median(samples.clone());
            let tr = result(id, "dependent_load_latency", "ns", v,
                json!({"samples_ns": samples, "hops": hops, "working_set_bytes": bytes,
                       "stride_bytes": 64, "statistic": "median"}));
            ctx.test_done(&tr); m.tests.push(tr);
        }

        m.score = scoring::geomean(&m.tests.iter().filter_map(|t| t.score).collect::<Vec<_>>());
        m.extra = json!({"cache_buf_bytes": CACHE_BUF, "ram_buf_bytes": RAM_BUF,
                          "note": "cache tier fits in L2/SLC; ram tier exceeds all caches"});
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_sum_correct() {
        let buf: Vec<u64> = (0..16).collect();
        // XOR of pairwise sums: (0+1)^(2+3)^...^(14+15)
        let expect = (0u64..16).step_by(2).map(|i| i + (i + 1)).fold(0u64, |a, b| a ^ b);
        assert_eq!(seq_read(&buf), expect);
    }

    #[test]
    fn copy_correct() {
        let src = alloc_buf(4096);
        let mut dst = vec![0u64; 512];
        seq_copy(&src, &mut dst);
        assert_eq!(&dst[..], &src[..512]);
    }

    #[test]
    fn chase_cycle_single_cycle() {
        let slots = 1024;
        let buf = chase_cycle(slots, 42);
        // 从 0 出发必须恰好走 slots 步回到 0（单循环覆盖全部槽位）
        let mut idx = 0u64;
        let mut visited = std::collections::HashSet::new();
        for _ in 0..slots {
            visited.insert(idx);
            idx = buf[idx as usize];
        }
        assert_eq!(idx, 0);
        assert_eq!(visited.len(), slots);
    }

    #[test]
    fn write_pattern() {
        let mut buf = vec![0u64; 8];
        seq_write(&mut buf, 7);
        assert_eq!(buf[0], 7);
        assert_ne!(buf[1], buf[0]);
    }
}