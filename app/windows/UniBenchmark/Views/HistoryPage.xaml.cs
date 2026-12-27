using System.Collections.ObjectModel;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class HistoryPage : Page
{
    public record HistoryRow(ulong RunId, string Id, string Time, string Protocol, string Status, string Score);
    public ObservableCollection<HistoryRow> Rows { get; } = new();

    public HistoryPage()
    {
        InitializeComponent();
        HistoryList.ItemsSource = Rows;
        _ = Load();
    }

    private async Task Load()
    {
        try
        {
            var hist = await EngineService.Instance.History();
            Rows.Clear();
            foreach (var h in hist.GetProperty("runs").EnumerateArray())
            {
                var score = h.TryGetProperty("total_score", out var s) && s.ValueKind == JsonValueKind.Number
                    ? $"{s.GetDouble():F0}" : "—";
                Rows.Add(new HistoryRow(
                    (ulong)h.GetProperty("run_id").GetInt64(),
                    $"#{h.GetProperty("run_id").GetInt64()}",
                    h.GetProperty("started_at").GetString() ?? "",
                    h.TryGetProperty("protocol_id", out var p) ? p.GetString() ?? "legacy-0.1" : "legacy-0.1",
                    h.GetProperty("status").GetString() ?? "",
                    score));
            }
        }
        catch { /* 空库 */ }
    }

    private void Refresh_Click(object sender, RoutedEventArgs e) => _ = Load();

    private async void History_Selected(object sender, SelectionChangedEventArgs e)
    {
        if (HistoryList.SelectedItem is HistoryRow row)
        {
            try
            {
                AppState.LastResult = await EngineService.Instance.Result(row.RunId);
                Frame.Navigate(typeof(ResultsPage));
            }
            catch { /* running 记录无结果 */ }
        }
    }
}