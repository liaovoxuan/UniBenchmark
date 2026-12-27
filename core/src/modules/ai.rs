//! AI Benchmark：LocalAI 统一小模型 + 优化版 llama.cpp。
//! 场景 A single / B multi(10轮保上下文) / C longctx(固定档位) / D sustained。
//! 公平性：同一权重(SHA-256 校验)、固定 Prompt、greedy 采样、固定目标 token 数、
//! 固定预热策略（每场景 1 次 16-token 预热，不计入成绩）；原始数据全部保留。
use std::ffi::{CStr, CString};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::scoring;

#[cfg(target_os = "macos")]
const BUILD_INFO: &str = include_str!("../../../ai/bridge/ub_ai_build_info.json");
#[cfg(target_os = "windows")]
const BUILD_INFO: &str = include_str!("../../../ai/bridge/ub_ai_build_info_win.json");
#[cfg(target_os = "linux")]
const BUILD_INFO: &str = include_str!("../../../ai/bridge/ub_ai_build_info_linux.json");
#[cfg(target_os = "android")]
const BUILD_INFO: &str = include_str!("../../../ai/bridge/ub_ai_build_info_android.json");
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux", target_os = "android")))]
const BUILD_INFO: &str = include_str!("../../../ai/bridge/ub_ai_build_info_linux.json");

/// 引擎系统信息（v2 复用）
pub(crate) fn system_info() -> String {
    unsafe { CStr::from_ptr(ub_ai_system_info()) }.to_string_lossy().to_string()
}

// —— 固定测试 Prompt（算法版本 1，改动必须递增 ALGO_VERSION）——
pub(crate) const SINGLE_PROMPT: &str = "请用简洁的语言解释什么是计算机基准测试，以及它为什么重要。";
const SINGLE_TARGET: i32 = 128;
pub(crate) const MULTI_PROMPTS: [&str; 10] = [
    "你好，请介绍一下你自己。",
    "什么是处理器？",
    "它和显卡有什么区别？",
    "内存的作用是什么？",
    "固态硬盘为什么比机械硬盘快？",
    "什么是人工智能？",
    "机器学习和深度学习有什么关系？",
    "解释一下什么是神经网络。",
    "大语言模型是如何工作的？",
    "总结一下我们刚才聊的内容。",
];
const MULTI_TARGET: i32 = 48;
pub(crate) const LONGCTX_QUESTION: &str = "\n问题：请用一句话概括上文反复出现的内容主题。";
const LONGCTX_FILLER: &str = "人工智能技术正在快速发展，处理器算力不断提升，\
新的模型架构层出不穷，基准测试帮助我们客观衡量硬件与软件的性能表现。\
统一测试算法与数据可以保证不同平台之间的成绩具有可比性。";
const LONGCTX_TARGET: i32 = 32;
const WARMUP_TOKENS: i32 = 16;
const N_CTX: i32 = 8192;

#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub(crate) struct CAiMetrics {
    pub ttft_ms: f64,
    pub prefill_tps: f64,
    pub decode_tps: f64,
    pub total_ms: f64,
    pub prompt_tokens: i32,
    pub gen_tokens: i32,
    pub ctx_used: i32,
    pub mem_bytes: i64,
    pub eos_seen: i32,
}

struct SessionPtr(*mut std::ffi::c_void);
unsafe impl Send for SessionPtr {}

extern "C" {
    fn ub_ai_load(path: *const libc::c_char, threads: i32, use_gpu: i32,
                  n_ctx: i32, err: *mut libc::c_char, errcap: i32) -> *mut std::ffi::c_void;
    fn ub_ai_free(s: *mut std::ffi::c_void);
    fn ub_ai_run(s: *mut std::ffi::c_void, prompt: *const libc::c_char, target: i32,
                 keep: i32, out: *mut CAiMetrics,
                 cancel: Option<extern "C" fn(*mut libc::c_void) -> i32>,
                 user: *mut libc::c_void) -> i32;
    fn ub_ai_reset(s: *mut std::ffi::c_void) -> i32;
    fn ub_ai_n_ctx(s: *mut std::ffi::c_void) -> i32;
    fn ub_ai_chat_template(s: *mut std::ffi::c_void, buf: *mut libc::c_char, cap: i32) -> i32;
    fn ub_ai_count_tokens(s: *mut std::ffi::c_void, text: *const libc::c_char) -> i32;
    fn ub_ai_model_desc(s: *mut std::ffi::c_void, buf: *mut libc::c_char, cap: i32) -> i32;
    fn ub_ai_last_output(s: *mut std::ffi::c_void, buf: *mut libc::c_char, cap: i32) -> i32;
    fn ub_ai_system_info() -> *const libc::c_char;
    fn ub_ai_run_raw(s: *mut std::ffi::c_void, text: *const libc::c_char, target: i32,
                     keep: i32, out: *mut CAiMetrics,
                     cancel: Option<extern "C" fn(*mut libc::c_void) -> i32>,
                     user: *mut libc::c_void) -> i32;
    fn ub_ai_render_chat(s: *mut std::ffi::c_void, roles: *const *const libc::c_char,
                         contents: *const *const libc::c_char, n: i32, add_ass: i32,
                         buf: *mut libc::c_char, cap: i32) -> i32;
    fn ub_ai_meta(s: *mut std::ffi::c_void, key: *const libc::c_char,
                  buf: *mut libc::c_char, cap: i32) -> i32;
}

extern "C" fn cancel_thunk(user: *mut libc::c_void) -> i32 {
    let flag = unsafe { &*(user as *const AtomicBool) };
    if flag.load(Ordering::Relaxed) { 1 } else { 0 }
}

pub(crate) struct Session {
    ptr: SessionPtr,
    cancel: Arc<AtomicBool>,
}

impl Drop for Session {
    fn drop(&mut self) { unsafe { ub_ai_free(self.ptr.0); } }
}

impl Session {
    pub(crate) fn load(path: &str, threads: i32, gpu: bool, cancel: Arc<AtomicBool>) -> Result<Self> {
        let cpath = CString::new(path).map_err(|_| UbError::InvalidArg("path nul".into()))?;
        let mut err = [0 as libc::c_char; 512];
        let p = unsafe {
            ub_ai_load(cpath.as_ptr(), threads, if gpu { 1 } else { 0 }, N_CTX,
                       err.as_mut_ptr(), err.len() as i32)
        };
        if p.is_null() {
            let msg = unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy().to_string();
            return Err(UbError::Model(msg));
        }
        Ok(Self { ptr: SessionPtr(p), cancel })
    }

    pub(crate) fn run(&self, prompt: &str, target: i32, keep: bool) -> Result<CAiMetrics> {
        let cp = CString::new(prompt).map_err(|_| UbError::InvalidArg("prompt nul".into()))?;
        let mut m = CAiMetrics::default();
        let rc = unsafe {
            ub_ai_run(self.ptr.0, cp.as_ptr(), target, if keep { 1 } else { 0 }, &mut m,
                      Some(cancel_thunk), &*self.cancel as *const AtomicBool as *mut libc::c_void)
        };
        match rc {
            0 => Ok(m),
            4 => Err(UbError::Cancelled),
            7 => Err(UbError::Model("context overflow".into())),
            1 => Err(UbError::InvalidArg("bridge run args".into())),
            _ => Err(UbError::Internal(format!("llama decode failed (rc={rc})"))),
        }
    }

    pub(crate) fn reset(&self) { unsafe { ub_ai_reset(self.ptr.0); } }

    pub(crate) fn count_tokens(&self, text: &str) -> i32 {
        let c = CString::new(text).unwrap();
        unsafe { ub_ai_count_tokens(self.ptr.0, c.as_ptr()) }
    }

    pub(crate) fn last_output(&self) -> String {
        let mut buf = [0 as libc::c_char; 8192];
        unsafe {
            ub_ai_last_output(self.ptr.0, buf.as_mut_ptr(), buf.len() as i32);
            CStr::from_ptr(buf.as_ptr()).to_string_lossy().to_string()
        }
    }

    pub(crate) fn desc(&self) -> String {
        let mut buf = [0 as libc::c_char; 256];
        unsafe {
            ub_ai_model_desc(self.ptr.0, buf.as_mut_ptr(), buf.len() as i32);
            CStr::from_ptr(buf.as_ptr()).to_string_lossy().to_string()
        }
    }

    pub(crate) fn n_ctx(&self) -> i32 { unsafe { ub_ai_n_ctx(self.ptr.0) } }

    pub(crate) fn run_raw(&self, text: &str, target: i32, keep: bool) -> Result<CAiMetrics> {
        let cp = CString::new(text).map_err(|_| UbError::InvalidArg("text nul".into()))?;
        let mut m = CAiMetrics::default();
        let rc = unsafe {
            ub_ai_run_raw(self.ptr.0, cp.as_ptr(), target, if keep { 1 } else { 0 }, &mut m,
                          Some(cancel_thunk), &*self.cancel as *const AtomicBool as *mut libc::c_void)
        };
        match rc {
            0 => Ok(m),
            4 => Err(UbError::Cancelled),
            7 => Err(UbError::Model("context overflow".into())),
            _ => Err(UbError::Internal(format!("llama raw decode failed (rc={rc})"))),
        }
    }

    /// 用模型模板渲染多消息对话（固定对话回放）
    pub(crate) fn render_chat(&self, msgs: &[(&str, &str)]) -> Result<String> {
        let roles: Vec<CString> = msgs.iter().map(|(r, _)| CString::new(*r).unwrap()).collect();
        let contents: Vec<CString> = msgs.iter().map(|(_, c)| CString::new(*c).unwrap()).collect();
        let rp: Vec<*const libc::c_char> = roles.iter().map(|c| c.as_ptr()).collect();
        let cp: Vec<*const libc::c_char> = contents.iter().map(|c| c.as_ptr()).collect();
        let mut buf = vec![0 as libc::c_char; 65536];
        let rc = unsafe {
            ub_ai_render_chat(self.ptr.0, rp.as_ptr(), cp.as_ptr(), msgs.len() as i32, 1,
                              buf.as_mut_ptr(), buf.len() as i32)
        };
        if rc != 0 { return Err(UbError::Internal(format!("render_chat rc={rc}"))); }
        Ok(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().to_string())
    }

    pub(crate) fn meta(&self, key: &str) -> Option<String> {
        let ck = CString::new(key).ok()?;
        let mut buf = [0 as libc::c_char; 1024];
        let rc = unsafe { ub_ai_meta(self.ptr.0, ck.as_ptr(), buf.as_mut_ptr(), buf.len() as i32) };
        if rc != 0 { return None; }
        Some(unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().to_string())
    }

    pub(crate) fn chat_template(&self) -> String {
        let mut buf = [0 as libc::c_char; 4096];
        unsafe {
            ub_ai_chat_template(self.ptr.0, buf.as_mut_ptr(), buf.len() as i32);
            CStr::from_ptr(buf.as_ptr()).to_string_lossy().to_string()
        }
    }
}

pub(crate) fn sha256_file(path: &str) -> Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() { return 0.0; }
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub(crate) fn metrics_json(m: &CAiMetrics) -> Value {
    json!({
        "ttft_ms": m.ttft_ms, "prefill_tps": m.prefill_tps, "decode_tps": m.decode_tps,
        "total_ms": m.total_ms, "prompt_tokens": m.prompt_tokens, "gen_tokens": m.gen_tokens,
        "ctx_used": m.ctx_used, "mem_bytes": m.mem_bytes, "eos_seen": m.eos_seen == 1,
    })
}

/// 构造恰好 n_tokens 个 token 的填充文本（确定性，二分裁剪）
pub(crate) fn build_longctx_prompt(sess: &Session, n_tokens: i32) -> String {
    let mut text = String::new();
    while sess.count_tokens(&text) < n_tokens + 64 {
        text.push_str(LONGCTX_FILLER);
    }
    // 按字符二分逼近目标 token 数（不超出）
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let s: String = chars[..mid].iter().collect();
        if sess.count_tokens(&s) <= n_tokens { lo = mid; } else { hi = mid - 1; }
    }
    chars[..lo].iter().collect()
}

pub struct AiModule;

impl crate::registry::BenchmarkModule for AiModule {
    fn id(&self) -> &'static str { "ai" }

    fn plan(&self, cfg: &Value) -> Result<Vec<String>> {
        let scenarios = cfg.get("scenarios").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>())
            .unwrap_or_else(|| vec!["single".into(), "multi".into(), "longctx".into(), "sustained".into()]);
        for s in &scenarios {
            if !["single", "multi", "longctx", "sustained"].contains(&s.as_str()) {
                return Err(UbError::InvalidArg(format!("unknown ai scenario: {s}")));
            }
        }
        Ok(scenarios)
    }

    fn run(&self, ctx: &mut RunCtx, cfg: &Value) -> Result<ModuleResult> {
        let model_path = cfg["model_path"].as_str()
            .ok_or_else(|| UbError::InvalidArg("ai.model_path required".into()))?;
        let threads = cfg.get("threads").and_then(|v| v.as_u64()).unwrap_or(4) as i32;
        let backend = cfg.get("backend").and_then(|v| v.as_str()).unwrap_or("cpu");
        let gpu = backend == "metal";
        let sustained_secs = cfg.get("sustained_secs").and_then(|v| v.as_u64()).unwrap_or(60);
        let tiers: Vec<i32> = cfg.get("ctx_tiers").and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as i32)).collect())
            .unwrap_or_else(|| vec![256, 512, 768]);
        let scenarios = self.plan(cfg)?;

        let mut m = ModuleResult::new("ai", if gpu { "llama.cpp-metal" } else { "llama.cpp-cpu" });

        // —— 模型完整性 ——
        ctx.report("model_verify", 0.0);
        let sha = sha256_file(model_path)?;
        if let Some(expect) = cfg.get("expected_sha256").and_then(|v| v.as_str()) {
            if !sha.eq_ignore_ascii_case(expect) {
                return Err(UbError::Model(format!("SHA-256 mismatch: got {sha}, expected {expect}")));
            }
        }
        ctx.check_cancel()?;

        // —— 加载 ——
        ctx.report("model_load", 0.1);
        let sess = Session::load(model_path, threads, gpu, ctx.cancel.clone())?;
        let sys_info = unsafe { CStr::from_ptr(ub_ai_system_info()) }.to_string_lossy().to_string();
        let build_info: Value = serde_json::from_str(BUILD_INFO)
            .unwrap_or(json!({"error": "build info parse failed"}));
        let actual_ctx = sess.n_ctx();
        // 上下文档位必须容纳：填充 + 问题 + 模板开销 + 目标输出（留 64 token 余量）
        let tiers: Vec<i32> = tiers.into_iter().filter(|t| t + LONGCTX_TARGET + 64 <= actual_ctx).collect();
        if tiers.is_empty() {
            m.warnings.push("longctx: no tier fits model context, scenario skipped".into());
        }
        m.extra = json!({
            "model_path": model_path, "model_sha256": sha, "model_desc": sess.desc(),
            "engine": build_info, "engine_system_info": sys_info,
            "backend": backend, "threads": threads, "n_ctx": actual_ctx,
            "chat_template": sess.chat_template(),
            "sampling": "greedy (temperature=0)", "ignore_eos": true,
            "warmup": format!("{WARMUP_TOKENS} tokens x1 per scenario, discarded"),
            "precision_quant": sess.desc(),
        });

        let mut single_ttft = 0.0f64;
        let mut single_decode = 0.0f64;
        let mut multi_avg_decode = 0.0f64;
        let mut sustained_cv = 0.0f64;
        let mut raw_all = serde_json::Map::new();
        let mut sample_output = String::new();

        for (si, scenario) in scenarios.iter().enumerate() {
            ctx.check_cancel()?;
            let base = si as f64 / scenarios.len() as f64;
            match scenario.as_str() {
                "single" => {
                    ctx.report("ai_single", base);
                    sess.reset();
                    let _warm = sess.run(SINGLE_PROMPT, WARMUP_TOKENS, false)?; // 预热丢弃
                    let mut runs = Vec::new();
                    for i in 0..3 {
                        ctx.check_cancel()?;
                        let mm = sess.run(SINGLE_PROMPT, SINGLE_TARGET, false)?;
                        if i == 0 { sample_output = sess.last_output(); }
                        runs.push(mm);
                        ctx.report("ai_single", base + (i + 1) as f64 / 3.0 / scenarios.len() as f64);
                    }
                    single_ttft = median(runs.iter().map(|r| r.ttft_ms).collect());
                    single_decode = median(runs.iter().map(|r| r.decode_tps).collect());
                    raw_all.insert("single".into(), json!({
                        "prompt": SINGLE_PROMPT, "target_tokens": SINGLE_TARGET,
                        "runs": runs.iter().map(metrics_json).collect::<Vec<_>>(),
                        "median_ttft_ms": single_ttft, "median_decode_tps": single_decode,
                    }));
                }
                "multi" => {
                    ctx.report("ai_multi", base);
                    sess.reset();
                    let _warm = sess.run(MULTI_PROMPTS[0], WARMUP_TOKENS, false)?;
                    sess.reset(); // 预热后清空，正式 10 轮从头开始
                    let mut turns = Vec::new();
                    for (i, p) in MULTI_PROMPTS.iter().enumerate() {
                        ctx.check_cancel()?;
                        let mm = sess.run(p, MULTI_TARGET, true)?; // 保留上下文
                        turns.push(json!({"turn": i + 1, "prompt": p, "metrics": metrics_json(&mm)}));
                        ctx.report("ai_multi", base + (i + 1) as f64 / 10.0 / scenarios.len() as f64);
                    }
                    let decodes: Vec<f64> = turns.iter()
                        .map(|t| t["metrics"]["decode_tps"].as_f64().unwrap()).collect();
                    multi_avg_decode = decodes.iter().sum::<f64>() / decodes.len() as f64;
                    raw_all.insert("multi".into(), json!({
                        "turns": turns, "target_tokens_per_turn": MULTI_TARGET,
                        "avg_decode_tps": multi_avg_decode,
                        "context_growth": turns.iter().map(|t| t["metrics"]["ctx_used"].clone()).collect::<Vec<_>>(),
                    }));
                }
                "longctx" => {
                    ctx.report("ai_longctx", base);
                    sess.reset();
                    let _warm = sess.run(SINGLE_PROMPT, WARMUP_TOKENS, false)?;
                    let mut tier_results = Vec::new();
                    for (i, tier) in tiers.iter().enumerate() {
                        ctx.check_cancel()?;
                        let filler = build_longctx_prompt(&sess, *tier);
                        let prompt = format!("{filler}{LONGCTX_QUESTION}");
                        let mm = sess.run(&prompt, LONGCTX_TARGET, false)?;
                        tier_results.push(json!({
                            "tier_target_tokens": tier,
                            "actual_prompt_tokens": mm.prompt_tokens,
                            "metrics": metrics_json(&mm),
                        }));
                        ctx.report("ai_longctx", base + (i + 1) as f64 / tiers.len() as f64 / scenarios.len() as f64);
                    }
                    raw_all.insert("longctx".into(), json!({
                        "tiers": tier_results, "target_tokens": LONGCTX_TARGET,
                        "question": LONGCTX_QUESTION.trim(),
                    }));
                }
                "sustained" => {
                    ctx.report("ai_sustained", base);
                    sess.reset();
                    let _warm = sess.run(SINGLE_PROMPT, WARMUP_TOKENS, false)?;
                    let start = std::time::Instant::now();
                    let mut series = Vec::new();
                    let mut iters = 0u32;
                    while start.elapsed().as_secs() < sustained_secs {
                        ctx.check_cancel()?;
                        let mm = sess.run(SINGLE_PROMPT, SINGLE_TARGET, false)?;
                        series.push(json!({
                            "iter": iters, "elapsed_s": start.elapsed().as_secs_f64(),
                            "decode_tps": mm.decode_tps, "ttft_ms": mm.ttft_ms,
                            "mem_bytes": mm.mem_bytes,
                        }));
                        iters += 1;
                        let frac = start.elapsed().as_secs_f64() / sustained_secs as f64;
                        ctx.report("ai_sustained", base + frac.min(0.99) / scenarios.len() as f64);
                    }
                    let vals: Vec<f64> = series.iter().map(|s| s["decode_tps"].as_f64().unwrap()).collect();
                    let mean = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
                    let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len().max(1) as f64;
                    sustained_cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
                    raw_all.insert("sustained".into(), json!({
                        "duration_s": sustained_secs, "iterations": iters,
                        "series": series, "mean_decode_tps": mean, "cv": sustained_cv,
                        "min_decode_tps": vals.iter().cloned().fold(f64::INFINITY, f64::min),
                        "max_decode_tps": vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                    }));
                    ctx.warn("温度/功耗/频率：macOS 需 root 权限的 powermetrics，v0.1 标记 Unknown");
                    m.warnings.push("sustained: temperature/power/frequency = Unknown (powermetrics requires root)".into());
                }
                _ => unreachable!(),
            }
        }

        // —— 汇总与独立评分 ——
        let subs = scoring::ai_scores(single_ttft, single_decode, multi_avg_decode, sustained_cv);
        let mk = |id: &str, metric: &str, unit: &str, value: f64, raw: Value| TestResult {
            id: id.into(), metric: metric.into(), value, unit: unit.into(),
            score: Some(scoring::score_value("ai", id, value).unwrap_or(0.0)),
            raw, warnings: vec![],
        };
        if scenarios.iter().any(|s| s == "single") {
            let t = mk("latency", "ttft_median", "ms", single_ttft,
                json!({"source": "single scenario", "sample_output": sample_output}));
            ctx.test_done(&t); m.tests.push(t);
            let t = mk("generation", "decode_tps_median", "tok/s", single_decode,
                json!({"source": "single scenario"}));
            ctx.test_done(&t); m.tests.push(t);
        }
        if scenarios.iter().any(|s| s == "multi") {
            let t = mk("multiturn", "decode_tps_avg_10turns", "tok/s", multi_avg_decode,
                json!({"source": "multi scenario"}));
            ctx.test_done(&t); m.tests.push(t);
        }
        if scenarios.iter().any(|s| s == "sustained") {
            let stability = subs["stability"].as_f64().unwrap_or(0.0);
            let t = TestResult {
                id: "stability".into(), metric: "decode_tps_cv".into(),
                value: sustained_cv, unit: "CV".into(), score: Some(stability),
                raw: json!({"formula": "score = 1000 / (1 + 10*CV)"}), warnings: vec![],
            };
            ctx.test_done(&t); m.tests.push(t);
        }
        m.subscores = subs.clone();
        m.score = subs["overall"].as_f64();
        m.extra["raw_scenarios"] = Value::Object(raw_all);
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_parses() {
        let v: Value = serde_json::from_str(BUILD_INFO).unwrap();
        assert_eq!(v["engine"].as_str(), Some("llama.cpp"));
        assert!(v["commit"].is_string());
        assert!(v["cmake_args"].is_string());
    }

    #[test]
    fn sha256_known_vector() {
        // 对临时文件验证 SHA-256 实现（"abc" 的标准向量）
        let p = std::env::temp_dir().join(format!("ub_sha_test_{}", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let h = sha256_file(p.to_str().unwrap()).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn metrics_json_shape() {
        let m = CAiMetrics { ttft_ms: 100.0, decode_tps: 50.0, gen_tokens: 128, ..Default::default() };
        let j = metrics_json(&m);
        assert_eq!(j["gen_tokens"].as_i64(), Some(128));
        assert_eq!(j["eos_seen"].as_bool(), Some(false));
    }

    #[test]
    fn median_odd_even() {
        assert_eq!(median(vec![3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(vec![1.0, 2.0]), 1.5);
    }
}