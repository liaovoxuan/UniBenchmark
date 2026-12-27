/* Universal Benchmark — llama.cpp 桥接实现 */
#include "ub_ai_bridge.h"
#include "llama.h"

#include <chrono>
#include <cstring>
#include <cstdio>
#include <string>
#include <vector>
#include <mutex>

#ifdef _WIN32
#include <windows.h>
#include <psapi.h>
#elif defined(__APPLE__)
#include <mach/mach.h>
#else
#include <cstdio>
#include <unistd.h>
#endif

struct UbAiSession {
    llama_model*   model = nullptr;
    llama_context* ctx   = nullptr;
    llama_sampler* smpl  = nullptr;
    const llama_vocab* vocab = nullptr;
    int n_ctx = 0;
    int ctx_used = 0;
    int threads = 0;
    int use_gpu = 0;
    std::string last_output;
};

static std::once_flag g_backend_once;

static void set_err(char* err, int cap, const char* msg) {
    if (err && cap > 0) { snprintf(err, cap, "%s", msg); }
}

long long ub_ai_mem_bytes(void) {
#ifdef _WIN32
    PROCESS_MEMORY_COUNTERS_EX pmc;
    if (GetProcessMemoryInfo(GetCurrentProcess(), (PROCESS_MEMORY_COUNTERS*)&pmc, sizeof(pmc))) {
        return (long long)pmc.PrivateUsage;
    }
    return -1;
#elif defined(__APPLE__)
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) == KERN_SUCCESS) {
        return (long long)info.phys_footprint;
    }
    return -1;
#else
    /* Linux: 当前 RSS（/proc/self/statm 第 2 字段，页单位） */
    FILE* f = fopen("/proc/self/statm", "r");
    if (!f) return -1;
    long size = 0, resident = 0;
    if (fscanf(f, "%ld %ld", &size, &resident) != 2) { fclose(f); return -1; }
    fclose(f);
    return (long long)resident * sysconf(_SC_PAGESIZE);
#endif
}

/* 取消在 run 循环 token/分块边界检查（≤1 token 粒度） */

UbAiSession* ub_ai_load(const char* model_path, int threads, int use_gpu,
                        int n_ctx, char* err, int errcap) {
    if (!model_path || threads < 1 || n_ctx < 128) {
        set_err(err, errcap, "invalid load args");
        return nullptr;
    }
    std::call_once(g_backend_once, [] { llama_backend_init(); });

    auto s = new UbAiSession();
    s->threads = threads; s->use_gpu = use_gpu; s->n_ctx = n_ctx;

    auto mparams = llama_model_default_params();
    mparams.n_gpu_layers = use_gpu ? 999 : 0;
    /* 新版 API 用 load_mode 取代 use_mmap/use_mlock，保持默认（mmap） */
    mparams.progress_callback = nullptr;

    s->model = llama_model_load_from_file(model_path, mparams);
    if (!s->model) {
        set_err(err, errcap, "llama_model_load_from_file failed");
        delete s; return nullptr;
    }
    s->vocab = llama_model_get_vocab(s->model);
    /* 上下文不得超过模型训练长度（公平性：不做 RoPE 外推） */
    int train_ctx = llama_model_n_ctx_train(s->model);
    if (train_ctx > 0 && s->n_ctx > train_ctx) s->n_ctx = train_ctx;
    n_ctx = s->n_ctx;

    auto cparams = llama_context_default_params();
    cparams.n_ctx = (uint32_t)n_ctx;
    cparams.n_batch = 2048;
    cparams.n_ubatch = 512;
    cparams.n_threads = threads;
    cparams.n_threads_batch = threads;
    cparams.embeddings = false;
    cparams.offload_kqv = use_gpu ? true : false;
    cparams.no_perf = true;

    s->ctx = llama_init_from_model(s->model, cparams);
    if (!s->ctx) {
        set_err(err, errcap, "llama_init_from_model failed");
        llama_model_free(s->model); delete s; return nullptr;
    }
    auto sparams = llama_sampler_chain_default_params();
    sparams.no_perf = true;
    s->smpl = llama_sampler_chain_init(sparams);
    llama_sampler_chain_add(s->smpl, llama_sampler_init_greedy()); /* 固定 greedy，公平可比 */
    return s;
}

void ub_ai_free(UbAiSession* s) {
    if (!s) return;
    if (s->smpl) llama_sampler_free(s->smpl);
    if (s->ctx) llama_free(s->ctx);
    if (s->model) llama_model_free(s->model);
    delete s;
}

int ub_ai_reset(UbAiSession* s) {
    if (!s || !s->ctx) return 1;
    llama_memory_clear(llama_get_memory(s->ctx), true);
    llama_sampler_reset(s->smpl);
    s->ctx_used = 0;
    return 0;
}

int ub_ai_n_ctx(UbAiSession* s) { return s ? s->n_ctx : 0; }

int ub_ai_chat_template(UbAiSession* s, char* buf, int cap) {
    if (!s || !buf || cap <= 0) return 1;
    const char* t = llama_model_chat_template(s->model, nullptr);
    snprintf(buf, cap, "%s", t ? t : "");
    return 0;
}

int ub_ai_count_tokens(UbAiSession* s, const char* text) {
    if (!s || !text) return -1;
    int len = (int)strlen(text);
    int cap = len + 8;
    std::vector<llama_token> toks(cap);
    int n = llama_tokenize(s->vocab, text, len, toks.data(), cap, false, false);
    return n < 0 ? -1 : n;
}

int ub_ai_model_desc(UbAiSession* s, char* buf, int cap) {
    if (!s || !buf) return 1;
    return llama_model_desc(s->model, buf, (size_t)cap) < 0 ? 6 : 0;
}

int ub_ai_last_output(UbAiSession* s, char* buf, int cap) {
    if (!s || !buf || cap <= 0) return 1;
    snprintf(buf, cap, "%s", s->last_output.c_str());
    return 0;
}

const char* ub_ai_system_info(void) {
    return llama_print_system_info();
}

/* 核心推理实现：输入为已渲染文本（模板由调用方决定） */
static int run_impl(UbAiSession* s, const std::string& formatted, int target_tokens,
                    int keep_context, UbAiMetrics* out,
                    int (*cancel)(void*), void* user) {
    auto is_cancel = [&] { return cancel && cancel(user); };
    if (is_cancel()) return 4;

    if (!keep_context) ub_ai_reset(s);
    s->last_output.clear();
    memset(out, 0, sizeof(*out));

    /* tokenize：新会话含 BOS；特殊标记必须按 special token 解析 */
    int plen = (int)formatted.size();
    std::vector<llama_token> toks(plen + 16);
    int n_prompt = llama_tokenize(s->vocab, formatted.c_str(), plen, toks.data(), (int)toks.size(),
                                  !keep_context, true);
    if (n_prompt < 0) {
        toks.resize(-n_prompt);
        n_prompt = llama_tokenize(s->vocab, formatted.c_str(), plen, toks.data(), (int)toks.size(),
                                  !keep_context, true);
        if (n_prompt < 0) return 6;
    }
    toks.resize(n_prompt);
    if (s->ctx_used + n_prompt + target_tokens > s->n_ctx) return 7;

    using clock = std::chrono::steady_clock;
    auto t0 = clock::now();

    /* prefill：按 n_batch 分块 */
    const int batch_cap = (int)llama_n_batch(s->ctx);
    int pos = s->ctx_used;
    for (int i = 0; i < n_prompt; i += batch_cap) {
        if (is_cancel()) return 4;
        int n = std::min(batch_cap, n_prompt - i);
        llama_batch b = llama_batch_get_one(toks.data() + i, n);
        /* 只有最后一块需要 logits */
        if (i + n < n_prompt) {
            /* 分块中间无需 logits，但 batch_get_one 默认最后一 token 输出 logits，开销可忽略 */
        }
        if (llama_decode(s->ctx, b) != 0) return 6;
        pos += n;
    }
    auto t_prefill = clock::now();

    /* 首 token */
    llama_token first = llama_sampler_sample(s->smpl, s->ctx, -1);
    auto t_first = clock::now();
    llama_sampler_accept(s->smpl, first);
    out->eos_seen = (first == llama_vocab_eos(s->vocab)) ? 1 : 0;
    {
        char piece[256];
        int n = llama_token_to_piece(s->vocab, first, piece, sizeof(piece) - 1, 0, false);
        if (n > 0) { piece[n] = 0; s->last_output += piece; }
    }

    /* decode 循环：固定生成 target_tokens 个（忽略 EOS，保证公平） */
    llama_token cur = first;
    int generated = 1;
    while (generated < target_tokens) {
        if (is_cancel()) return 4;
        llama_batch b = llama_batch_get_one(&cur, 1);
        if (llama_decode(s->ctx, b) != 0) return 6;
        pos += 1;
        cur = llama_sampler_sample(s->smpl, s->ctx, -1);
        llama_sampler_accept(s->smpl, cur);
        if (cur == llama_vocab_eos(s->vocab)) out->eos_seen = 1;
        char piece[256];
        int n = llama_token_to_piece(s->vocab, cur, piece, sizeof(piece) - 1, 0, false);
        if (n > 0) { piece[n] = 0; s->last_output += piece; }
        generated++;
    }
    auto t_end = clock::now();

    s->ctx_used = pos;
    out->prompt_tokens = n_prompt;
    out->gen_tokens = generated;
    out->ctx_used = pos;
    out->ttft_ms = std::chrono::duration<double, std::milli>(t_first - t0).count();
    double prefill_s = std::chrono::duration<double>(t_prefill - t0).count();
    double decode_s = std::chrono::duration<double>(t_end - t_first).count();
    out->prefill_tps = prefill_s > 0 ? n_prompt / prefill_s : 0.0;
    out->decode_tps = (generated > 1 && decode_s > 0) ? (generated - 1) / decode_s : 0.0;
    out->total_ms = std::chrono::duration<double, std::milli>(t_end - t0).count();
    out->mem_bytes = ub_ai_mem_bytes();
    return 0;
}

int ub_ai_run(UbAiSession* s, const char* prompt, int target_tokens,
              int keep_context, UbAiMetrics* out,
              int (*cancel)(void*), void* user) {
    if (!s || !prompt || !out || target_tokens < 1) return 1;
    /* 应用模型自带 chat template（本模型模板为逐消息拼接，
     * 多轮续写时仅渲染新消息即等价于全历史渲染） */
    const char* tmpl = llama_model_chat_template(s->model, nullptr);
    std::string formatted;
    if (tmpl && *tmpl) {
        llama_chat_message msg{"user", prompt};
        std::vector<char> buf(2 * (strlen(prompt) + 64));
        int n = llama_chat_apply_template(tmpl, &msg, 1, true, buf.data(), (int)buf.size());
        if (n > (int)buf.size()) {
            buf.resize(n + 1);
            n = llama_chat_apply_template(tmpl, &msg, 1, true, buf.data(), (int)buf.size());
        }
        if (n <= 0) return 6;
        formatted.assign(buf.data(), n);
    } else {
        formatted = prompt; /* 无模板模型：原始补全协议 */
    }
    return run_impl(s, formatted, target_tokens, keep_context, out, cancel, user);
}

/* 原始续写/回放：文本已按协议渲染，不做模板包装 */
int ub_ai_run_raw(UbAiSession* s, const char* text, int target_tokens,
                  int keep_context, UbAiMetrics* out,
                  int (*cancel)(void*), void* user) {
    if (!s || !text || !out || target_tokens < 1) return 1;
    return run_impl(s, std::string(text), target_tokens, keep_context, out, cancel, user);
}

/* 用模型模板渲染多消息对话（固定对话回放用） */
int ub_ai_render_chat(UbAiSession* s, const char** roles, const char** contents,
                      int n_msg, int add_ass, char* buf, int cap) {
    if (!s || !roles || !contents || !buf || n_msg < 1 || cap <= 0) return 1;
    const char* tmpl = llama_model_chat_template(s->model, nullptr);
    if (!tmpl || !*tmpl) return 7;
    std::vector<llama_chat_message> msgs(n_msg);
    size_t total = 64;
    for (int i = 0; i < n_msg; i++) {
        msgs[i] = llama_chat_message{roles[i], contents[i]};
        total += strlen(contents[i]) + 32;
    }
    std::vector<char> tmp(2 * total);
    int n = llama_chat_apply_template(tmpl, msgs.data(), n_msg, add_ass != 0, tmp.data(), (int)tmp.size());
    if (n > (int)tmp.size()) {
        tmp.resize(n + 1);
        n = llama_chat_apply_template(tmpl, msgs.data(), n_msg, add_ass != 0, tmp.data(), (int)tmp.size());
    }
    if (n <= 0 || n >= cap) return 6;
    memcpy(buf, tmp.data(), n);
    buf[n] = 0;
    return 0;
}

/* 读取 GGUF 元数据（tokenizer 等） */
int ub_ai_meta(UbAiSession* s, const char* key, char* buf, int cap) {
    if (!s || !key || !buf || cap <= 0) return 1;
    int n = llama_model_meta_val_str(s->model, key, buf, (size_t)cap);
    if (n < 0) { buf[0] = 0; return 2; } /* key 不存在 */
    return 0;
}