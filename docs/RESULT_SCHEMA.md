# 测试结果 JSON Schema（schema_version = 1）

顶层对象：

```jsonc
{
  "schema_version": 1,
  "ub_version": "0.1.0",
  "algo_version": 1,
  "run_id": 1,
  "status": "completed",          // running|completed|cancelled|failed|completed_with_errors
  "started_at": "2026-12-27T05:00:00Z",
  "finished_at": "2026-12-27T05:02:00Z",
  "device": {                      // 无法可靠获取 → "Unknown"
    "cpu_model": "Apple M4", "cpu_arch": "aarch64", "process_arch": "aarch64",
    "cpu_cores_total": 10, "cpu_cores_performance": 4, "cpu_cores_efficiency": 6,
    "gpu_model": "Apple M4", "gpu_cores": "10",
    "ram_bytes": 17179869184, "storage_model": "APPLE SSD ...",
    "os": "macos", "os_version": "27.3",
    "virtualization": "physical",  // physical|virtual_machine|container
    "translated": false,           // Rosetta 等兼容层
    "detected_at": "..."
  },
  "request": { ... },              // 原始测试请求（可复现）
  "modules": [
    {
      "id": "cpu", "status": "completed", "backend": "rust-native",
      "tests": [
        {
          "id": "single_int", "metric": "int_iterations",
          "value": 612.3, "unit": "Miter/s", "score": 1224.6,
          "raw": { "chunk_rates": [...], "elapsed_s": 1.02, "statistic": "median" },
          "warnings": []
        }
      ],
      "score": 1234.5,             // 模块分（几何平均）
      "subscores": {},             // AI 模块含五项独立子分
      "extra": {},                 // AI：模型 SHA-256、引擎构建信息、原始场景数据
      "warnings": []
    }
  ],
  "scores": {
    "modules": { "cpu": ..., "memory": ..., "storage": ..., "ai": ..., "ai_detail": {...} },
    "total": 1234.5,
    "scoring": { "formula_throughput": "...", "constants": {...} }   // 公开计分依据
  },
  "warnings": []
}
```

约定：
- 所有原始测量数据（分块速率、逐次延迟、逐轮 AI 指标、持续负载序列）必须保留在 `raw` / `extra.raw_scenarios`。
- AI `extra` 必含：`model_sha256`、`engine`（llama.cpp commit/源码树哈希/编译参数/后端）、
  `backend`、`threads`、`n_ctx`、`chat_template`、`sampling`、`warmup`。
- 取消的 run 保留已完成模块结果，未完成模块标记 `cancelled`。