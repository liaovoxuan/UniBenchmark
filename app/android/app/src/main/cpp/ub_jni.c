/* UniBenchmark Android JNI 桥接：Java native 方法 → Rust C ABI v1
 * 编译（NDK clang）见 build_android.sh；轮询式进度（无回调跨线程复杂度）。 */
#include <jni.h>
#include <string.h>
#include <stdlib.h>
#include "ub_core.h"

static char* jstr_to_c(JNIEnv* env, jstring s) {
    if (!s) return NULL;
    const char* u = (*env)->GetStringUTFChars(env, s, NULL);
    char* c = strdup(u);
    (*env)->ReleaseStringUTFChars(env, s, u);
    return c;
}
static jstring c_to_jstr(JNIEnv* env, char* c) {
    if (!c) return NULL;
    jstring s = (*env)->NewStringUTF(env, c);
    ub_free_string(c);
    return s;
}

JNIEXPORT jint JNICALL Java_com_localai_unibenchmark_Engine_nativeAbiVersion(JNIEnv* env, jclass cl) {
    (void)env; (void)cl; return (jint)ub_abi_version();
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeCoreVersion(JNIEnv* env, jclass cl) {
    (void)cl; return (*env)->NewStringUTF(env, ub_core_version());
}
JNIEXPORT jlong JNICALL Java_com_localai_unibenchmark_Engine_nativeCreate(JNIEnv* env, jclass cl, jstring db) {
    (void)cl; char* p = jstr_to_c(env, db);
    UbHandle* h = ub_create(p);
    free(p);
    return (jlong)(intptr_t)h;
}
JNIEXPORT void JNICALL Java_com_localai_unibenchmark_Engine_nativeDestroy(JNIEnv* env, jclass cl, jlong h) {
    (void)env; (void)cl; ub_destroy((UbHandle*)(intptr_t)h);
}
JNIEXPORT jlong JNICALL Java_com_localai_unibenchmark_Engine_nativeStart(JNIEnv* env, jclass cl, jlong h, jstring req) {
    (void)cl; char* r = jstr_to_c(env, req);
    uint64_t id = 0;
    int rc = ub_start((UbHandle*)(intptr_t)h, r, &id);
    free(r);
    return rc == 0 ? (jlong)id : (jlong)-rc;
}
JNIEXPORT jint JNICALL Java_com_localai_unibenchmark_Engine_nativeCancel(JNIEnv* env, jclass cl, jlong h, jlong id) {
    (void)env; (void)cl; return ub_cancel((UbHandle*)(intptr_t)h, (uint64_t)id);
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeProgress(JNIEnv* env, jclass cl, jlong h, jlong id) {
    (void)cl; char* out = NULL;
    if (ub_get_progress((UbHandle*)(intptr_t)h, (uint64_t)id, &out) != 0) return NULL;
    return c_to_jstr(env, out);
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeResult(JNIEnv* env, jclass cl, jlong h, jlong id) {
    (void)cl; char* out = NULL;
    if (ub_get_result((UbHandle*)(intptr_t)h, (uint64_t)id, &out) != 0) return NULL;
    return c_to_jstr(env, out);
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeDevice(JNIEnv* env, jclass cl, jlong h) {
    (void)cl; char* out = NULL;
    if (ub_get_device_info((UbHandle*)(intptr_t)h, &out) != 0) return NULL;
    return c_to_jstr(env, out);
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeHistory(JNIEnv* env, jclass cl, jlong h, jint limit) {
    (void)cl; char* out = NULL;
    if (ub_list_history((UbHandle*)(intptr_t)h, limit, &out) != 0) return NULL;
    return c_to_jstr(env, out);
}
JNIEXPORT jint JNICALL Java_com_localai_unibenchmark_Engine_nativeExport(JNIEnv* env, jclass cl, jlong h, jlong id, jstring path, jstring fmt) {
    (void)cl; char* p = jstr_to_c(env, path); char* f = jstr_to_c(env, fmt);
    int rc = ub_export_report((UbHandle*)(intptr_t)h, (uint64_t)id, p, f);
    free(p); free(f);
    return rc;
}
JNIEXPORT jstring JNICALL Java_com_localai_unibenchmark_Engine_nativeLastError(JNIEnv* env, jclass cl, jlong h) {
    (void)cl; char* out = NULL;
    ub_last_error((UbHandle*)(intptr_t)h, &out);
    return c_to_jstr(env, out);
}