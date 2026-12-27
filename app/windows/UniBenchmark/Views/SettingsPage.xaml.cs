using Windows.Storage.Pickers;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Native;
using UniBenchmark.Services;

namespace UniBenchmark.Views;

public sealed partial class SettingsPage : Page
{
    public SettingsPage()
    {
        InitializeComponent();
        ModelPathText.Text = EngineService.Instance.ModelPath ?? "未找到（请手动选择 gguf）";
        DbPathText.Text = EngineService.Instance.DbPath;
        AboutText.Text = $"UniBenchmark 0.2 · Core {UbNative.CoreVersion()} · ABI {UbNative.ub_abi_version()} · UBP-1.0 / UBS-1.0";
    }

    private async void PickModel_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FileOpenPicker();
        picker.FileTypeFilter.Add(".gguf");
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(App.CurrentWindow);
        WinRT.Interop.InitializeWithWindow.Initialize(picker, hwnd);
        var file = await picker.PickSingleFileAsync();
        if (file != null)
        {
            EngineService.Instance.ModelPath = file.Path;
            ModelPathText.Text = file.Path;
        }
    }
}