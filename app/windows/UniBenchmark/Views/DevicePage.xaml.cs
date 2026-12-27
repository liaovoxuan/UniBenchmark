using System.Collections.ObjectModel;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class DevicePage : Page
{
    public ObservableCollection<KeyValuePair<string, string>> Items { get; } = new();

    public DevicePage()
    {
        InitializeComponent();
        DeviceList.ItemsSource = Items;
        _ = Load();
    }

    private async Task Load()
    {
        try
        {
            var dev = await EngineService.Instance.DeviceInfo();
            Items.Clear();
            foreach (var p in dev.EnumerateObject())
            {
                Items.Add(new(p.Name, p.Value.ValueKind == JsonValueKind.String
                    ? p.Value.GetString() ?? "Unknown" : p.Value.GetRawText()));
            }
        }
        catch (Exception ex)
        {
            Items.Add(new("错误", ex.Message));
        }
    }

    private void Refresh_Click(object sender, RoutedEventArgs e) => _ = Load();
}