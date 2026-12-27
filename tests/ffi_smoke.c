/* FFI 冒烟测试：真实执行 cpu+memory+storage，验证事件/结果/历史/导出/取消。
 * 编译: clang tests/ffi_smoke.c -Icore/include -Lcore/target/release -lub_core -o /tmp/ub_smoke
 * 运行: DYLD_LIBRARY_PATH=core/target/release /tmp/ub_smoke [cancel]
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include <unistd.h>
#include "ub_core.h"

static atomic_int g_done = 0;
static atomic_int g_events = 0;
static char g_status[64] = "";

static void on_event(void* user, const char* json) {
    (void)user;
    atomic_fetch_add(&g_events, 1);
    if (strstr(json, "\"run_done\"")) {
        const char* s = strstr(json, "\"status\":\"");
        if (s) { sscanf(s + 10, "%63[^\"]", g_status); }
        atomic_store(&g_done, 1);
    }
}

#define CHECK(cond, msg) do { if (!(cond)) { fprintf(stderr, "FAIL: %s\n", msg); exit(1); } } while (0)

int main(int argc, char** argv) {
    int test_cancel = argc > 1 && strcmp(argv[1], "cancel") == 0;
    CHECK(ub_abi_version() == 1, "abi version");
    printf("core version: %s\n", ub_core_version());

    char dbpath[256];
    snprintf(dbpath, sizeof dbpath, "/tmp/ub_smoke_%d.db", getpid());
    UbHandle* h = ub_create(dbpath);
    CHECK(h != NULL, "ub_create");

    char* out = NULL;
    CHECK(ub_get_device_info(h, &out) == UB_OK, "device info");
    printf("device: %.200s...\n", out);
    CHECK(strstr(out, "cpu_model") != NULL, "device has cpu_model");
    ub_free_string(out);

    CHECK(ub_set_event_callback(h, on_event, NULL) == UB_OK, "set callback");

    uint64_t run_id = 0;
    const char* req = "{\"modules\":[\"cpu\",\"memory\",\"storage\"],\"storage\":{\"test_size_mb\":64}}";
    CHECK(ub_start(h, req, &run_id) == UB_OK, "ub_start");
    printf("run_id=%llu\n", (unsigned long long)run_id);

    /* 参数验证与 Busy */
    uint64_t dummy;
    CHECK(ub_start(h, "{\"modules\":[]}", &dummy) == UB_ERR_INVALID_ARG, "empty modules rejected");
    CHECK(ub_start(h, req, &dummy) == UB_ERR_BUSY, "busy rejected");
    CHECK(ub_start(h, "{\"modules\":[\"gpu\"]}", &dummy) == UB_ERR_UNSUPPORTED, "gpu unsupported");
    CHECK(ub_cancel(h, 99999) == UB_ERR_NOT_FOUND, "cancel unknown run");

    if (test_cancel) {
        usleep(300000); /* 0.3s 后取消 */
        CHECK(ub_cancel(h, run_id) == UB_OK, "ub_cancel");
    }

    /* 等待完成（最长 120s） */
    for (int i = 0; i < 1200 && !atomic_load(&g_done); i++) usleep(100000);
    CHECK(atomic_load(&g_done), "run_done event received");
    printf("events=%d status=%s\n", atomic_load(&g_events), g_status);
    CHECK(strcmp(g_status, test_cancel ? "cancelled" : "completed") == 0, "final status");

    CHECK(ub_get_result(h, run_id, &out) == UB_OK, "get result");
    CHECK(strstr(out, "\"scores\"") != NULL, "result has scores");
    CHECK(strstr(out, "\"raw\"") != NULL, "result keeps raw data");
    if (!test_cancel) {
        CHECK(strstr(out, "\"single_int\"") != NULL, "cpu tests present");
        CHECK(strstr(out, "\"latency_ram\"") != NULL, "memory tests present");
        CHECK(strstr(out, "\"rand_write_iops\"") != NULL, "storage tests present");
        CHECK(strstr(out, "\"total\"") != NULL, "total score present");
    }
    ub_free_string(out);

    CHECK(ub_list_history(h, 10, &out) == UB_OK, "history");
    CHECK(strstr(out, "\"runs\"") != NULL, "history shape");
    ub_free_string(out);

    char rpath[256];
    snprintf(rpath, sizeof rpath, "/tmp/ub_smoke_%d.html", getpid());
    CHECK(ub_export_report(h, run_id, rpath, "html") == UB_OK, "export html");
    FILE* f = fopen(rpath, "r");
    CHECK(f != NULL, "report file exists");
    fclose(f);
    remove(rpath);
    snprintf(rpath, sizeof rpath, "/tmp/ub_smoke_%d.json", getpid());
    CHECK(ub_export_report(h, run_id, rpath, "json") == UB_OK, "export json");
    remove(rpath);
    remove(dbpath);

    ub_destroy(h);
    printf("SMOKE %s PASS\n", test_cancel ? "(cancel)" : "(full)");
    return 0;
}