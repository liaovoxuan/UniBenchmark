using System.Collections.ObjectModel;
using System.Text.Json;
using Windows.Storage.Pickers;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class ResultsPage : Page
{
    public record ModuleRow(string Name, string Detail, string Score);
    public ObservableCollection<ModuleRow> Rows { get; } = new();

    public ResultsPage()
    {
        InitializeComponent();
        ModuleList.ItemsSource = Rows;
        Loaded += (_, _) => Render();
    }

    private void Render()
    {
        if (AppState.LastResult is not JsonElement r) { NoResult.Visibility = Visibility.Visible; ResultPanel.Visibility = Visibility.Collapsed; return; }
        NoResult.Visibility = Visibility.Collapsed;
        ResultPanel.Visibility = Visibility.Visible;
        var scores = r.GetProperty("scores");
        double? total = null;
        if (scores.TryGetProperty("overall_v1", out var ov) && ov.ValueKind == JsonValueKind.Number)
        {
            total = ov.GetDouble(); TotalLabel.Text = "Overall v1";
        }
        else if (scores.TryGetProperty("total", out var t) && t.ValueKind == JsonValueKind.Number)
        {
            total = t.GetDouble(); TotalLabel.Text = "总分（Legacy）";
        }
        TotalScore.Text = total.HasValue ? $"{total.Value:F1}" : "—";
        MetaText.Text = $"run #{r.GetProperty("run_id").GetInt64()} · {r.GetProperty("protocol_id").GetString()} / {r.GetProperty("score_schema_id").GetString()} · 算法 v{r.GetProperty("algo_version").GetInt32()}";
        Rows.Clear();
        foreach (var m in r.GetProperty("modules").EnumerateArray())
        {
            var tests = m.GetProperty("tests");
            var detail = string.Join("  ", tests.EnumerateArray().Select(t =>
                $"{t.GetProperty("id").GetString()}={t.GetProperty("value").GetDouble():F2}{t.GetProperty("unit").GetString()}"));
            var sc = m.TryGetProperty("score", out var s) && s.ValueKind == JsonValueKind.Number ? $"{s.GetDouble():F0}" : "—";
            Rows.Add(new ModuleRow(m.GetProperty("id").GetString() ?? "", detail, sc));
        }
    }

    private async void Export(string format)
    {
        if (AppState.LastResult is not JsonElement r) return;
        var picker = new FileSavePicker();
        picker.SuggestedFileName = $"UniBenchmark-{r.GetProperty("run_id").GetInt64()}";
        picker.FileTypeChoices.Add(format.ToUpper(), new List<string> { $".{format}" });
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(App.CurrentWindow);
        WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
        var file = await picker.PickSaveFileAsync();
        if (file == null) return;
        try
        {
            await EngineService.Instance.Export((ulong)r.GetProperty("run_id").GetInt64(), file.Path, format);
            ExportBar.Message = $"已导出：{file.Path}";
            ExportBar.Severity = InfoBarSeverity.Success;
        }
        catch (Exception ex)
        {
            ExportBar.Message = ex.Message;
            ExportBar.Severity = InfoBarSeverity.Error;
        }
        ExportBar.IsOpen = true;
    }

    private void ExportJson_Click(object sender, RoutedEventArgs e) => Export("json");
    private void ExportHtml_Click(object sender, RoutedEventArgs e) => Export("html");
}