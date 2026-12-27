using System;
using System.Collections.Concurrent;
using System.IO;
using System.Text.Json;
using System.Threading.Tasks;
using Microsoft.UI.Dispatching;
using UniBenchmark.Native;

namespace UniBenchmark.Services;

/// <summary>Rust Core 的 C# 服务封装：后台执行 + 事件切 UI 线程 + 错误码。</summary>
public sealed class EngineService : IDisposable
{
    public static EngineService Instance { get; } = new();

    private IntPtr _h;
    private readonly UbNative.EventCb _cb; // 保持委托存活，防止 GC 回收
    private readonly DispatcherQueue _dispatcher;
    public event Action<JsonElement>? EventReceived;

    public string DbPath { get; }
    public string? ModelPath { get; set; }
    public const string ModelSha256 = "f84112155ccfadb50e9a2cd06efb4a91e4bca6e8f2062352fb186967864ca77c";

    private EngineService()
    {
        _dispatcher = DispatcherQueue.GetForCurrentThread();
        var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "UniBenchmark");
        Directory.CreateDirectory(dir);
        DbPath = Path.Combine(dir, "history.db");
        _h = UbNative.ub_create(UbNative.Utf8(DbPath));
        if (_h == IntPtr.Zero) throw new InvalidOperationException("ub_create failed");
        if (UbNative.ub_abi_version() != 1) throw new InvalidOperationException("UB ABI version mismatch");
        _cb = OnNativeEvent;
        UbNative.ub_set_event_callback(_h, _cb, IntPtr.Zero);
        ModelPath = FindModel();
    }

    private static string? FindModel()
    {
        var baseDir = AppContext.BaseDirectory;
        var p = Path.Combine(baseDir, "Assets", "localai-pro-birthday-q4_k_m.gguf");
        return File.Exists(p) ? p : null;
    }

    private void OnNativeEvent(IntPtr user, IntPtr jsonPtr)
    {
        var s = UbNative.TakeString(jsonPtr);
        if (s == null) return;
        // 核心工作线程回调 → 切 UI 线程
        _dispatcher.TryEnqueue(() =>
        {
            try
            {
                using var doc = JsonDocument.Parse(s);
                EventReceived?.Invoke(doc.RootElement.Clone());
            }
            catch { /* 忽略非法事件 */ }
        });
    }

    private string LastError()
    {
        UbNative.ub_last_error(_h, out var p);
        return UbNative.TakeString(p) ?? "unknown";
    }

    private Task<JsonElement> CallJson(Func<IntPtr, IntPtr> call)
    {
        var h = _h;
        return Task.Run(() =>
        {
            var p = call(h);
            var s = UbNative.TakeString(p);
            if (s == null) throw new InvalidOperationException(LastError());
            return JsonDocument.Parse(s).RootElement.Clone();
        });
    }

    public Task<JsonElement> DeviceInfo() =>
        CallJson(h => { UbNative.ub_get_device_info(h, out var p); return p; });

    public Task<JsonElement> History(int limit = 100) =>
        CallJson(h => { UbNative.ub_list_history(h, limit, out var p); return p; });

    public Task<JsonElement> Result(ulong runId) =>
        CallJson(h => { UbNative.ub_get_result(h, runId, out var p); return p; });

    public Task<ulong> Start(string requestJson)
    {
        var h = _h;
        var bytes = UbNative.Utf8(requestJson);
        return Task.Run(() =>
        {
            var rc = UbNative.ub_start(h, bytes, out var id);
            if (rc != 0) throw new InvalidOperationException($"ub_start rc={rc}: {LastError()}");
            return id;
        });
    }

    public void Cancel(ulong runId)
    {
        var h = _h;
        Task.Run(() => UbNative.ub_cancel(h, runId));
    }

    public Task Export(ulong runId, string path, string format)
    {
        var h = _h;
        var pb = UbNative.Utf8(path);
        var fb = UbNative.Utf8(format);
        return Task.Run(() =>
        {
            var rc = UbNative.ub_export_report(h, runId, pb, fb);
            if (rc != 0) throw new InvalidOperationException($"export rc={rc}: {LastError()}");
        });
    }

    public void Dispose()
    {
        if (_h != IntPtr.Zero) { UbNative.ub_destroy(_h); _h = IntPtr.Zero; }
    }
}