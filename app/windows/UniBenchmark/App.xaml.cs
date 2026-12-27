using Microsoft.UI.Xaml;

namespace UniBenchmark;

public partial class App : Application
{
    private Window? _window;
    public static Window? CurrentWindow { get; private set; }

    public App()
    {
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _window = new MainWindow();
        CurrentWindow = _window;
        _window.Activate();
    }
}