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
        .commands { AppCommands(model: model, language: settings.language) }

        Window(tr("Sobre o AllClean", "About AllClean", "Acerca de AllClean"), id: "about") {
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
    /// Not read in the body: a new value makes SwiftUI build the menu items again, in the new language.
    let language: AppLanguage
    @Environment(\.openWindow) private var openWindow

    var body: some Commands {
        CommandGroup(replacing: .appInfo) {
            Button(tr("Sobre o AllClean", "About AllClean", "Acerca de AllClean")) { openWindow(id: "about") }
        }
        CommandGroup(after: .newItem) {
            Button(tr("Analisar", "Scan", "Analizar")) { model.scan() }
                .keyboardShortcut("r")
        }
    }
}

/// The menu bar icon and the total next to it. Its own view, so only it redraws when the total changes.
private struct MenuBarLabel: View {
    @ObservedObject var model: AppModel
    // The review groups' lists count in the total too.
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared

    var body: some View {
        let total = FreeableSpace.current.total
        Image(nsImage: BrandImage.menuBar)
        if total > 0 { Text(Fmt.short(total)) }
    }
}

/// Rebuilds a window's whole content when the app's language changes, so every `tr` call in it
/// runs again. Each window's root view and the notch get it. View state inside is reset, like
/// the page open in the main window; the shared models keep their data.
struct LanguageChoice: ViewModifier {
    @ObservedObject var settings: SettingsStore

    func body(content: Content) -> some View {
        content.id(settings.language)
    }
}

private extension View {
    /// Every window gets the same shared objects, the brand tint and a rebuild when the language
    /// changes. The theme is set once for the whole app, in `Appearance.apply()`.
    func shared(_ model: AppModel, _ settings: SettingsStore, _ tools: ToolsModel, _ updater: Updater) -> some View {
        environmentObject(model)
            .environmentObject(settings)
            .environmentObject(tools)
            .environmentObject(updater)
            .tint(.brand)
            .modifier(LanguageChoice(settings: settings))
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        Watchdog.start()
        SettingsStore.shared.appearance.apply()
        // No scan at launch: it starts when the person asks for it. The build's smoke test
        // sets these variables to see a scan run on a real Mac, in a given mode.
        let env = ProcessInfo.processInfo.environment
        if env["ALLCLEAN_SCAN_ON_LAUNCH"] == "1" {
            AppModel.shared.scan(mode: env["ALLCLEAN_SCAN_MODE"].flatMap(ScanMode.init(rawValue:)))
        }
        Updater.shared.start()
        SpaceWatch.shared.start()
        NotchController.shared.refresh()
        AppModel.shared.refreshFullDiskAccess()
    }

    /// Coming back from System Settings is when Full Disk Access usually changes.
    func applicationDidBecomeActive(_ notification: Notification) {
        AppModel.shared.refreshFullDiskAccess()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        let settings = SettingsStore.shared
        return !settings.showMenuBar && !settings.showInNotch
    }
}
