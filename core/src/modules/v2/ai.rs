//! UBP-1.0 AI：五组件加权评分（ttft 20% / prefill 20% / decode 30% / multiturn 20% / stability 10%）。
//! Multi-turn 正式榜 = 固定对话回放（所有设备处理完全相同上下文）；
//! 真实生成追加模式保留为诊断（不计分）。28M 模型标记 Micro-Model 测试档。
//! single / longctx / multi-replay 各 5 次独立测量；sustained 60s。
use serde_json::{json, Value};

use crate::error::{Result, UbError};
use crate::results::{ModuleResult, RunCtx, TestResult};
use crate::modules::ai::{
    build_longctx_prompt, metrics_json, sha256_file, Session, LONGCTX_QUESTION, MULTI_PROMPTS,
    SINGLE_PROMPT,
};
use crate::ubs1;
use super::{measure, module_score};

const N_MEASURE: usize = 5;
const SINGLE_TARGET: i32 = 128;
const REPLAY_TARGET: i32 = 48;
const LONGCTX_TARGET: i32 = 32;
const WARMUP_TOKENS: i32 = 16;

/// 协议固定助手回复（UBP-1.0 回放夹具，algo v2 的一部分；改动须升版本）
const REPLAY_REPLIES: [&str; 10] = [
    "我是一个运行在本地设备上的小型语言模型，用于演示离线推理。",
    "处理器是计算机的运算核心，负责执行指令和处理数据。",
    "显卡专注于并行图形与矩阵运算，处理器擅长通用串行任务。",
    "内存为处理器提供高速临时数据存储，断电后内容消失。",
    "固态硬盘没有机械部件，随机访问延迟远低于机械硬盘。",
    "人工智能是让机器表现出智能行为的技术总称。",
    "深度学习是机器学习的一个分支，使用多层神经网络。",
    "神经网络由大量相互连接的节点组成，通过权重传递信号。",
    "大语言模型通过预测下一个词来生成文本。",
    "我们讨论了处理器、显卡、内存、存储与人工智能的基本概念。",
];

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n == 0 { return 0.0; }
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub struct AiV2;

impl crate::registry::BenchmarkModule for AiV2 {
    fn id(&self) -> &'static str { "ai" }

    fn plan(&self, _cfg: &Value) -> Result<Vec<String>> {
        Ok(["single", "longctx", "multi_replay", "multi_diagnostic", "sustained"]
            .iter().map(|s| s.to_string()).collect())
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

        let mut m = ModuleResult::new("ai", if gpu { "llama.cpp-metal" } else { "llama.cpp-cpu" });

        // 模型完整性与加载
        ctx.report("model_verify", 0.0);
        let sha = sha256_file(model_path)?;
        if let Some(expect) = cfg.get("expected_sha256").and_then(|v| v.as_str()) {
            if !sha.eq_ignore_ascii_case(expect) {
                return Err(UbError::Model(format!("SHA-256 mismatch: got {sha}")));
            }
        }
        let sess = Session::load(model_path, threads, gpu, ctx.cancel.clone())?;
        let actual_ctx = sess.n_ctx();
        let tiers: Vec<i32> = tiers.into_iter().filter(|t| t + LONGCTX_TARGET + 64 <= actual_ctx).collect();
        let build_info: Value = serde_json::from_str({ #[cfg(target_os = "macos")] { include_str!("../../../../ai/bridge/ub_ai_build_info.json") } #[cfg(target_os = "windows")] { include_str!("../../../../ai/bridge/ub_ai_build_info_win.json") } #[cfg(target_os = "linux")] { include_str!("../../../../ai/bridge/ub_ai_build_info_linux.json") } #[cfg(target_os = "android")] { include_str!("../../../../ai/bridge/ub_ai_build_info_android.json") } #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux", target_os = "android")))] { include_str!("../../../../ai/bridge/ub_ai_build_info_linux.json") } })
            .unwrap_or(json!({"error": "build info parse failed"}));
        let sys_info = crate::modules::ai::system_info();
        m.extra = json!({
            "protocol": "UBP-1.0",
            "model_class": "Micro-Model (28M) — 结果不代表大型模型推理能力",
            "model_path": model_path, "model_sha256": sha, "model_desc": sess.desc(),
            "tokenizer": sess.meta("tokenizer.ggml.model").unwrap_or_else(|| "Unknown".into()),
            "tokenizer_add_bos": sess.meta("tokenizer.ggml.add_bos_token").unwrap_or_else(|| "Unknown".into()),
            "quantization": sess.desc(),
            "engine": build_info, "engine_system_info": sys_info,
            "backend": backend, "threads": threads, "n_ctx": actual_ctx,
            "chat_template": sess.chat_template(),
            "sampling": "greedy (temperature=0)", "ignore_eos": true,
            "warmup": format!("{WARMUP_TOKENS} tokens x1 per scenario, discarded"),
            "multi_mode": "fixed-replay (official) + generative-append (diagnostic)",
            "replay_replies": REPLAY_REPLIES,
        });
        m.warnings.push("Micro-Model 测试档：28M 模型，结果不得解释为大型模型推理能力".into());

        // —— Single-turn：5 次独立测量 ——
        sess.reset();
        let _ = sess.run(SINGLE_PROMPT, WARMUP_TOKENS, false)?;
        let mut single_runs = Vec::new();
        let s_single = measure(ctx, "single", N_MEASURE, 0.0, 0.15, || {
            let mm = sess.run(SINGLE_PROMPT, SINGLE_TARGET, false)?;
            single_runs.push(mm);
            Ok(mm.decode_tps)
        })?;
        let mut ttfts: Vec<f64> = single_runs.iter().map(|r| r.ttft_ms).collect();
        let mut decodes: Vec<f64> = single_runs.iter().map(|r| r.decode_tps).collect();
        let ttft_med = median(&mut ttfts);
        let decode_med = median(&mut decodes);
        let sample_output = sess.last_output();

        // —— Long-context：每档 5 次；prefill 合并中位数 ——
        let mut longctx_all = Vec::new();
        let mut prefill_pool: Vec<f64> = Vec::new();
        for (ti, tier) in tiers.iter().enumerate() {
            let filler = build_longctx_prompt(&sess, *tier);
            let prompt = format!("{filler}{LONGCTX_QUESTION}");
            let mut tier_runs = Vec::new();
            let base = 0.15 + 0.15 * ti as f64 / tiers.len().max(1) as f64;
            let _s = measure(ctx, "longctx", N_MEASURE, base, 0.15 / tiers.len().max(1) as f64, || {
                let mm = sess.run(&prompt, LONGCTX_TARGET, false)?;
                prefill_pool.push(mm.prefill_tps);
                tier_runs.push(mm);
                Ok(mm.prefill_tps)
            })?;
            longctx_all.push(json!({
                "tier_target_tokens": tier,
                "actual_prompt_tokens": tier_runs.first().map(|r| r.prompt_tokens).unwrap_or(0),
                "runs": tier_runs.iter().map(metrics_json).collect::<Vec<_>>(),
            }));
        }
        let prefill_med = median(&mut prefill_pool);

        // —— Multi-turn 正式：固定对话回放 ×5 ——
        let mut replays = Vec::new();
        let mut replay_avgs: Vec<f64> = Vec::new();
        let cancel_outer = ctx.cancel.clone();
        let s_multi = measure(ctx, "multi_replay", N_MEASURE, 0.30, 0.25, || {
            let mut turns = Vec::new();
            let mut total_ms = 0.0;
            for i in 0..10 {
                if cancel_outer.load(std::sync::atomic::Ordering::Relaxed) { return Err(UbError::Cancelled); }
                // 上下文 = 固定历史（u1,a1,...,u_{i}），全部设备完全一致
                let mut msgs: Vec<(&str, &str)> = Vec::new();
                for j in 0..i {
                    msgs.push(("user", MULTI_PROMPTS[j]));
                    msgs.push(("assistant", REPLAY_REPLIES[j]));
                }
                msgs.push(("user", MULTI_PROMPTS[i]));
                let rendered = sess.render_chat(&msgs)?;
                let mm = sess.run_raw(&rendered, REPLAY_TARGET, false)?;
                total_ms += mm.total_ms;
                turns.push(json!({"turn": i + 1, "metrics": metrics_json(&mm)}));
            }
            let avg = turns.iter().map(|t| t["metrics"]["decode_tps"].as_f64().unwrap()).sum::<f64>() / 10.0;
            replay_avgs.push(avg);
            replays.push(json!({"turns": turns, "avg_decode_tps": avg, "total_ms": total_ms,
                "context_growth": turns.iter().map(|t| t["metrics"]["ctx_used"].clone()).collect::<Vec<_>>()}));
            Ok(avg)
        })?;
        let multiturn_med = median(&mut replay_avgs);

        // —— Multi-turn 诊断：真实生成追加（不计分）——
        sess.reset();
        let mut diag_turns = Vec::new();
        for (i, p) in MULTI_PROMPTS.iter().enumerate() {
            ctx.check_cancel()?;
            let mm = sess.run(p, REPLAY_TARGET, true)?;
            diag_turns.push(json!({"turn": i + 1, "prompt": p, "metrics": metrics_json(&mm)}));
            ctx.report("multi_diagnostic", 0.55 + 0.05 * (i + 1) as f64 / 10.0);
        }

        // —— Sustained 60s ——
        sess.reset();
        let _ = sess.run(SINGLE_PROMPT, WARMUP_TOKENS, false)?;
        let start = std::time::Instant::now();
        let mut series = Vec::new();
        let mut iters = 0u32;
        while start.elapsed().as_secs() < sustained_secs {
            ctx.check_cancel()?;
            let mm = sess.run(SINGLE_PROMPT, SINGLE_TARGET, false)?;
            series.push(json!({"iter": iters, "elapsed_s": start.elapsed().as_secs_f64(),
                "decode_tps": mm.decode_tps, "ttft_ms": mm.ttft_ms, "mem_bytes": mm.mem_bytes}));
            iters += 1;
            ctx.report("sustained", 0.60 + 0.40 * (start.elapsed().as_secs_f64() / sustained_secs as f64).min(0.99));
        }
        let vals: Vec<f64> = series.iter().map(|s| s["decode_tps"].as_f64().unwrap()).collect();
        let mean = vals.iter().sum::<f64>() / vals.len().max(1) as f64;
        let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / vals.len().max(1) as f64;
        let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
        ctx.warn("温度/功耗/频率：macOS 需 root 的 powermetrics，标记 Unknown");
        m.warnings.push("sustained: temperature/power/frequency = Unknown (powermetrics requires root)".into());

        // —— 五组件计分 ——
        let p = ubs1::profile();
        let mk = |id: &str, metric: &str, unit: &str, value: f64, raw: Value| -> TestResult {
            TestResult {
                id: id.into(), metric: metric.into(), value, unit: unit.into(),
                score: p.score_test(&format!("ai.{id}"), value),
                raw, warnings: vec![],
            }
        };
        let t = mk("ttft", "ttft_median", "ms", ttft_med,
            json!({"source": "single x5", "runs": single_runs.iter().map(metrics_json).collect::<Vec<_>>(),
                   "sample_output": sample_output}));
        ctx.test_done(&t); m.tests.push(t);
        let t = mk("prefill", "prefill_tps_pooled_median", "tok/s", prefill_med,
            json!({"source": "longctx all tiers x5", "tiers": longctx_all}));
        ctx.test_done(&t); m.tests.push(t);
        let t = mk("decode", "decode_tps_median", "tok/s", decode_med,
            json!({"source": "single x5", "stats": s_single}));
        ctx.test_done(&t); m.tests.push(t);
        let t = mk("multiturn", "replay_avg_decode_median", "tok/s", multiturn_med,
            json!({"source": "fixed-replay x5", "replays": replays, "stats": s_multi,
                   "diagnostic_generative_append": diag_turns}));
        ctx.test_done(&t); m.tests.push(t);
        let stability_score = p.stability_score(cv);
        let t = TestResult {
            id: "stability".into(), metric: "sustained_decode_cv".into(),
            value: cv, unit: "CV".into(), score: stability_score,
            raw: json!({"duration_s": sustained_secs, "iterations": iters, "series": series,
                "mean_decode_tps": mean, "cv": cv,
                "min": vals.iter().cloned().fold(f64::INFINITY, f64::min),
                "max": vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                "formula": "1000*(1+ref_cv)/(1+cv)"}),
            warnings: vec![],
        };
        ctx.test_done(&t); m.tests.push(t);

        m.subscores = json!({
            "ttft": p.score_test("ai.ttft", ttft_med),
            "prefill": p.score_test("ai.prefill", prefill_med),
            "decode": p.score_test("ai.decode", decode_med),
            "multiturn": p.score_test("ai.multiturn", multiturn_med),
            "stability": stability_score,
            "inputs": {"ttft_ms": ttft_med, "prefill_tps": prefill_med, "decode_tps": decode_med,
                        "multiturn_tps": multiturn_med, "sustained_cv": cv},
        });
        m.score = module_score(&m);
        if !p.frozen() {
            m.warnings.push("reference profile not frozen: scores pending (raw measurements valid)".into());
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_fixture_shape() {
        assert_eq!(REPLAY_REPLIES.len(), 10);
        assert_eq!(MULTI_PROMPTS.len(), 10);
        for r in REPLAY_REPLIES { assert!(!r.is_empty()); }
    }

    #[test]
    fn median_helper() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [1.0, 2.0]), 1.5);
    }
}