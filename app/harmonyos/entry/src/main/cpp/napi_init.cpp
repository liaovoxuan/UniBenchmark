/* UniBenchmark HarmonyOS NAPI 桥接：ArkTS → Rust C ABI v1
 * 编译：OHOS NDK clang（见 build_harmonyos.sh）。轮询式进度。 */
#include <napi/native_api.h>
#include <string>
#include <cstring>
#include "ub_core.h"

static std::string GetStr(napi_env env, napi_value v) {
    size_t len = 0;
    napi_get_value_string_utf8(env, v, nullptr, 0, &len);
    std::string s(len, '\0');
    napi_get_value_string_utf8(env, v, &s[0], len + 1, &len);
    return s;
}
static napi_value MakeStr(napi_env env, char* c) {
    napi_value r;
    if (!c) { napi_get_null(env, &r); return r; }
    napi_create_string_utf8(env, c, NAPI_AUTO_LENGTH, &r);
    ub_free_string(c);
    return r;
}
static UbHandle* H(napi_env env, napi_value v) {
    int64_t p = 0; napi_get_value_int64(env, v, &p);
    return (UbHandle*)(intptr_t)p;
}

static napi_value Create(napi_env env, napi_callback_info info) {
    size_t argc = 1; napi_value args[1];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string db = GetStr(env, args[0]);
    UbHandle* h = ub_create(db.c_str());
    napi_value r; napi_create_int64(env, (int64_t)(intptr_t)h, &r);
    return r;
}
static napi_value Destroy(napi_env env, napi_callback_info info) {
    size_t argc = 1; napi_value args[1];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    ub_destroy(H(env, args[0]));
    napi_value r; napi_get_undefined(env, &r); return r;
}
static napi_value Start(napi_env env, napi_callback_info info) {
    size_t argc = 2; napi_value args[2];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string req = GetStr(env, args[1]);
    uint64_t id = 0;
    int rc = ub_start(H(env, args[0]), req.c_str(), &id);
    napi_value r; napi_create_int64(env, rc == 0 ? (int64_t)id : -(int64_t)rc, &r);
    return r;
}
static napi_value Cancel(napi_env env, napi_callback_info info) {
    size_t argc = 2; napi_value args[2];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int64_t id = 0; napi_get_value_int64(env, args[1], &id);
    napi_value r; napi_create_int32(env, ub_cancel(H(env, args[0]), (uint64_t)id), &r);
    return r;
}
static napi_value Progress(napi_env env, napi_callback_info info) {
    size_t argc = 2; napi_value args[2];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int64_t id = 0; napi_get_value_int64(env, args[1], &id);
    char* out = nullptr;
    if (ub_get_progress(H(env, args[0]), (uint64_t)id, &out) != 0) { napi_value r; napi_get_null(env, &r); return r; }
    return MakeStr(env, out);
}
static napi_value Result(napi_env env, napi_callback_info info) {
    size_t argc = 2; napi_value args[2];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int64_t id = 0; napi_get_value_int64(env, args[1], &id);
    char* out = nullptr;
    if (ub_get_result(H(env, args[0]), (uint64_t)id, &out) != 0) { napi_value r; napi_get_null(env, &r); return r; }
    return MakeStr(env, out);
}
static napi_value Device(napi_env env, napi_callback_info info) {
    size_t argc = 1; napi_value args[1];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    char* out = nullptr;
    if (ub_get_device_info(H(env, args[0]), &out) != 0) { napi_value r; napi_get_null(env, &r); return r; }
    return MakeStr(env, out);
}
static napi_value History(napi_env env, napi_callback_info info) {
    size_t argc = 2; napi_value args[2];
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t limit = 50; napi_get_value_int32(env, args[1], &limit);
    char* out = nullptr;
    if (ub_list_history(H(env, args[0]), limit, &out) != 0) { napi_value r; napi_get_null(env, &r); return r; }
    return MakeStr(env, out);
}
static napi_value AbiVersion(napi_env env, napi_callback_info) {
    napi_value r; napi_create_int32(env, ub_abi_version(), &r); return r;
}
static napi_value CoreVersion(napi_env env, napi_callback_info) {
    napi_value r; napi_create_string_utf8(env, ub_core_version(), NAPI_AUTO_LENGTH, &r); return r;
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"create", nullptr, Create, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"destroy", nullptr, Destroy, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"start", nullptr, Start, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"cancel", nullptr, Cancel, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"progress", nullptr, Progress, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"result", nullptr, Result, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"device", nullptr, Device, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"history", nullptr, History, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"abiVersion", nullptr, AbiVersion, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"coreVersion", nullptr, CoreVersion, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module ubModule = {
    .nm_version = 1, .nm_flags = 0, .nm_filename = nullptr,
    .nm_register_func = Init, .nm_modname = "ub_napi", .nm_priv = nullptr, .reserved = {0},
};
extern "C" __attribute__((constructor)) void RegisterUbModule(void) {
    napi_module_register(&ubModule);
}