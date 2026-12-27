//! Benchmark Scheduler：单 run 工作线程、原子取消、进度/事件分发、结果落库。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::registry::Registry;
use crate::results::{EventSink, ModuleResult, Progress, RunCtx, RunResult};
use crate::{db, scoring, ALGO_VERSION, SCHEMA_VERSION, UB_VERSION};

pub fn now_iso8601() -> String {
    // UTC ISO8601，纯算法（civil-from-days），跨平台无 libc 依赖
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant civil_from_days
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, h, mi, s)
}

pub struct RunControl {
    pub run_id: u64,
    pub cancel: Arc<AtomicBool>,
    pub progress: Arc<Mutex<Progress>>,
    pub join: Option<JoinHandle<()>>,
}

pub struct SchedulerState {
    pub current: Option<RunControl>,
    /// 内存中最近一次结果（DB 中持久保存全部历史）
    pub last_result: Option<RunResult>,
}

/// 校验请求并返回 (模块序列, 各模块计划)
pub fn validate_request(reg: &Registry, req: &Value) -> Result<Vec<(String, Vec<String>)>> {
    let modules = req.get("modules").and_then(|v| v.as_array())
        .ok_or_else(|| UbError::InvalidArg("missing 'modules' array".into()))?;
    if modules.is_empty() {
        return Err(UbError::InvalidArg("'modules' must not be empty".into()));
    }
    let mut plan = Vec::new();
    for mv in modules {
        let id = mv.as_str().ok_or_else(|| UbError::InvalidArg("module id must be string".into()))?;
        let m = reg.get(id)?;
        if !m.available() {
            // 提前触发 Unsupported 错误信息
            let _ = m.plan(&req.get(id).cloned().unwrap_or(json!({})))?;
            return Err(UbError::Unsupported(format!("module '{id}' not available in this build")));
        }
        let cfg = req.get(id).cloned().unwrap_or(json!({}));
        if id == "ai" {
            validate_ai_config(&cfg)?;
        }
        if id == "storage" {
            if let Some(sz) = cfg.get("test_size_mb").and_then(|v| v.as_u64()) {
                if !(16..=4096).contains(&sz) {
                    return Err(UbError::InvalidArg("storage.test_size_mb must be 16..4096".into()));
                }
            }
        }
        plan.push((id.to_string(), m.plan(&cfg)?));
    }
    Ok(plan)
}

fn validate_ai_config(cfg: &Value) -> Result<()> {
    let path = cfg.get("model_path").and_then(|v| v.as_str())
        .ok_or_else(|| UbError::InvalidArg("ai.model_path is required".into()))?;
    if !std::path::Path::new(path).is_file() {
        return Err(UbError::Model(format!("model file not found: {path}")));
    }
    if let Some(t) = cfg.get("threads").and_then(|v| v.as_u64()) {
        if !(1..=256).contains(&t) {
            return Err(UbError::InvalidArg("ai.threads must be 1..256".into()));
        }
    }
    if let Some(b) = cfg.get("backend").and_then(|v| v.as_str()) {
        if b != "cpu" && b != "metal" {
            return Err(UbError::InvalidArg("ai.backend must be 'cpu' or 'metal'".into()));
        }
    }
    if let Some(s) = cfg.get("sustained_secs").and_then(|v| v.as_u64()) {
        if !(5..=3600).contains(&s) {
            return Err(UbError::InvalidArg("ai.sustained_secs must be 5..3600".into()));
        }
    }
    Ok(())
}

/// 在 DB 中登记 run 并启动工作线程。db 与 state 由调用方（ffi::UbHandle）持有。
pub fn start_run(
    req: Value,
    device: Value,
    db_conn: Arc<Mutex<rusqlite::Connection>>,
    state: Arc<Mutex<SchedulerState>>,
    sink: EventSink,
) -> Result<u64> {
    let is_v2 = req.get("protocol").and_then(|v| v.as_str()) == Some(crate::ubs1::PROTOCOL_ID);
    let reg = if is_v2 { Registry::builtin_v2() } else { Registry::builtin() };
    let plan = validate_request(&reg, &req)?;
    let total_tests: usize = plan.iter().map(|(_, t)| t.len()).sum();
    let algo = if is_v2 { crate::ubs1::ALGO_VERSION_V2 } else { crate::ALGO_VERSION };

    // 先检查 Busy，再登记 DB，避免产生孤儿 run 记录
    {
        let st = state.lock().unwrap();
        if let Some(cur) = &st.current {
            let running = cur.progress.lock().unwrap().status == "running";
            if running { return Err(UbError::Busy); }
        }
    }

    let started_at = now_iso8601();
    let run_id = {
        let conn = db_conn.lock().unwrap();
        db::insert_run_start_algo(&conn, &started_at, &device, &req, algo)?
    };

    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress {
        run_id, status: "running".into(), module: String::new(),
        test: String::new(), progress: 0.0, message: String::new(),
    }));

    let cancel_w = cancel.clone();
    let progress_w = progress.clone();
    let req_w = req.clone();
    let device_w = device.clone();
    let state_w = state.clone();
    let join = std::thread::Builder::new()
        .name(format!("ub-run-{run_id}"))
        .spawn(move || {
            let result = execute_run(run_id, &req_w, device_w.clone(), &plan, total_tests,
                                     cancel_w.clone(), progress_w.clone(), sink, &started_at, is_v2);
            let mut run_result = match result {
                Ok(r) => r,
                Err(e) => {
                    // execute_run 内部已尽量构造部分结果；这里兜底
                    let mut r = empty_result(run_id, device_w, req_w, &started_at);
                    r.status = if e.code() == 4 { "cancelled".into() } else { "failed".into() };
                    r.warnings.push(format!("{e}"));
                    r
                }
            };
            run_result.finished_at = Some(now_iso8601());
            {
                let mut p = progress_w.lock().unwrap();
                p.status = run_result.status.clone();
                p.progress = if run_result.status == "completed" { 1.0 } else { p.progress };
            }
            let final_status = run_result.status.clone();
            if let Ok(conn) = db_conn.lock() {
                let _ = db::finish_run(&conn, run_id, &run_result);
            }
            if let Ok(mut st) = state_w.lock() {
                st.last_result = Some(run_result);
            }
            sink.emit(&json!({"type": "run_done", "run_id": run_id, "status": final_status}));
        })
        .map_err(|e| UbError::Internal(format!("spawn: {e}")))?;

    let mut st = state.lock().unwrap();
    st.current = Some(RunControl { run_id, cancel, progress, join: Some(join) });
    Ok(run_id)
}

fn empty_result(run_id: u64, device: Value, req: Value, started_at: &str) -> RunResult {
    let is_v2 = req.get("protocol").and_then(|v| v.as_str()) == Some(crate::ubs1::PROTOCOL_ID);
    RunResult {
        schema_version: if is_v2 { 2 } else { SCHEMA_VERSION },
        protocol_id: if is_v2 { crate::ubs1::PROTOCOL_ID.into() } else { "legacy-0.1".into() },
        score_schema_id: if is_v2 { crate::ubs1::SCORE_SCHEMA_ID.into() } else { "legacy-0.1".into() },
        reference_profile_id: if is_v2 { Some(crate::ubs1::profile().id.clone()) } else { None },
        ub_version: UB_VERSION.into(),
        algo_version: if is_v2 { crate::ubs1::ALGO_VERSION_V2 } else { ALGO_VERSION },
        run_id, status: "failed".into(),
        started_at: started_at.into(), finished_at: None,
        device, request: req, modules: vec![], scores: json!({}), warnings: vec![],
    }
}

fn execute_run(
    run_id: u64, req: &Value, device: Value,
    plan: &[(String, Vec<String>)], total_tests: usize,
    cancel: Arc<AtomicBool>, progress: Arc<Mutex<Progress>>,
    sink: EventSink, started_at: &str, is_v2: bool,
) -> Result<RunResult> {
    let reg = if is_v2 { Registry::builtin_v2() } else { Registry::builtin() };
    let mut result = empty_result(run_id, device, req.clone(), started_at);
    result.status = "running".into();
    let mut done_before = 0usize;
    let mut failed = false;

    for (module_id, tests) in plan {
        if cancel.load(Ordering::Relaxed) { break; }
        let cfg = req.get(module_id).cloned().unwrap_or(json!({}));
        let mut ctx = RunCtx {
            run_id, module: module_id.clone(), cancel: cancel.clone(), sink,
            progress: progress.clone(),
            plan: (done_before, total_tests), done_in_module: 0, last_emit: None,
        };
        let m = reg.get(module_id)?;
        match m.run(&mut ctx, &cfg) {
            Ok(mr) => {
                done_before += tests.len();
                result.modules.push(mr);
            }
            Err(UbError::Cancelled) => {
                // 保留已完成模块结果
                let mut mr = ModuleResult::new(module_id, "partial");
                mr.status = "cancelled".into();
                result.modules.push(mr);
                break;
            }
            Err(e) => {
                failed = true;
                let mut mr = ModuleResult::new(module_id, "error");
                mr.status = "failed".into();
                mr.warnings.push(format!("{e}"));
                sink.emit(&json!({"type": "error", "run_id": run_id,
                                   "module": module_id, "message": format!("{e}")}));
                result.warnings.push(format!("{module_id}: {e}"));
                done_before += tests.len();
                result.modules.push(mr);
                // 单模块失败不中断其余模块
            }
        }
    }

    result.status = if cancel.load(Ordering::Relaxed) { "cancelled".into() }
        else if failed { "completed_with_errors".into() }
        else { "completed".into() };
    result.scores = if is_v2 { compute_scores_v2(&result.modules, req) } else { compute_scores(&result.modules) };
    Ok(result)
}

/// UBS-1.0：模块分来自加权几何平均（模块内计算）；
/// Overall v1 仅当 CPU/Memory/Storage/AI-CPU 四模块全部有效；加速后端独立记录。
fn compute_scores_v2(modules: &[ModuleResult], req: &Value) -> Value {
    let mut scores = serde_json::Map::new();
    let get = |id: &str| modules.iter().find(|m| m.id == id && m.status == "completed").and_then(|m| m.score);
    let ai_backend = req.get("ai").and_then(|a| a.get("backend")).and_then(|b| b.as_str()).unwrap_or("cpu");
    let ai_score = get("ai");
    let (ai_cpu, ai_accel) = if ai_backend == "cpu" { (ai_score, None) } else { (None, ai_score) };
    for id in ["cpu", "memory", "storage"] {
        if let Some(s) = get(id) { scores.insert(id.into(), json!(s)); }
    }
    if let Some(s) = ai_cpu { scores.insert("ai".into(), json!(s)); }
    if let Some(s) = ai_accel {
        scores.insert(format!("ai_accel_{ai_backend}"), json!(s));
    }
    if let Some(ai) = modules.iter().find(|m| m.id == "ai") {
        scores.insert("ai_detail".into(), ai.subscores.clone());
    }
    let overall = crate::ubs1::overall_v1(get("cpu"), get("memory"), get("storage"), ai_cpu);
    let mut out = json!({
        "modules": scores,
        "overall_v1": overall,
        "overall_v1_requirements": "cpu+memory+storage+ai(cpu) all valid; accel backends excluded",
        "scoring": crate::ubs1::scoring_snapshot(),
    });
    if overall.is_none() {
        out["overall_v1_note"] = json!(
            if !crate::ubs1::profile().frozen() { "reference profile not frozen — official scores pending" }
            else if ai_backend != "cpu" { "AI accel backend run: overall_v1 not applicable (AI-CPU required)" }
            else { "one or more required modules invalid/missing" });
    }
    out
}

fn compute_scores(modules: &[ModuleResult]) -> Value {
    let mut scores = serde_json::Map::new();
    let mut module_scores = Vec::new();
    for m in modules {
        if let Some(s) = m.score {
            scores.insert(m.id.clone(), json!(s));
            module_scores.push(s);
        }
        if m.id == "ai" && m.subscores.get("overall").is_some() {
            scores.insert("ai_detail".into(), m.subscores.clone());
        }
    }
    let total = scoring::geomean(&module_scores);
    json!({"modules": scores, "total": total,
            "scoring": scoring::constants_json()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_rejects_bad_requests() {
        let reg = Registry::builtin();
        assert!(validate_request(&reg, &json!({})).is_err());
        assert!(validate_request(&reg, &json!({"modules": []})).is_err());
        assert!(validate_request(&reg, &json!({"modules": ["nope"]})).is_err());
        assert!(validate_request(&reg, &json!({"modules": ["gpu"]})).is_err());
        assert!(validate_request(&reg, &json!({"modules": ["cpu"]})).is_ok());
        // ai 缺 model_path
        assert!(validate_request(&reg, &json!({"modules": ["ai"], "ai": {}})).is_err());
    }

    #[test]
    fn iso8601_format() {
        let s = now_iso8601();
        assert_eq!(s.len(), 20);
        assert!(s.ends_with('Z'));
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[10..11], "T");
    }
}