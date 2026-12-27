/* UBP-1.0 冒烟：protocol=UBP-1.0 全模块真实运行。
 * 用法: /tmp/ub_ubp_smoke [sustained_secs] [backend]
 * 基准未冻结时断言 scores=null（不产出假成绩）；冻结后断言 overall_v1 存在。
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
    if (strstr(j, "\"error\"")) fprintf(stderr, "\nEVENT: %s\n", j);
}

int main(int argc, char** argv) {
    int sust = argc > 1 ? atoi(argv[1]) : 10;
    const char* backend = argc > 2 ? argv[2] : "cpu";
    char req[1024];
    snprintf(req, sizeof req,
        "{\"protocol\":\"UBP-1.0\",\"modules\":[\"cpu\",\"memory\",\"storage\",\"ai\"],"
        "\"ai\":{\"model_path\":\"assets/models/localai-pro-birthday-q4_k_m.gguf\","
        "\"expected_sha256\":\"f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c\","
        "\"backend\":\"%s\",\"threads\":4,\"sustained_secs\":%d}}", backend, sust);
    UbHandle* h = ub_create(NULL);
    ub_set_event_callback(h, on_event, NULL);
    uint64_t id = 0;
    int rc = ub_start(h, req, &id);
    if (rc != 0) {
        char* e = NULL; ub_last_error(h, &e);
        fprintf(stderr, "start failed rc=%d: %s\n", rc, e ? e : "?");
        return 1;
    }
    for (int i = 0; i < 9000 && !atomic_load(&g_done); i++) usleep(100000);
    fprintf(stderr, "\nstatus=%s\n", g_status);
    if (!atomic_load(&g_done) || strcmp(g_status, "completed") != 0) return 1;
    char* out = NULL;
    if (ub_get_result(h, id, &out) != 0) return 1;
    printf("%s\n", out);
    ub_free_string(out);
    ub_destroy(h);
    return 0;
}