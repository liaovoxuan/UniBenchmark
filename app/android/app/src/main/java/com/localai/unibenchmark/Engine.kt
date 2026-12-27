package com.localai.unibenchmark

import android.content.Context
import org.json.JSONObject
import java.io.File

/** Rust Core 的 JNI 封装。轮询式进度，主线程安全（native 调用在 IO 线程）。 */
object Engine {
    init { System.loadLibrary("ub_jni") }

    external fun nativeAbiVersion(): Int
    external fun nativeCoreVersion(): String
    external fun nativeCreate(db: String): Long
    external fun nativeDestroy(h: Long)
    external fun nativeStart(h: Long, req: String): Long
    external fun nativeCancel(h: Long, id: Long): Int
    external fun nativeProgress(h: Long, id: Long): String?
    external fun nativeResult(h: Long, id: Long): String?
    external fun nativeDevice(h: Long): String?
    external fun nativeHistory(h: Long, limit: Int): String?
    external fun nativeExport(h: Long, id: Long, path: String, fmt: String): Int
    external fun nativeLastError(h: Long): String?

    var handle: Long = 0
    var modelPath: String? = null
    const val MODEL_SHA = "f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c"

    fun init(ctx: Context) {
        if (handle != 0L) return
        val dir = File(ctx.filesDir, "unibenchmark").apply { mkdirs() }
        handle = nativeCreate(File(dir, "history.db").path)
        // 模型从 assets 提取到私有目录（沙盒合规）
        val model = File(dir, "localai-pro-birthday-q4_k_m.gguf")
        if (!model.exists()) {
            ctx.assets.open("localai-pro-birthday-q4_k_m.gguf").use { input ->
                model.outputStream().use { input.copyTo(it) }
            }
        }
        modelPath = model.path
    }

    fun buildRequest(cpu: Boolean, mem: Boolean, sto: Boolean, ai: Boolean,
                     backend: String, threads: Int, sustained: Int, protocol: String): String {
        val modules = mutableListOf<String>()
        if (cpu) modules.add("cpu")
        if (mem) modules.add("memory")
        if (sto) modules.add("storage")
        if (ai) modules.add("ai")
        val req = JSONObject().put("modules", org.json.JSONArray(modules))
        if (protocol == "UBP-1.0") req.put("protocol", "UBP-1.0")
        if (ai && modelPath != null) {
            req.put("ai", JSONObject()
                .put("model_path", modelPath)
                .put("expected_sha256", MODEL_SHA)
                .put("backend", backend)
                .put("threads", threads)
                .put("sustained_secs", sustained))
        }
        return req.toString()
    }
}