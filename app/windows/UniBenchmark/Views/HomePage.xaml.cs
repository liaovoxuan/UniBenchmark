using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Native;

namespace UniBenchmark.Views;

public sealed partial class HomePage : Page
{
    public HomePage()
    {
        InitializeComponent();
        VersionText.Text = $"Core {UbNative.CoreVersion()} · ABI {UbNative.ub_abi_version()} · Windows x64/ARM64";
    }

    private void GoRun_Click(object sender, RoutedEventArgs e) => Frame.Navigate(typeof(RunPage));
    private void GoDevice_Click(object sender, RoutedEventArgs e) => Frame.Navigate(typeof(DevicePage));
}