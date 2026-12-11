import AppKit
import SwiftUI

@main
struct AllCleanApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var model = AppModel.shared
    @StateObject private var settings = SettingsStore.shared
    @StateObject private var tools = ToolsModel.shared
    @StateObject private var updater = Updater.shared
    @State private var settingsTab = SettingsView.Tab.general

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

        MenuBarExtra(isInserted: $settings.showMenuBar) {
            MenuBarView()
                .shared(model, settings, tools, updater)
        } label: {
            Image(nsImage: BrandImage.menuBar)
            if model.total > 0 { Text(Fmt.short(model.total)) }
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
            Button(tr("Analisar de novo", "Scan again")) { model.scan() }
                .keyboardShortcut("r")
                .disabled(model.isScanning)
        }
    }
}

private extension View {
    /// Every window gets the same shared objects and the chosen theme.
    func shared(_ model: AppModel, _ settings: SettingsStore, _ tools: ToolsModel, _ updater: Updater) -> some View {
        environmentObject(model)
            .environmentObject(settings)
            .environmentObject(tools)
            .environmentObject(updater)
            .preferredColorScheme(settings.appearance.colorScheme)
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        AppModel.shared.scan()
        Updater.shared.start()
        NotchController.shared.refresh()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        let settings = SettingsStore.shared
        return !settings.showMenuBar && !settings.showInNotch
    }
}
