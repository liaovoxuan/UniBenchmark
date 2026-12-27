# Universal Benchmark 跨语言接口规范 v1

版本：UB-FFI-1 ｜ 适用：Universal Benchmark 0.1 ｜ 状态：正式

## 1. 总则

- 核心引擎为 Rust crate `ub_core`，编译为 `libub_core.dylib`（macOS）/ `.so` / `.dll`。
- 所有平台 UI 通过同一 C ABI 调用核心；ABI 版本号 `UB_ABI_VERSION = 1`。
- 所有跨边界字符串为 UTF-8、NUL 结尾；由核心分配的字符串必须用 `ub_free_string` 释放。
- 所有耗时操作在核心内部工作线程执行，绝不阻塞调用方 UI 线程。
- 数据交换格式：JSON（Schema 见 `docs/RESULT_SCHEMA.md`）。

## 2. 错误码

| 码 | 常量 | 含义 |
|---|---|---|
| 0 | UB_OK | 成功 |
| 1 | UB_ERR_INVALID_ARG | 参数无效（空指针 / JSON 非法 / 字段缺失） |
| 2 | UB_ERR_NOT_FOUND | run_id 或记录不存在 |
| 3 | UB_ERR_BUSY | 已有测试在运行 |
| 4 | UB_ERR_CANCELLED | 测试被取消 |
| 5 | UB_ERR_IO | 文件 / 数据库 IO 失败 |
| 6 | UB_ERR_INTERNAL | 内部错误（panic 被捕获） |
| 7 | UB_ERR_UNSUPPORTED | 当前平台 / 配置不支持 |
| 8 | UB_ERR_MODEL | AI 模型加载 / 校验失败 |

每个句柄保留 last_error 消息，可用 `ub_last_error` 读取。

## 3. 函数清单（C ABI）

```c
uint32_t ub_abi_version(void);
const char* ub_core_version(void);          // 静态字符串，勿释放

typedef struct UbHandle UbHandle;
UbHandle* ub_create(const char* db_path);   // db_path=NULL → 内存库
void      ub_destroy(UbHandle*);

typedef void (*ub_event_cb)(void* user, const char* event_json);
int ub_set_event_callback(UbHandle*, ub_event_cb cb, void* user);

int ub_start(UbHandle*, const char* request_json, uint64_t* out_run_id);
int ub_cancel(UbHandle*, uint64_t run_id);
int ub_get_progress(UbHandle*, uint64_t run_id, char** out_json);   // 轮询备用
int ub_get_result(UbHandle*, uint64_t run_id, char** out_json);
int ub_get_device_info(UbHandle*, char** out_json);
int ub_list_history(UbHandle*, int limit, char** out_json);
int ub_export_report(UbHandle*, uint64_t run_id, const char* path, const char* format); // "json"|"html"
int ub_last_error(UbHandle*, char** out_msg);
void ub_free_string(char*);
```

### 3.1 ub_start 请求 JSON

```json
{
  "modules": ["cpu", "memory", "storage", "ai"],
  "ai": {
    "model_path": "/abs/path/model.gguf",
    "expected_sha256": "f841…",          // 可选；提供则强校验
    "backend": "cpu",                     // "cpu" | "metal"
    "threads": 4,
    "scenarios": ["single", "multi", "longctx", "sustained"],
    "ctx_tiers": [512, 2048, 4096],
    "sustained_secs": 60
  },
  "storage": { "test_size_mb": 256, "dir": null }
}
```

参数验证：modules 非空且均为已注册模块；ai.model_path 必填且文件存在；
threads ∈ [1, 256]；test_size_mb ∈ [16, 4096]。非法 → UB_ERR_INVALID_ARG。

### 3.2 异步事件（ub_event_cb）

事件在核心工作线程回调，UI 侧必须自行切主线程。event_json：

```json
{"type":"progress","run_id":1,"module":"cpu","test":"single_int",
 "phase":"running","progress":0.42,"message":""}
{"type":"test_done","run_id":1,"module":"cpu","test":"single_int","score":1234.5}
{"type":"run_done","run_id":1,"status":"completed"}   // completed|cancelled|failed
{"type":"error","run_id":1,"module":"ai","message":"…"}
```

### 3.3 取消语义

`ub_cancel` 置位原子取消令牌；各测试在 ≤100ms 粒度检查；已完成的子测试结果保留，
run 状态标记 `cancelled`，报告注明未完成项。AI 推理在 token 边界检查取消。

## 4. 线程与生命周期

- `ub_create` 后句柄可跨线程使用（内部 Mutex）。
- 同一句柄同时只允许一个 run（UB_ERR_BUSY）。
- `ub_destroy` 会先请求取消并 join 工作线程，保证回调不再触发后才返回。
- 回调内不得再调用 ub_* API（避免死锁）。

## 5. 版本管理

- `ub_abi_version()` 不兼容变更时递增；UI 启动时必须校验 == 1。
- 结果 JSON 内含 `ub_version`、`algo_version`、`schema_version`；
  算法变更（影响成绩可比性）必须递增 `algo_version`。