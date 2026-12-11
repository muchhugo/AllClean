import AppKit
import SwiftUI

@main
struct AllCleanApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var model = AppModel.shared
    @StateObject private var settings = SettingsStore.shared

    var body: some Scene {
        Window("AllClean", id: "main") {
            ContentView()
                .environmentObject(model)
                .environmentObject(settings)
                .preferredColorScheme(settings.appearance.colorScheme)
                .frame(minWidth: 900, minHeight: 600)
        }
        .defaultSize(width: 1120, height: 740)
        .commands {
            CommandGroup(after: .newItem) {
                Button(tr("Varrer de novo", "Scan again")) { model.scan() }
                    .keyboardShortcut("r")
                    .disabled(model.isScanning)
            }
        }

        MenuBarExtra(isInserted: $settings.showMenuBar) {
            MenuBarView()
                .environmentObject(model)
                .environmentObject(settings)
                .preferredColorScheme(settings.appearance.colorScheme)
        } label: {
            Label(model.total > 0 ? Fmt.short(model.total) : "AllClean", systemImage: "sparkles")
                .labelStyle(.titleAndIcon)
        }
        .menuBarExtraStyle(.window)

        Settings {
            ExceptionsView()
                .environmentObject(model)
                .environmentObject(settings)
                .preferredColorScheme(settings.appearance.colorScheme)
                .frame(width: 620, height: 640)
        }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        AppModel.shared.scan()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        !SettingsStore.shared.showMenuBar
    }
}
