/* Windows FFI 冒烟（mingw 交叉编译，可在 Windows 或 Wine 下运行）
 * x86_64-w64-mingw32-gcc tests/win_smoke.c -Icore/include -Lcore/target/x86_64-pc-windows-gnu/release -lub_core -o /tmp/ub_win_smoke.exe
 * 运行: ub_win_smoke.exe [cancel]  （ub_core.dll 同目录）
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#include "ub_core.h"

static volatile long g_done = 0;
static char g_status[64] = "";
static void on_event(void* u, const char* j) {
    (void)u;
    if (strstr(j, "\"run_done\"")) {
        const char* s = strstr(j, "\"status\":\"");
        if (s) { sscanf(s + 10, "%63[^\"]", g_status); }
        g_done = 1;
    }
}
#define CHECK(c, m) do { if (!(c)) { fprintf(stderr, "FAIL: %s\n", m); return 1; } } while (0)

int main(int argc, char** argv) {
    int test_cancel = argc > 1 && strcmp(argv[1], "cancel") == 0;
    CHECK(ub_abi_version() == 1, "abi");
    printf("core %s (windows dll)\n", ub_core_version());
    char db[256]; snprintf(db, sizeof db, "ub_win_smoke_%d.db", (int)GetCurrentProcessId());
    UbHandle* h = ub_create(db);
    CHECK(h != NULL, "create");
    char* out = NULL;
    CHECK(ub_get_device_info(h, &out) == 0, "device");
    printf("device: %.160s...\n", out);
    ub_free_string(out);
    ub_set_event_callback(h, on_event, NULL);
    uint64_t id = 0;
    const char* req = "{\"protocol\":\"UBP-1.0\",\"modules\":[\"cpu\",\"memory\",\"storage\"],"
                      "\"ai\":{\"model_path\":\"nonexistent\"}}";
    /* 不含 AI（冒烟仅 CPU/内存/存储；AI 由 win_ai_smoke 单独验证） */
    req = "{\"protocol\":\"UBP-1.0\",\"modules\":[\"cpu\",\"memory\",\"storage\"]}";
    CHECK(ub_start(h, req, &id) == 0, "start");
    printf("run %llu started\n", (unsigned long long)id);
    if (test_cancel) { Sleep(300); CHECK(ub_cancel(h, id) == 0, "cancel"); }
    for (int i = 0; i < 1200 && !g_done; i++) Sleep(100);
    CHECK(g_done, "done event");
    printf("status=%s\n", g_status);
    CHECK(strcmp(g_status, test_cancel ? "cancelled" : "completed") == 0, "status");
    CHECK(ub_get_result(h, id, &out) == 0, "result");
    CHECK(strstr(out, "\"protocol_id\":\"UBP-1.0\"") != NULL, "protocol field");
    if (!test_cancel) CHECK(strstr(out, "\"stats\"") != NULL, "repeat stats");
    ub_free_string(out);
    CHECK(ub_list_history(h, 10, &out) == 0, "history");
    ub_free_string(out);
    CHECK(ub_export_report(h, id, "ub_win_report.html", "html") == 0, "export");
    remove("ub_win_report.html");
    ub_destroy(h);
    remove(db); remove("ub_win_smoke.db-wal"); remove("ub_win_smoke.db-shm");
    printf("WIN SMOKE %s PASS\n", test_cancel ? "(cancel)" : "(full)");
    return 0;
}