/* AI Benchmark 冒烟测试：真实 LocalAI 模型推理。
 * 用法: /tmp/ub_ai_smoke <cpu|metal> [scenarios_csv] [sustained_secs]
 * 编译: clang tests/ai_smoke.c -Icore/include -Lcore/target/release -lub_core -o /tmp/ub_ai_smoke
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include <unistd.h>
#include "ub_core.h"

static atomic_int g_done = 0;
static char g_status[64] = "";
static void on_event(void* u, const char* j) {
    (void)u;
    if (strstr(j, "\"progress\"")) {
        double p; char mod[32], test[64];
        if (sscanf(j, "{\"type\":\"progress\",\"run_id\":%*d,\"module\":\"%31[^\"]\",\"test\":\"%63[^\"]\",\"phase\":\"running\",\"progress\":%lf", mod, test, &p) == 3)
            fprintf(stderr, "\r[%s/%s] %.0f%%   ", mod, test, p * 100);
    }
    if (strstr(j, "\"run_done\"")) {
        const char* s = strstr(j, "\"status\":\"");
        if (s) sscanf(s + 10, "%63[^\"]", g_status);
        atomic_store(&g_done, 1);
    }
    if (strstr(j, "\"error\"") || strstr(j, "\"warning\"")) fprintf(stderr, "\nEVENT: %s\n", j);
}

int main(int argc, char** argv) {
    const char* backend = argc > 1 ? argv[1] : "cpu";
    const char* scen = argc > 2 ? argv[2] : "single";
    int sust = argc > 3 ? atoi(argv[3]) : 10;
    char req[2048];
    snprintf(req, sizeof req,
        "{\"modules\":[\"ai\"],\"ai\":{\"model_path\":\"assets/models/localai-pro-birthday-q4_k_m.gguf\","
        "\"expected_sha256\":\"f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c\","
        "\"backend\":\"%s\",\"threads\":4,\"scenarios\":[", backend);
    /* scenarios csv → json array */
    char tmp[256]; strncpy(tmp, scen, 255); tmp[255]=0;
    int first = 1;
    for (char* t = strtok(tmp, ","); t; t = strtok(NULL, ",")) {
        strcat(req, first ? "\"" : ",\""); strcat(req, t); strcat(req, "\""); first = 0;
    }
    char tail[128];
    snprintf(tail, sizeof tail, "],\"sustained_secs\":%d}}", sust);
    strcat(req, tail);

    UbHandle* h = ub_create(NULL);
    if (!h) { fprintf(stderr, "create failed\n"); return 1; }
    ub_set_event_callback(h, on_event, NULL);
    uint64_t id = 0;
    int rc = ub_start(h, req, &id);
    if (rc != 0) {
        char* e = NULL; ub_last_error(h, &e);
        fprintf(stderr, "start failed rc=%d: %s\n", rc, e ? e : "?");
        return 1;
    }
    for (int i = 0; i < 6000 && !atomic_load(&g_done); i++) usleep(100000);
    fprintf(stderr, "\nstatus=%s\n", g_status);
    if (!atomic_load(&g_done)) { fprintf(stderr, "TIMEOUT\n"); return 1; }
    char* out = NULL;
    if (ub_get_result(h, id, &out) != 0) { fprintf(stderr, "get_result failed\n"); return 1; }
    /* 输出完整结果 JSON 到 stdout 供分析 */
    printf("%s\n", out);
    ub_free_string(out);
    ub_destroy(h);
    return strcmp(g_status, "completed") == 0 ? 0 : 1;
}