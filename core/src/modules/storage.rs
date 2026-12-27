//! Storage Benchmark：顺序读/写、随机读/写 IOPS、延迟。
//! 使用受控大小临时文件（默认 256 MiB，随机写仅 4 MiB 且逐次持久化），测试后必定删除。
//! macOS 使用 F_NOCACHE 绕过页缓存、F_FULLFSYNC 保证真实落盘。
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::time::Instant;

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::scoring;

const CHUNK: usize = 1024 * 1024; // 1 MiB
const RAND_BLOCK: usize = 4096;  // 4 KiB

#[cfg(target_os = "macos")]
pub(crate) fn set_nocache(f: &File) {
    use std::os::unix::io::AsRawFd;
    unsafe { libc::fcntl(f.as_raw_fd(), libc::F_NOCACHE, 1); }
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn set_nocache(_f: &File) {}

#[cfg(target_os = "macos")]
pub(crate) fn full_fsync(f: &File) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_FULLFSYNC) } == -1 {
        f.sync_all()
    } else { Ok(()) }
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn full_fsync(f: &File) -> std::io::Result<()> { f.sync_all() }

pub(crate) fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() { return 0.0; }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx]
}

pub(crate) fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13; *state ^= *state >> 7; *state ^= *state << 17;
    *state
}

/// 临时文件守卫：无论正常结束、出错还是取消，都删除测试文件
pub(crate) struct TempFile { pub(crate) path: std::path::PathBuf }
impl Drop for TempFile {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.path); }
}

fn result(id: &str, metric: &str, unit: &str, value: f64, raw: Value) -> TestResult {
    TestResult {
        id: id.into(), metric: metric.into(), value, unit: unit.into(),
        score: Some(scoring::score_value("storage", id, value).unwrap_or(0.0)),
        raw, warnings: vec![],
    }
}

pub struct StorageModule;

impl crate::registry::BenchmarkModule for StorageModule {
    fn id(&self) -> &'static str { "storage" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["seq_write", "seq_read", "rand_read_iops", "rand_write_iops", "rand_read_lat"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, cfg: &Value) -> Result<ModuleResult> {
        let size_mb = cfg.get("test_size_mb").and_then(|v| v.as_u64()).unwrap_or(256)
            .clamp(16, 4096) as usize;
        let dir = cfg.get("dir").and_then(|v| v.as_str())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        if !dir.is_dir() {
            return Err(UbError::InvalidArg(format!("storage dir not found: {}", dir.display())));
        }
        let path = dir.join(format!("ub_bench_{}_{}.tmp", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _guard = TempFile { path: path.clone() };
        let mut m = ModuleResult::new("storage",
            if cfg!(target_os = "macos") { "posix+F_NOCACHE+F_FULLFSYNC" } else { "posix+fsync" });
        m.extra = json!({"test_file": path.display().to_string(), "test_size_mb": size_mb,
                          "total_written_mb": size_mb + 4, "file_deleted_after_test": true});

        let chunk = vec![0xA5u8; CHUNK];

        // 1. 顺序写（含最终持久化）
        ctx.report("seq_write", 0.0);
        let mut f = OpenOptions::new().create_new(true).write(true).read(true).open(&path)?;
        set_nocache(&f);
        let t = Instant::now();
        let mut written = 0usize;
        for i in 0..size_mb {
            ctx.check_cancel()?;
            f.write_all(&chunk)?;
            written += CHUNK;
            if i % 16 == 0 { ctx.report("seq_write", i as f64 / size_mb as f64); }
        }
        full_fsync(&f)?;
        let write_secs = t.elapsed().as_secs_f64();
        let v = written as f64 / 1e6 / write_secs;
        let tr = result("seq_write", "sequential_write", "MB/s", v,
            json!({"bytes": written, "secs": write_secs, "chunk_bytes": CHUNK, "durable": true}));
        ctx.test_done(&tr); m.tests.push(tr);

        // 2. 顺序读
        ctx.check_cancel()?;
        ctx.report("seq_read", 0.0);
        f.seek(SeekFrom::Start(0))?;
        let mut rbuf = vec![0u8; CHUNK];
        let t = Instant::now();
        let mut read_bytes = 0usize;
        let mut checksum = 0u64;
        for i in 0..size_mb {
            ctx.check_cancel()?;
            f.read_exact(&mut rbuf)?;
            checksum = checksum.wrapping_add(rbuf[0] as u64);
            read_bytes += CHUNK;
            if i % 16 == 0 { ctx.report("seq_read", i as f64 / size_mb as f64); }
        }
        let read_secs = t.elapsed().as_secs_f64();
        if checksum != 0xA5 * size_mb as u64 {
            return Err(UbError::Internal("storage readback checksum mismatch".into()));
        }
        let v = read_bytes as f64 / 1e6 / read_secs;
        let tr = result("seq_read", "sequential_read", "MB/s", v,
            json!({"bytes": read_bytes, "secs": read_secs, "chunk_bytes": CHUNK, "verified": true}));
        ctx.test_done(&tr); m.tests.push(tr);

        // 3. 随机读 IOPS（4096 × 4KiB，种子确定性随机偏移）
        ctx.check_cancel()?;
        let blocks = (size_mb * 1024 * 1024 / RAND_BLOCK) as u64;
        let mut rng = 0x5EED1234ABCDEFu64;
        let mut block = vec![0u8; RAND_BLOCK];
        let n_read = 4096u32;
        let mut lat_us = Vec::with_capacity(n_read as usize);
        let t_all = Instant::now();
        for i in 0..n_read {
            ctx.check_cancel()?;
            let off = (xorshift(&mut rng) % blocks) * RAND_BLOCK as u64;
            let t = Instant::now();
            f.seek(SeekFrom::Start(off))?;
            f.read_exact(&mut block)?;
            lat_us.push(t.elapsed().as_secs_f64() * 1e6);
            if i % 256 == 0 { ctx.report("rand_read_iops", i as f64 / n_read as f64); }
        }
        let read_wall = t_all.elapsed().as_secs_f64();
        let mut sorted = lat_us.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let iops = n_read as f64 / read_wall;
        let tr = result("rand_read_iops", "random_read_4k", "IOPS", iops,
            json!({"ops": n_read, "wall_s": read_wall, "block_bytes": RAND_BLOCK,
                   "lat_us_p50": percentile(&sorted, 0.5), "lat_us_p99": percentile(&sorted, 0.99),
                   "lat_us_all": lat_us}));
        ctx.test_done(&tr); m.tests.push(tr);

        // 4. 随机写 IOPS（1024 × 4KiB，每次 F_FULLFSYNC 真实持久化；总写入仅 4 MiB）
        ctx.check_cancel()?;
        let n_write = 1024u32;
        let mut wlat_us = Vec::with_capacity(n_write as usize);
        let wblock = vec![0x5Au8; RAND_BLOCK];
        let t_all = Instant::now();
        for i in 0..n_write {
            ctx.check_cancel()?;
            let off = (xorshift(&mut rng) % blocks) * RAND_BLOCK as u64;
            let t = Instant::now();
            f.seek(SeekFrom::Start(off))?;
            f.write_all(&wblock)?;
            full_fsync(&f)?;
            wlat_us.push(t.elapsed().as_secs_f64() * 1e6);
            if i % 64 == 0 { ctx.report("rand_write_iops", i as f64 / n_write as f64); }
        }
        let write_wall = t_all.elapsed().as_secs_f64();
        let mut wsorted = wlat_us.clone();
        wsorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let wiops = n_write as f64 / write_wall;
        let tr = result("rand_write_iops", "random_write_4k_sync", "IOPS", wiops,
            json!({"ops": n_write, "wall_s": write_wall, "block_bytes": RAND_BLOCK,
                   "durable_per_op": true,
                   "lat_us_p50": percentile(&wsorted, 0.5), "lat_us_p99": percentile(&wsorted, 0.99),
                   "lat_us_all": wlat_us}));
        ctx.test_done(&tr); m.tests.push(tr);

        // 5. 随机读延迟指标（复用第 3 项原始样本的 p50，独立计分）
        let lat_p50 = percentile(&sorted, 0.5);
        let tr = result("rand_read_lat", "random_read_latency_p50", "us", lat_p50,
            json!({"source": "rand_read_iops samples", "p50_us": lat_p50,
                   "p99_us": percentile(&sorted, 0.99), "mean_us":
                   lat_us.iter().sum::<f64>() / lat_us.len() as f64}));
        ctx.test_done(&tr); m.tests.push(tr);

        m.score = scoring::geomean(&m.tests.iter().filter_map(|t| t.score).collect::<Vec<_>>());
        Ok(m)
        // _guard 在此析构 → 删除临时文件
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_basic() {
        let v = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&v, 0.5), 3.0);
        assert_eq!(percentile(&v, 0.0), 1.0);
        assert_eq!(percentile(&v, 1.0), 5.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }

    #[test]
    fn xorshift_deterministic() {
        let mut a = 42u64; let mut b = 42u64;
        assert_eq!(xorshift(&mut a), xorshift(&mut b));
    }

    #[test]
    fn tempfile_cleanup_on_drop() {
        let p = std::env::temp_dir().join(format!("ub_test_{}.tmp", std::process::id()));
        {
            let _g = TempFile { path: p.clone() };
            std::fs::write(&p, b"x").unwrap();
            assert!(p.exists());
        }
        assert!(!p.exists());
    }

    /// 小型真实 IO 冒烟测试（16 MiB，写入量受控）
    #[test]
    fn real_io_small() {
        use crate::registry::BenchmarkModule;
        use crate::results::{EventSink, Progress};
        use std::sync::{Arc, Mutex};
        use std::sync::atomic::AtomicBool;
        let mut ctx = RunCtx {
            run_id: 0, module: "storage".into(), cancel: Arc::new(AtomicBool::new(false)),
            sink: EventSink { cb: None, user: std::ptr::null_mut() },
            progress: Arc::new(Mutex::new(Progress::default())),
            plan: (0, 5), done_in_module: 0, last_emit: None,
        };
        let cfg = json!({"test_size_mb": 16});
        let m = StorageModule.run(&mut ctx, &cfg).unwrap();
        assert_eq!(m.tests.len(), 5);
        assert!(m.tests.iter().all(|t| t.value > 0.0));
        let path = m.extra["test_file"].as_str().unwrap();
        assert!(!std::path::Path::new(path).exists(), "temp file must be deleted");
    }
}