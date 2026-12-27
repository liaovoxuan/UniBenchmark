/* 独立参考推理程序：按 llama.h 官方示例流程实现，用于交叉验证 ub_ai_bridge 的正确性。
 * 编译见 tests/build_ref.sh；与桥接层相同 greedy/模板协议，输出前 N 个 token 文本。 */
#include "llama.h"
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

int main(int argc, char** argv) {
    const char* model_path = argv[1];
    const char* prompt = argc > 2 ? argv[2] : "请用简洁的语言解释什么是计算机基准测试，以及它为什么重要。";
    int n_predict = argc > 3 ? atoi(argv[3]) : 64;

    llama_backend_init();
    auto mparams = llama_model_default_params();
    mparams.n_gpu_layers = 0;
    auto model = llama_model_load_from_file(model_path, mparams);
    if (!model) { fprintf(stderr, "load failed\n"); return 1; }
    const auto vocab = llama_model_get_vocab(model);

    auto cparams = llama_context_default_params();
    cparams.n_ctx = 1024; cparams.n_batch = 2048;
    cparams.n_threads = 4; cparams.n_threads_batch = 4;
    auto ctx = llama_init_from_model(model, cparams);

    /* 手工按模型模板格式化（独立于桥接层的 llama_chat_apply_template 路径） */
    std::string formatted = std::string("<|user|>\n") + prompt + "\n<|end|>\n<|assistant|>\n";
    std::vector<llama_token> toks(formatted.size() + 16);
    int n = llama_tokenize(vocab, formatted.c_str(), (int)formatted.size(),
                           toks.data(), (int)toks.size(), true, true);
    if (n < 0) { toks.resize(-n); n = llama_tokenize(vocab, formatted.c_str(), (int)formatted.size(), toks.data(), (int)toks.size(), true, true); }
    toks.resize(n);
    fprintf(stderr, "prompt tokens: %d\n", n);

    auto smpl = llama_sampler_chain_init(llama_sampler_chain_default_params());
    if (argc > 4 && strcmp(argv[4], "sample") == 0) {
        llama_sampler_chain_add(smpl, llama_sampler_init_top_k(40));
        llama_sampler_chain_add(smpl, llama_sampler_init_top_p(0.9f, 1));
        llama_sampler_chain_add(smpl, llama_sampler_init_temp(0.8f));
        llama_sampler_chain_add(smpl, llama_sampler_init_dist(42));
    } else {
        llama_sampler_chain_add(smpl, llama_sampler_init_greedy());
    }

    llama_batch batch = llama_batch_get_one(toks.data(), n);
    if (llama_decode(ctx, batch)) { fprintf(stderr, "decode failed\n"); return 1; }

    std::string out;
    llama_token cur = llama_sampler_sample(smpl, ctx, -1);
    for (int i = 0; i < n_predict; i++) {
        char piece[256];
        int pn = llama_token_to_piece(vocab, cur, piece, sizeof(piece) - 1, 0, false);
        if (pn > 0) { piece[pn] = 0; out += piece; }
        llama_sampler_accept(smpl, cur);
        if (i + 1 >= n_predict) break;
        batch = llama_batch_get_one(&cur, 1);
        if (llama_decode(ctx, batch)) { fprintf(stderr, "decode2 failed\n"); return 1; }
        cur = llama_sampler_sample(smpl, ctx, -1);
    }
    printf("%s\n", out.c_str());
    llama_sampler_free(smpl);
    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
    return 0;
}