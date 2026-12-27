/* Universal Benchmark — llama.cpp 桥接层（C ABI，供 Rust core 调用）
 * 统一推理协议：greedy 采样、固定目标 token 数（忽略 EOS）、可取消、逐指标计时。 */
#ifndef UB_AI_BRIDGE_H
#define UB_AI_BRIDGE_H

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UbAiSession UbAiSession;

typedef struct {
    double ttft_ms;          /* run 开始 → 首 token 采样完成 */
    double prefill_tps;      /* prompt_tokens / prefill 耗时 */
    double decode_tps;       /* (gen_tokens-1) / 首 token 后生成耗时 */
    double total_ms;
    int    prompt_tokens;
    int    gen_tokens;       /* 实际生成 token 数 */
    int    ctx_used;         /* 本 run 结束后 KV 上下文占用 */
    long long mem_bytes;     /* 进程 phys_footprint */
    int    eos_seen;         /* 生成过程中是否出现 EOS（仍继续生成到目标数） */
} UbAiMetrics;

/* n_ctx: KV 上下文容量；use_gpu: 0=CPU only, 1=Metal 全量 offload */
UbAiSession* ub_ai_load(const char* model_path, int threads, int use_gpu,
                        int n_ctx, char* err, int errcap);
void ub_ai_free(UbAiSession* s);

/* keep_context=1 保留 KV（多轮对话）；=0 先清空。cancel 返回非 0 即取消（返回码 4）。
 * 返回 0 成功；1 参数错；4 取消；6 内部错；7 上下文溢出。 */
int ub_ai_run(UbAiSession* s, const char* prompt, int target_tokens,
              int keep_context, UbAiMetrics* out,
              int (*cancel)(void*), void* user);
/* 原始续写/回放：text 已按协议渲染，不做模板包装 */
int ub_ai_run_raw(UbAiSession* s, const char* text, int target_tokens,
                  int keep_context, UbAiMetrics* out,
                  int (*cancel)(void*), void* user);
/* 模型模板渲染多消息对话（固定对话回放） */
int ub_ai_render_chat(UbAiSession* s, const char** roles, const char** contents,
                      int n_msg, int add_ass, char* buf, int cap);
/* GGUF 元数据读取（不存在返回 2） */
int ub_ai_meta(UbAiSession* s, const char* key, char* buf, int cap);

int ub_ai_reset(UbAiSession* s);
int ub_ai_n_ctx(UbAiSession* s);
int ub_ai_chat_template(UbAiSession* s, char* buf, int cap);
int ub_ai_count_tokens(UbAiSession* s, const char* text);
/* 模型描述（架构/规模/量化），写入 buf */
int ub_ai_model_desc(UbAiSession* s, char* buf, int cap);
/* 最近一次 run 的生成文本（验证真实推理用） */
int ub_ai_last_output(UbAiSession* s, char* buf, int cap);
/* llama.cpp 系统信息字符串（静态，勿释放） */
const char* ub_ai_system_info(void);
long long ub_ai_mem_bytes(void);

#ifdef __cplusplus
}
#endif
#endif