using System.Text.Json;

namespace UniBenchmark.Services;

/// <summary>跨页面共享的运行状态与最近结果（UI 线程访问）。</summary>
public static class AppState
{
    public static bool IsRunning;
    public static ulong RunId;
    public static double Progress;
    public static string CurrentModule = "";
    public static string CurrentTest = "";
    public static string StatusText = "就绪";
    public static JsonElement? LastResult;
    public static string Protocol = "UBP-1.0";
    public static string AiBackend = "cpu";
    public static int AiThreads = 4;
    public static int SustainedSecs = 60;
    public static bool RunCpu = true, RunMemory = true, RunStorage = true, RunAi = true;
    public static readonly List<(string module, string test, double value, string unit, double? score)> LiveTests = new();

    public static string BuildRequest()
    {
        var modules = new List<string>();
        if (RunCpu) modules.Add("cpu");
        if (RunMemory) modules.Add("memory");
        if (RunStorage) modules.Add("storage");
        if (RunAi) modules.Add("ai");
        var req = new Dictionary<string, object> { ["modules"] = modules };
        if (Protocol == "UBP-1.0") req["protocol"] = "UBP-1.0";
        if (RunAi)
        {
            req["ai"] = new Dictionary<string, object>
            {
                ["model_path"] = EngineService.Instance.ModelPath ?? "",
                ["expected_sha256"] = EngineService.ModelSha256,
                ["backend"] = AiBackend,
                ["threads"] = AiThreads,
                ["sustained_secs"] = SustainedSecs,
            };
        }
        return JsonSerializer.Serialize(req);
    }
}