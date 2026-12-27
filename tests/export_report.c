/* 报告导出工具：从历史库导出指定 run 的报告
 * clang tests/export_report.c -Icore/include -Lcore/target/release -lub_core -o /tmp/ub_export
 * /tmp/ub_export <db_path> <run_id> <out_path> <json|html>
 */
#include <stdio.h>
#include <stdlib.h>
#include "ub_core.h"
int main(int argc, char** argv) {
    if (argc < 5) { fprintf(stderr, "usage: export <db> <run_id> <out> <fmt>\n"); return 1; }
    UbHandle* h = ub_create(argv[1]);
    if (!h) { fprintf(stderr, "open db failed\n"); return 1; }
    int rc = ub_export_report(h, (uint64_t)atoll(argv[2]), argv[3], argv[4]);
    if (rc != 0) {
        char* e = NULL; ub_last_error(h, &e);
        fprintf(stderr, "export failed rc=%d: %s\n", rc, e ? e : "?");
        return 1;
    }
    ub_destroy(h);
    printf("exported %s\n", argv[3]);
    return 0;
}