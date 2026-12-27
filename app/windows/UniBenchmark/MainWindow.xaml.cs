using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using UniBenchmark.Views;

namespace UniBenchmark;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        Title = "UniBenchmark";
        AppWindow.SetIcon(System.IO.Path.Combine(System.AppContext.BaseDirectory, "Assets", "UniBenchmark.ico"));
        NavView.SelectedItem = NavView.MenuItems[0];
        ContentFrame.Navigate(typeof(HomePage));
    }

    private void NavView_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is NavigationViewItem item && item.Tag is string tag)
        {
            var page = tag switch
            {
                "Home" => typeof(HomePage),
                "Device" => typeof(DevicePage),
                "Run" => typeof(RunPage),
                "Results" => typeof(ResultsPage),
                "History" => typeof(HistoryPage),
                "AiDetail" => typeof(AiDetailPage),
                "Settings" => typeof(SettingsPage),
                _ => typeof(HomePage),
            };
            ContentFrame.Navigate(page);
        }
    }
}