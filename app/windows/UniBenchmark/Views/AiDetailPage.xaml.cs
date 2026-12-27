using System.Collections.ObjectModel;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class AiDetailPage : Page
{
    public record ScoreRow(string Name, string Value, string Score);
    public ObservableCollection<ScoreRow> Rows { get; } = new();

    public AiDetailPage()
    {
        InitializeComponent();
        ScoreList.ItemsSource = Rows;
        Loaded += (_, _) => Render();
    }

    private void Render()
    {
        if (AppState.LastResult is not JsonElement r) return;
        JsonElement ai = default;
        bool found = false;
        foreach (var m in r.GetProperty("modules").EnumerateArray())
            if (m.GetProperty("id").GetString() == "ai") { ai = m; found = true; break; }
        if (!found) return;
        NoData.Visibility = Visibility.Collapsed;
        Panel.Visibility = Visibility.Visible;
        var extra = ai.GetProperty("extra");
        ModelInfo.Text = $"模型：{extra.GetProperty("model_desc").GetString()} · SHA-256 {extra.GetProperty("model_sha256").GetString()?[..16]}… · 后端 {extra.GetProperty("backend").GetString()} · 线程 {extra.GetProperty("threads").GetInt32()}";
        EngineInfo.Text = extra.GetProperty("engine").GetRawText();
        Rows.Clear();
        foreach (var t in ai.GetProperty("tests").EnumerateArray())
        {
            var sc = t.TryGetProperty("score", out var s) && s.ValueKind == JsonValueKind.Number ? $"{s.GetDouble():F0}" : "—";
            Rows.Add(new ScoreRow(t.GetProperty("id").GetString() ?? "",
                $"{t.GetProperty("value").GetDouble():F3} {t.GetProperty("unit").GetString()}", sc));
        }
    }
}