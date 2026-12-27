using System.Collections.ObjectModel;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class RunPage : Page
{
    public record LiveRow(string Module, string Test, string ValueText, string ScoreText);
    public ObservableCollection<LiveRow> Rows { get; } = new();

    public RunPage()
    {
        InitializeComponent();
        LiveList.ItemsSource = Rows;
        EngineService.Instance.EventReceived += OnEvent;
        Unloaded += (_, _) => EngineService.Instance.EventReceived -= OnEvent;
        StatusText.Text = AppState.StatusText;
        ProgBar.Value = AppState.Progress;
    }

    private void Protocol_Changed(object sender, SelectionChangedEventArgs e)
    {
        AppState.Protocol = ProtocolBox.SelectedIndex == 0 ? "UBP-1.0" : "legacy-0.1";
        ProtocolHint.Text = AppState.Protocol == "UBP-1.0" ? "UBS-1.0 评分 · 5/3 次重复测量" : "旧评分体系（历史兼容）";
    }

    private void Backend_Changed(object sender, SelectionChangedEventArgs e) =>
        AppState.AiBackend = BackendBox.SelectedIndex == 0 ? "cpu" : "vulkan";

    private void Ai_Toggled(object sender, RoutedEventArgs e) =>
        AiPanel.Visibility = AiBox.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;

    private async void Start_Click(object sender, RoutedEventArgs e)
    {
        if (AppState.IsRunning) return;
        AppState.RunCpu = CpuBox.IsChecked == true;
        AppState.RunMemory = MemBox.IsChecked == true;
        AppState.RunStorage = StoBox.IsChecked == true;
        AppState.RunAi = AiBox.IsChecked == true;
        AppState.AiThreads = (int)ThreadsBox.Value;
        AppState.SustainedSecs = (int)SustainedBox.Value;
        if (AppState.RunAi && EngineService.Instance.ModelPath == null)
        {
            ErrorBar.Message = "未找到 LocalAI 模型文件（Assets/localai-pro-birthday-q4_k_m.gguf）";
            ErrorBar.IsOpen = true;
            return;
        }
        Rows.Clear();
        AppState.LiveTests.Clear();
        ErrorBar.IsOpen = false;
        try
        {
            AppState.RunId = await EngineService.Instance.Start(AppState.BuildRequest());
            AppState.IsRunning = true;
            AppState.StatusText = "测试进行中";
            StatusText.Text = AppState.StatusText;
            StartBtn.IsEnabled = false;
            CancelBtn.IsEnabled = true;
        }
        catch (Exception ex)
        {
            ErrorBar.Message = ex.Message;
            ErrorBar.IsOpen = true;
        }
    }

    private void Cancel_Click(object sender, RoutedEventArgs e)
    {
        EngineService.Instance.Cancel(AppState.RunId);
        StatusText.Text = "取消中…";
    }

    private async void OnEvent(JsonElement ev)
    {
        var type = ev.GetProperty("type").GetString();
        switch (type)
        {
            case "progress":
                AppState.Progress = ev.GetProperty("progress").GetDouble();
                AppState.CurrentModule = ev.GetProperty("module").GetString() ?? "";
                AppState.CurrentTest = ev.GetProperty("test").GetString() ?? "";
                ProgBar.Value = AppState.Progress;
                CurrentText.Text = $"{AppState.CurrentModule} / {AppState.CurrentTest}";
                break;
            case "test_done":
                var score = ev.TryGetProperty("score", out var s) && s.ValueKind == JsonValueKind.Number
                    ? s.GetDouble() : (double?)null;
                Rows.Add(new LiveRow(
                    ev.GetProperty("module").GetString() ?? "",
                    ev.GetProperty("test").GetString() ?? "",
                    $"{ev.GetProperty("value").GetDouble():F2} {ev.GetProperty("unit").GetString()}",
                    score.HasValue ? $"{score.Value:F0}" : "—"));
                break;
            case "error":
                ErrorBar.Message = ev.GetProperty("message").GetString();
                ErrorBar.IsOpen = true;
                break;
            case "run_done":
                AppState.IsRunning = false;
                var status = ev.GetProperty("status").GetString();
                AppState.StatusText = status == "completed" ? "测试完成" : status == "cancelled" ? "已取消" : "完成（含错误）";
                StatusText.Text = AppState.StatusText;
                StartBtn.IsEnabled = true;
                CancelBtn.IsEnabled = false;
                try
                {
                    AppState.LastResult = await EngineService.Instance.Result(AppState.RunId);
                }
                catch { /* 结果页会提示 */ }
                break;
        }
    }
}