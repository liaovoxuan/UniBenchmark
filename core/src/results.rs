//! 统一结果数据结构（JSON Schema 见 docs/RESULT_SCHEMA.md）
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::error::{Result, UbError};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestResult {
    pub id: String,
    pub metric: String,
    pub value: f64,
    pub unit: String,
    pub score: Option<f64>,
    /// 完整原始测量数据（重复轮次、计时、样本等），必须保留
    pub raw: Value,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleResult {
    pub id: String,
    pub status: String, // completed | cancelled | failed | skipped
    pub backend: String,
    pub tests: Vec<TestResult>,
    pub score: Option<f64>,
    pub subscores: Value,
    pub extra: Value,
    pub warnings: Vec<String>,
}

impl ModuleResult {
    pub fn new(id: &str, backend: &str) -> Self {
        Self {
            id: id.into(), status: "completed".into(), backend: backend.into(),
            tests: vec![], score: None, subscores: json!({}), extra: json!({}), warnings: vec![],
        }
    }
}

fn legacy_id() -> String { "legacy-0.1".into() }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub schema_version: u32,
    #[serde(default = "legacy_id")]
    pub protocol_id: String,
    #[serde(default = "legacy_id")]
    pub score_schema_id: String,
    #[serde(default)]
    pub reference_profile_id: Option<String>,
    pub ub_version: String,
    pub algo_version: u32,
    pub run_id: u64,
    pub status: String, // running | completed | cancelled | failed
    pub started_at: String,
    pub finished_at: Option<String>,
    pub device: Value,
    pub request: Value,
    pub modules: Vec<ModuleResult>,
    pub scores: Value,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    pub run_id: u64,
    pub status: String,
    pub module: String,
    pub test: String,
    pub progress: f64,
    pub message: String,
}

/// 事件回调（从工作线程触发；UI 侧负责切主线程）
#[derive(Clone, Copy)]
pub struct EventSink {
    pub cb: Option<unsafe extern "C" fn(*mut libc::c_void, *const libc::c_char)>,
    pub user: *mut libc::c_void,
}
unsafe impl Send for EventSink {}
unsafe impl Sync for EventSink {}

impl EventSink {
    pub fn emit(&self, v: &Value) {
        if let Some(cb) = self.cb {
            if let Ok(s) = serde_json::to_string(v) {
                if let Ok(cs) = std::ffi::CString::new(s) {
                    unsafe { cb(self.user, cs.as_ptr()) };
                }
            }
        }
    }
}

/// 测试执行上下文：取消检查 + 进度/事件上报
pub struct RunCtx {
    pub run_id: u64,
    pub module: String,
    pub cancel: Arc<AtomicBool>,
    pub sink: EventSink,
    pub progress: Arc<Mutex<Progress>>,
    /// (已完成测试数, 计划测试总数) — 用于折算整体进度
    pub plan: (usize, usize),
    pub done_in_module: usize,
    pub last_emit: Option<std::time::Instant>,
}

impl RunCtx {
    #[inline]
    pub fn check_cancel(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(UbError::Cancelled)
        } else {
            Ok(())
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// frac: 当前测试内进度 0..1。事件节流至 ~20Hz，进度状态始终更新。
    pub fn report(&mut self, test: &str, frac: f64) {
        let overall = (self.plan.0 as f64 + self.done_in_module as f64 + frac.clamp(0.0, 1.0))
            / self.plan.1.max(1) as f64;
        {
            let mut p = self.progress.lock().unwrap();
            p.module = self.module.clone();
            p.test = test.into();
            p.progress = overall.min(1.0);
            p.status = "running".into();
        }
        let now = std::time::Instant::now();
        let should_emit = match self.last_emit {
            Some(t) => now.duration_since(t).as_millis() >= 50,
            None => true,
        };
        if should_emit {
            self.last_emit = Some(now);
            self.sink.emit(&json!({
                "type": "progress", "run_id": self.run_id, "module": self.module,
                "test": test, "phase": "running", "progress": overall.min(1.0), "message": ""
            }));
        }
    }

    pub fn test_done(&mut self, t: &TestResult) {
        self.done_in_module += 1;
        self.sink.emit(&json!({
            "type": "test_done", "run_id": self.run_id, "module": self.module,
            "test": t.id, "score": t.score, "value": t.value, "unit": t.unit
        }));
    }

    pub fn warn(&self, msg: &str) {
        self.sink.emit(&json!({
            "type": "warning", "run_id": self.run_id, "module": self.module, "message": msg
        }));
    }
}

pub fn now_iso() -> String {
    crate::scheduler::now_iso8601()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token() {
        let cancel = Arc::new(AtomicBool::new(false));
        let ctx = RunCtx {
            run_id: 1, module: "cpu".into(), cancel: cancel.clone(),
            sink: EventSink { cb: None, user: std::ptr::null_mut() },
            progress: Arc::new(Mutex::new(Progress::default())),
            plan: (0, 6), done_in_module: 0, last_emit: None,
        };
        assert!(ctx.check_cancel().is_ok());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(ctx.check_cancel().unwrap_err().code(), 4);
    }

    #[test]
    fn progress_math() {
        let mut ctx = RunCtx {
            run_id: 1, module: "cpu".into(), cancel: Arc::new(AtomicBool::new(false)),
            sink: EventSink { cb: None, user: std::ptr::null_mut() },
            progress: Arc::new(Mutex::new(Progress::default())),
            plan: (2, 10), done_in_module: 1, last_emit: None,
        };
        ctx.report("t", 0.5);
        let p = ctx.progress.lock().unwrap();
        assert!((p.progress - 0.35).abs() < 1e-9);
    }
}