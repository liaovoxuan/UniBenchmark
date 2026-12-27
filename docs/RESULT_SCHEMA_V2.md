# 统一测试报告 Schema v2（UBP-1.0 / UBS-1.0）

在 v1 基础上新增/变更（v1 字段全部保留，旧记录可正常反序列化）：

## 顶层新增字段

```jsonc
{
  "schema_version": 2,
  "protocol_id": "UBP-1.0",            // 旧记录默认 "legacy-0.1"
  "score_schema_id": "UBS-1.0",        // 旧记录默认 "legacy-0.1"
  "reference_profile_id": "UB-REF-M4-v1",  // 旧记录 null
  "algo_version": 2,
  // ...其余同 v1（device/request/modules/warnings/时间戳）
}
```

## scores 结构（v2）

```jsonc
{
  "modules": {
    "cpu": 1001.9, "memory": 993.8, "storage": 1016.3,
    "ai": 991.0,                        // 仅 CPU 后端 AI 使用 "ai" 键
    "ai_accel_metal": 528.9,            // 加速后端独立键，不入 Overall
    "ai_detail": { "ttft":…, "prefill":…, "decode":…, "multiturn":…, "stability":…, "inputs":{…} }
  },
  "overall_v1": 1000.7,                 // 四模块全部有效且 AI=CPU 时才非 null
  "overall_v1_requirements": "cpu+memory+storage+ai(cpu) all valid; accel backends excluded",
  "overall_v1_note": "…",               // overall_v1 为 null 时的原因
  "scoring": {                          // UBS-1.0 计分依据快照（可离线复核）
    "protocol_id":…, "score_schema_id":…, "reference_profile_id":…, "reference_status":"frozen",
    "formula_higher":…, "formula_lower":…, "formula_stability":…,
    "module_score":"exp(sum(w*ln(s))/sum(w))", "overall_v1":…,
    "weights": {…}, "references": {…全精度参考项…}, "stability_ref_cv":…
  }
}
```

## TestResult 变更

- `score` 可为 **null**：参考基准未冻结、或该项不计分（Cache 档、Durable Write、延迟样本）。
  **null ≠ 0 分**；Unsupported 模块反序列化后不进入 modules 列表（请求期即报错）。
- `raw.stats`（计分项）：`{median, mean, std, min, max, n, samples[]}` —— 中位数为正式值，
  全部样本保留，异常值不得无理由删除。

## 模块 extra 必含（v2）

- cpu：`simd_path`、`threads_total`、`verified`（fp32_dot/matmul/compression_roundtrip）、
  `measurements_per_test`。
- memory：`working_set_bytes`(512MiB)、`profile:"desktop-512MiB"`、`cache_tier_scored:false`。
- storage：`cache_mode`（显式）、`qd:1`、`written_mb_per_measurement`、`written_mb_total`、
  `temp_files_deleted:true`；Durable Write 以独立 test `durable_write_iops`（score=null）记录。
- ai：`model_class:"Micro-Model (28M)…"`、`model_sha256`、`tokenizer`、`quantization`、
  `engine`（llama.cpp 版本/commit 或源码树哈希/编译参数）、`backend`、`n_ctx`、`chat_template`、
  `multi_mode:"fixed-replay (official) + generative-append (diagnostic)"`、`replay_replies`（固定夹具）。

## 排行榜分组键

`protocol_id + score_schema_id + algo_version + model_sha256 + quantization +
ai_backend_class + storage.cache_mode + workload_config` 全部一致方可同组。