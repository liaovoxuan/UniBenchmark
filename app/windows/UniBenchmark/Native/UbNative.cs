using System;
using System.Runtime.InteropServices;
using System.Text;

namespace UniBenchmark.Native;

/// <summary>ub_core C ABI v1 (UB-FFI-1) P/Invoke 绑定。
/// 内存所有权：所有 char* 输出由核心分配，必须 ub_free_string 释放；
/// 输入字符串以 UTF-8 字节数组传递（Rust 侧 UTF-8 校验）。</summary>
internal static class UbNative
{
    private const string Dll = "ub_core";

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern uint ub_abi_version();

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr ub_core_version();

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr ub_create(byte[]? dbPath);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void ub_destroy(IntPtr h);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    public delegate void EventCb(IntPtr user, IntPtr eventJson);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_set_event_callback(IntPtr h, EventCb? cb, IntPtr user);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_start(IntPtr h, byte[] requestJson, out ulong runId);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_cancel(IntPtr h, ulong runId);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_get_progress(IntPtr h, ulong runId, out IntPtr json);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_get_result(IntPtr h, ulong runId, out IntPtr json);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_get_device_info(IntPtr h, out IntPtr json);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_list_history(IntPtr h, int limit, out IntPtr json);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_export_report(IntPtr h, ulong runId, byte[] path, byte[] format);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern int ub_last_error(IntPtr h, out IntPtr msg);

    [DllImport(Dll, CallingConvention = CallingConvention.Cdecl)]
    public static extern void ub_free_string(IntPtr s);

    // —— UTF-8  helpers ——
    public static byte[] Utf8(string s) => Encoding.UTF8.GetBytes(s + "\0");

    public static string? TakeString(IntPtr p)
    {
        if (p == IntPtr.Zero) return null;
        try { return Marshal.PtrToStringUTF8(p); }
        finally { ub_free_string(p); }
    }

    public static string CoreVersion() => Marshal.PtrToStringUTF8(ub_core_version()) ?? "?";
}