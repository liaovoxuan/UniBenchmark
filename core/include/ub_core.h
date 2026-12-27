/* Universal Benchmark Core — C ABI v1
 * 详见 docs/INTERFACE_SPEC.md。所有 char* 输出用 ub_free_string 释放。 */
#ifndef UB_CORE_H
#define UB_CORE_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define UB_ABI_VERSION 1u

enum UbError {
    UB_OK = 0,
    UB_ERR_INVALID_ARG = 1,
    UB_ERR_NOT_FOUND = 2,
    UB_ERR_BUSY = 3,
    UB_ERR_CANCELLED = 4,
    UB_ERR_IO = 5,
    UB_ERR_INTERNAL = 6,
    UB_ERR_UNSUPPORTED = 7,
    UB_ERR_MODEL = 8
};

typedef struct UbHandle UbHandle;
typedef void (*ub_event_cb)(void* user, const char* event_json);

uint32_t ub_abi_version(void);
const char* ub_core_version(void);

UbHandle* ub_create(const char* db_path);
void ub_destroy(UbHandle* h);

int ub_set_event_callback(UbHandle* h, ub_event_cb cb, void* user);

int ub_start(UbHandle* h, const char* request_json, uint64_t* out_run_id);
int ub_cancel(UbHandle* h, uint64_t run_id);
int ub_get_progress(UbHandle* h, uint64_t run_id, char** out_json);
int ub_get_result(UbHandle* h, uint64_t run_id, char** out_json);
int ub_get_device_info(UbHandle* h, char** out_json);
int ub_list_history(UbHandle* h, int limit, char** out_json);
int ub_export_report(UbHandle* h, uint64_t run_id, const char* path, const char* format);
int ub_last_error(UbHandle* h, char** out_msg);
void ub_free_string(char* s);

#ifdef __cplusplus
}
#endif
#endif /* UB_CORE_H */