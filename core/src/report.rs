//! 报告导出：JSON（完整原始数据）与 HTML（可读版，内嵌完整 JSON）。
use std::io::Write;

use serde_json::Value;

use crate::error::{Result, UbError};
use crate::results::RunResult;

pub fn export(result: &RunResult, path: &str, format: &str) -> Result<()> {
    let content = match format {
        "json" => serde_json::to_string_pretty(result)?,
        "html" => render_html(result),
        other => return Err(UbError::InvalidArg(format!("unknown report format: {other}"))),
    };
    let mut f = std::fs::File::create(path)?;
    f.write_all(content.as_bytes())?;
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn fmt_score(v: &Value) -> String {
    v.as_f64().map(|f| format!("{f:.1}")).unwrap_or_else(|| "—".into())
}

pub fn render_html(r: &RunResult) -> String {
    let mut rows = String::new();
    for m in &r.modules {
        rows.push_str(&format!(
            "<tr class='mod'><td><b>{}</b></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(&m.id), esc(&m.status), esc(&m.backend),
            m.score.map(|s| format!("{s:.1}")).unwrap_or_else(|| "—".into())));
        for t in &m.tests {
            rows.push_str(&format!(
                "<tr><td style='padding-left:2em'>{}</td><td>{:.3} {}</td><td>{}</td><td>{}</td></tr>",
                esc(&t.id), t.value, esc(&t.unit), esc(&t.metric),
                t.score.map(|s| format!("{s:.1}")).unwrap_or_else(|| "—".into())));
        }
    }
    let dev = &r.device;
    let devrow = |k: &str| dev.get(k).map(|v| match v {
        Value::String(s) => esc(s),
        other => esc(&other.to_string()),
    }).unwrap_or_else(|| "Unknown".into());
    let raw = esc(&serde_json::to_string_pretty(r).unwrap_or_default());
    let total = fmt_score(&r.scores["total"]);
    format!(r#"<!DOCTYPE html>
<html lang="zh"><head><meta charset="utf-8">
<title>Universal Benchmark 报告 #RUNID</title>
<style>
body{{font-family:-apple-system,'PingFang SC',sans-serif;margin:2em auto;max-width:960px;color:#1d1d1f}}
h1{{font-size:1.6em}} table{{border-collapse:collapse;width:100%}}
td,th{{border-bottom:1px solid #e5e5ea;padding:.45em .6em;text-align:left;font-size:.92em}}
tr.mod{{background:#f5f5f7}} .total{{font-size:2.2em;font-weight:700;color:#0071e3}}
.badge{{display:inline-block;background:#f5f5f7;border-radius:6px;padding:.2em .6em;margin-right:.5em;font-size:.85em}}
details{{margin-top:2em}} pre{{background:#f5f5f7;padding:1em;overflow:auto;font-size:.8em;max-height:480px}}
.warn{{color:#b25000}}
</style></head><body>
<h1>Universal Benchmark 报告</h1>
<div>
<span class="badge">Run #RUNID</span><span class="badge">v#UBVER</span>
<span class="badge">算法 v#ALGOVER</span><span class="badge">状态：#STATUS</span>
<span class="badge">#STARTED</span>
</div>
<p class="total">#TOTAL</p>
<h2>设备</h2>
<table>
<tr><td>CPU</td><td>#CPU（#CORES 核）</td></tr>
<tr><td>GPU</td><td>#GPU</td></tr>
<tr><td>内存</td><td>#RAM</td></tr>
<tr><td>存储</td><td>#STORAGE</td></tr>
<tr><td>系统</td><td>#OS #OSVER（进程架构 #ARCH）</td></tr>
<tr><td>运行环境</td><td>#VIRT</td></tr>
</table>
<h2>成绩</h2>
<table><tr><th>模块 / 测试</th><th>测量值</th><th>指标</th><th>得分</th></tr>#ROWS</table>
#WARNINGS
<details><summary>完整原始数据（JSON）</summary><pre>#RAW</pre></details>
<p style="color:#86868b;font-size:.8em">计分公式与参考常数见报告 JSON 内 scores.scoring 字段。不同 algo_version 的成绩不可直接对比。</p>
</body></html>"#)
        .replace("#RUNID", &r.run_id.to_string())
        .replace("#UBVER", &esc(&r.ub_version))
        .replace("#ALGOVER", &r.algo_version.to_string())
        .replace("#STATUS", &esc(&r.status))
        .replace("#STARTED", &esc(&r.started_at))
        .replace("#TOTAL", &total)
        .replace("#CPU", &devrow("cpu_model"))
        .replace("#CORES", &devrow("cpu_cores_total"))
        .replace("#GPU", &devrow("gpu_model"))
        .replace("#RAM", &dev.get("ram_bytes").and_then(|v| v.as_u64())
            .map(|b| format!("{:.0} GiB", b as f64 / 1073741824.0)).unwrap_or_else(|| "Unknown".into()))
        .replace("#STORAGE", &devrow("storage_model"))
        .replace("#OSVER", &devrow("os_version"))
        .replace("#OS", &devrow("os"))
        .replace("#ARCH", &devrow("process_arch"))
        .replace("#VIRT", &devrow("virtualization"))
        .replace("#ROWS", &rows)
        .replace("#WARNINGS", &if r.warnings.is_empty() { String::new() } else {
            format!("<h2 class='warn'>警告</h2><ul>{}</ul>",
                r.warnings.iter().map(|w| format!("<li class='warn'>{}</li>", esc(w))).collect::<String>())
        })
        .replace("#RAW", &raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> RunResult {
        RunResult {
            schema_version: 1, protocol_id: "legacy-0.1".into(), score_schema_id: "legacy-0.1".into(),
            reference_profile_id: None, ub_version: "0.1.0".into(), algo_version: 1,
            run_id: 7, status: "completed".into(),
            started_at: "2026-01-01T00:00:00Z".into(), finished_at: None,
            device: json!({"cpu_model": "Apple M4", "ram_bytes": 17179869184u64}),
            request: json!({}), modules: vec![], scores: json!({"total": 1000.0}),
            warnings: vec!["test warning".into()],
        }
    }

    #[test]
    fn html_contains_key_fields() {
        let h = render_html(&sample());
        assert!(h.contains("Apple M4"));
        assert!(h.contains("16 GiB"));
        assert!(h.contains("Run 7"));
        assert!(h.contains("test warning"));
        assert!(h.contains("1000.0"));
    }

    #[test]
    fn export_json_and_bad_format() {
        let dir = std::env::temp_dir();
        let p = dir.join(format!("ub_report_test_{}.json", std::process::id()));
        export(&sample(), p.to_str().unwrap(), "json").unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["run_id"].as_u64(), Some(7));
        std::fs::remove_file(&p).unwrap();
        assert!(export(&sample(), "/tmp/x", "pdf").is_err());
    }
}