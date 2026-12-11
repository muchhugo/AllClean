import AppKit
import SwiftUI

@main
struct AllCleanApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    // Only the settings are observed here, for the menu bar switch. The other objects change
    // many times a second during a scan; observing them at this level makes SwiftUI rebuild
    // every scene on each change, which froze the window and crashed with a stack overflow.
    @ObservedObject private var settings = SettingsStore.shared
    private let model = AppModel.shared
    private let tools = ToolsModel.shared
    private let updater = Updater.shared
    @State private var settingsTab = SettingsView.Tab.general

    /// The menu bar switch. macOS can write this value back while it lays out the menu bar;
    /// writing the same value again still counts as a change for SwiftUI and makes it rebuild
    /// every window, so only a real change is passed on.
    private var menuBarShown: Binding<Bool> {
        Binding(get: { settings.showMenuBar },
                set: { shown in if settings.showMenuBar != shown { settings.showMenuBar = shown } })
    }

    var body: some Scene {
        Window("AllClean", id: "main") {
            ContentView()
                .shared(model, settings, tools, updater)
                .frame(minWidth: 900, minHeight: 600)
        }
        .defaultSize(width: 1120, height: 740)
        .commands { AppCommands(model: model) }

        Window(tr("Sobre o AllClean", "About AllClean"), id: "about") {
            AboutView()
                .shared(model, settings, tools, updater)
                .frame(width: 440, height: 460)
        }
        .windowResizability(.contentSize)

        MenuBarExtra(isInserted: menuBarShown) {
            MenuBarView()
                .shared(model, settings, tools, updater)
        } label: {
            MenuBarLabel(model: model)
        }
        .menuBarExtraStyle(.window)

        Settings {
            SettingsView(tab: $settingsTab)
                .shared(model, settings, tools, updater)
        }
    }
}

struct AppCommands: Commands {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(replacing: .appInfo) {
            Button(tr("Sobre o AllClean", "About AllClean")) { openWindow(id: "about") }
        }
        CommandGroup(after: .newItem) {
            Button(tr("Analisar", "Scan")) { model.scan() }
                .keyboardShortcut("r")
        }
    }
}

/// The menu bar icon and the total next to it. Its own view, so only it redraws when the total changes.
private struct MenuBarLabel: View {
    @ObservedObject var model: AppModel

    var body: some View {
        Image(nsImage: BrandImage.menuBar)
        if model.total > 0 { Text(Fmt.short(model.total)) }
    }
}

/// Applies the chosen theme inside each window.
private struct ThemeChoice: ViewModifier {
    @ObservedObject var settings: SettingsStore

    func body(content: Content) -> some View {
        content.preferredColorScheme(settings.appearance.colorScheme)
    }
}

private extension View {
    /// Every window gets the same shared objects, the chosen theme and the brand tint.
    func shared(_ model: AppModel, _ settings: SettingsStore, _ tools: ToolsModel, _ updater: Updater) -> some View {
        environmentObject(model)
            .environmentObject(settings)
            .environmentObject(tools)
            .environmentObject(updater)
            .modifier(ThemeChoice(settings: settings))
            .tint(.brand)
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        Watchdog.start()
        // No scan at launch: it starts when the person asks for it. The build's smoke test
        // sets this variable to see a scan run on a real Mac.
        if ProcessInfo.processInfo.environment["ALLCLEAN_SCAN_ON_LAUNCH"] == "1" {
            AppModel.shared.scan()
        }
        Updater.shared.start()
        NotchController.shared.refresh()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        let settings = SettingsStore.shared
        return !settings.showMenuBar && !settings.showInNotch
    }
}
