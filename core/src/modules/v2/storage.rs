//! UBP-1.0 Storage：1MiB 顺序块 / 4KiB 随机块 / QD1 / 256MiB 临时文件。
//! 计分项：seq_read / seq_write / rand_read_iops / rand_write_iops 各 25%。
//! Durable Write Benchmark（逐次 F_FULLFSYNC）独立记录，不计分、不与普通随机写混合。
//! 3 次独立测量（每次新临时文件）；单次写入 ≈262MiB，总 ≈786MiB ≤ 1GiB。
use std::time::Instant;

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx};
use crate::modules::storage::{percentile, xorshift, TempFile};
use crate::platform::{AlignedBuf, IoMode, TestFile};
use super::{module_score, result, unscored};

const N_MEASURE: usize = 3;
const SIZE_MB: usize = 256;
const CHUNK: usize = 1024 * 1024;
const RAND_BLOCK: usize = 4096;
const N_RAND_READ: u32 = 4096;
const N_RAND_WRITE: u32 = 1024;
const N_DURABLE: u32 = 512;

struct OneMeasurement {
    seq_write_mbps: f64,
    seq_read_mbps: f64,
    rand_read_iops: f64,
    rand_write_iops: f64,
    durable_iops: f64,
    rand_read_lat_p50_us: f64,
    rand_read_lat_p99_us: f64,
    detail: Value,
}

fn one_measurement(ctx: &mut RunCtx, dir: &std::path::Path, frac: f64) -> Result<OneMeasurement> {
    let path = dir.join(format!("ub_ubp1_{}_{}.tmp", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let _guard = TempFile { path: path.clone() };

    let chunk = AlignedBuf::new(CHUNK, 0xA5);
    let f = TestFile::create(&path, IoMode::NoCache)?;
    let cache_mode = f.cache_mode_name();

    // 顺序写（末尾一次持久化）
    let t = Instant::now();
    for i in 0..SIZE_MB {
        ctx.check_cancel()?;
        f.write_at((i * CHUNK) as u64, chunk.as_slice())?;
        if i % 32 == 0 { ctx.report("seq_write", frac + 0.1 * i as f64 / SIZE_MB as f64); }
    }
    f.flush()?;
    let seq_write_mbps = (SIZE_MB * CHUNK) as f64 / 1e6 / t.elapsed().as_secs_f64();

    // 顺序读（校验）
    ctx.check_cancel()?;
    let mut rbuf = AlignedBuf::new(CHUNK, 0);
    let mut checksum = 0u64;
    let t = Instant::now();
    for i in 0..SIZE_MB {
        ctx.check_cancel()?;
        f.read_at((i * CHUNK) as u64, rbuf.as_mut_slice())?;
        checksum = checksum.wrapping_add(rbuf.as_slice()[0] as u64);
        if i % 32 == 0 { ctx.report("seq_read", frac + 0.1 + 0.1 * i as f64 / SIZE_MB as f64); }
    }
    let seq_read_mbps = (SIZE_MB * CHUNK) as f64 / 1e6 / t.elapsed().as_secs_f64();
    if checksum != 0xA5 * SIZE_MB as u64 {
        return Err(UbError::Internal("storage readback checksum mismatch".into()));
    }

    let blocks = (SIZE_MB * 1024 * 1024 / RAND_BLOCK) as u64;
    let mut rng = 0x5EED1234ABCDEFu64;
    let mut block = AlignedBuf::new(RAND_BLOCK, 0);

    // 随机读 QD1
    let mut lat = Vec::with_capacity(N_RAND_READ as usize);
    let t_all = Instant::now();
    for i in 0..N_RAND_READ {
        ctx.check_cancel()?;
        let off = (xorshift(&mut rng) % blocks) * RAND_BLOCK as u64;
        let t = Instant::now();
        f.read_at(off, block.as_mut_slice())?;
        lat.push(t.elapsed().as_secs_f64() * 1e6);
        if i % 512 == 0 { ctx.report("rand_read_iops", frac + 0.2 + 0.15 * i as f64 / N_RAND_READ as f64); }
    }
    let rand_read_iops = N_RAND_READ as f64 / t_all.elapsed().as_secs_f64();
    let mut sorted = lat.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = percentile(&sorted, 0.5);
    let p99 = percentile(&sorted, 0.99);

    // 普通随机写 QD1（no-cache，末尾一次持久化；非逐次 sync）
    let wblock = AlignedBuf::new(RAND_BLOCK, 0x5A);
    let mut wlat = Vec::with_capacity(N_RAND_WRITE as usize);
    let t_all = Instant::now();
    for i in 0..N_RAND_WRITE {
        ctx.check_cancel()?;
        let off = (xorshift(&mut rng) % blocks) * RAND_BLOCK as u64;
        let t = Instant::now();
        f.write_at(off, wblock.as_slice())?;
        wlat.push(t.elapsed().as_secs_f64() * 1e6);
        if i % 128 == 0 { ctx.report("rand_write_iops", frac + 0.35 + 0.15 * i as f64 / N_RAND_WRITE as f64); }
    }
    f.flush()?;
    let rand_write_iops = N_RAND_WRITE as f64 / t_all.elapsed().as_secs_f64();

    // Durable Write Benchmark（逐次 F_FULLFSYNC，独立命名，不计分）
    let mut dlat = Vec::with_capacity(N_DURABLE as usize);
    let t_all = Instant::now();
    for i in 0..N_DURABLE {
        ctx.check_cancel()?;
        let off = (xorshift(&mut rng) % blocks) * RAND_BLOCK as u64;
        let t = Instant::now();
        f.write_at(off, wblock.as_slice())?;
        f.flush()?;
        dlat.push(t.elapsed().as_secs_f64() * 1e6);
        if i % 64 == 0 { ctx.report("durable_write", frac + 0.5 + 0.16 * i as f64 / N_DURABLE as f64); }
    }
    let durable_iops = N_DURABLE as f64 / t_all.elapsed().as_secs_f64();
    let mut dsorted = dlat.clone();
    dsorted.sort_by(|a, b| a.partial_cmp(b).unwrap());

    Ok(OneMeasurement {
        seq_write_mbps, seq_read_mbps, rand_read_iops, rand_write_iops, durable_iops,
        rand_read_lat_p50_us: p50, rand_read_lat_p99_us: p99,
        detail: json!({
            "rand_read_lat_us_all": lat, "rand_write_lat_us_all": wlat,
            "durable_lat_us_all": dlat,
            "durable_lat_p50_us": percentile(&dsorted, 0.5),
            "durable_lat_p99_us": percentile(&dsorted, 0.99),
            "written_mb": SIZE_MB + (N_RAND_WRITE as usize * RAND_BLOCK + N_DURABLE as usize * RAND_BLOCK) / 1048576,
            "cache_mode": cache_mode,
        }),
    })
}

pub struct StorageV2;

impl crate::registry::BenchmarkModule for StorageV2 {
    fn id(&self) -> &'static str { "storage" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["seq_write", "seq_read", "rand_read_iops", "rand_write_iops", "durable_write"]
            .iter().map(|s| s.to_string()).collect())
    }

    fn run(&self, ctx: &mut RunCtx, cfg: &Value) -> Result<ModuleResult> {
        let dir = cfg.get("dir").and_then(|v| v.as_str())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        if !dir.is_dir() {
            return Err(UbError::InvalidArg(format!("storage dir not found: {}", dir.display())));
        }
        let mut m = ModuleResult::new("storage", "ubp1-no-cache-QD1");

        // 3 次独立测量（每次新文件），收集后统一统计
        let mut runs: Vec<OneMeasurement> = Vec::new();
        for i in 0..N_MEASURE {
            ctx.check_cancel()?;
            let frac = i as f64 / N_MEASURE as f64 * 0.66;
            runs.push(one_measurement(ctx, &dir, frac)?);
        }
        let details: Vec<Value> = runs.iter().map(|r| r.detail.clone()).collect();

        let mut mk = |id: &str, metric: &str, unit: &str, vals: Vec<f64>, extra: Value| -> Result<()> {
            let s = crate::ubs1::measure_stats(&vals)
                .ok_or_else(|| UbError::Internal(format!("no valid samples {id}")))?;
            let t = result("storage", id, metric, unit, &s, extra);
            ctx.test_done(&t); m.tests.push(t);
            Ok(())
        };
        mk("seq_write", "sequential_write", "MB/s",
            runs.iter().map(|r| r.seq_write_mbps).collect(),
            json!({"chunk_bytes": CHUNK, "file_mb": SIZE_MB, "final_sync": true, "runs": details}))?;
        mk("seq_read", "sequential_read", "MB/s",
            runs.iter().map(|r| r.seq_read_mbps).collect(),
            json!({"chunk_bytes": CHUNK, "verified": true}))?;
        mk("rand_read_iops", "random_read_4k_QD1", "IOPS",
            runs.iter().map(|r| r.rand_read_iops).collect(),
            json!({"ops": N_RAND_READ, "block_bytes": RAND_BLOCK, "qd": 1}))?;
        mk("rand_write_iops", "random_write_4k_QD1", "IOPS",
            runs.iter().map(|r| r.rand_write_iops).collect(),
            json!({"ops": N_RAND_WRITE, "block_bytes": RAND_BLOCK, "qd": 1,
                   "per_op_sync": false, "final_sync": true}))?;

        // Durable Write Benchmark：独立记录，不计分
        let ds = crate::ubs1::measure_stats(&runs.iter().map(|r| r.durable_iops).collect::<Vec<_>>()).unwrap();
        let dt = unscored("durable_write_iops", "Durable Write Benchmark (per-op F_FULLFSYNC)", "IOPS",
            ds["median"].as_f64().unwrap(), json!({"stats": ds, "ops": N_DURABLE, "scored": false}));
        ctx.test_done(&dt); m.tests.push(dt);
        // 随机读延迟：原始指标记录，不计分
        let ls = crate::ubs1::measure_stats(&runs.iter().map(|r| r.rand_read_lat_p50_us).collect::<Vec<_>>()).unwrap();
        let lt = unscored("rand_read_lat_p50", "random_read_latency_p50", "us",
            ls["median"].as_f64().unwrap(), json!({"stats": ls,
                "p99_samples": runs.iter().map(|r| r.rand_read_lat_p99_us).collect::<Vec<_>>(), "scored": false}));
        ctx.test_done(&lt); m.tests.push(lt);

        m.score = module_score(&m);
        m.extra = json!({
            "protocol": "UBP-1.0", "measurements": N_MEASURE,
            "cache_mode": format!("{}; durable=per-op flush", crate::platform::TestFile::create(
                &dir.join(format!("ub_mode_probe_{}.tmp", std::process::id())), IoMode::NoCache)
                .map(|f| { let n = f.cache_mode_name(); std::fs::remove_file(dir.join(format!("ub_mode_probe_{}.tmp", std::process::id()))).ok(); n })
                .unwrap_or("unknown")),
            "file_mb": SIZE_MB, "seq_chunk_bytes": CHUNK, "rand_block_bytes": RAND_BLOCK, "qd": 1,
            "written_mb_per_measurement": 262, "written_mb_total": 262 * N_MEASURE,
            "temp_files_deleted": true,
        });
        if !crate::ubs1::profile().frozen() {
            m.warnings.push("reference profile not frozen: scores pending (raw measurements valid)".into());
        }
        Ok(m)
    }
}