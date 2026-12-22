import AppKit
import UserNotifications

/// Checks made every 15 minutes while AllClean runs, from the menu bar as much as from the
/// window: a notification when the startup disk is getting full, once per episode, and, when
/// turned on, a reminder to scan a week after the last scan. The rules are the engine's.
/// Neither check scans or cleans anything.
@MainActor
final class SpaceWatch {
    static let shared = SpaceWatch()

    private var timer: Timer?
    private let defaults = UserDefaults.standard

    private init() {}

    /// The first check a minute after launch, so it never competes with the app starting.
    func start() {
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 15 * 60, repeats: true) { _ in
            Task { @MainActor in SpaceWatch.shared.check() }
        }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(60))
            SpaceWatch.shared.check()
        }
    }

    func check() {
        let settings = SettingsStore.shared
        guard settings.lowSpaceAlert || settings.scanReminder else { return }
        Self.askToNotify()
        // The last scan is kept between launches, so the week counts across them.
        if let lastScan = AppModel.shared.lastScan {
            defaults.set(lastScan.timeIntervalSince1970, forKey: "watchLastScan")
        }
        let alerted = defaults.bool(forKey: "lowSpaceAlerted")
        let lastScan = (defaults.object(forKey: "watchLastScan") as? Double).map { UInt64(max(0, $0)) }
        let lastReminder = (defaults.object(forKey: "lastScanReminder") as? Double).map { UInt64(max(0, $0)) }
        Task.detached(priority: .utility) {
            // Reading the free space Finder shows can take seconds: never on the main thread.
            let usage = DiskSpace.read(.volumeAvailableCapacityForImportantUsageKey)
                ?? DiskSpace.read(.volumeAvailableCapacityKey)
            let free = UInt64(max(0, usage?.free ?? 0))
            let request = Engine.WatchRequest(free: free, total: UInt64(max(0, usage?.total ?? 0)),
                                              lowSpaceAlerted: alerted,
                                              now: UInt64(Date().timeIntervalSince1970),
                                              lastScan: lastScan, lastReminder: lastReminder)
            guard let verdict = Engine.watch(request) else { return }
            await MainActor.run { SpaceWatch.shared.act(on: verdict, free: free) }
        }
    }

    private func act(on verdict: Engine.WatchVerdict, free: UInt64) {
        let settings = SettingsStore.shared
        if settings.lowSpaceAlert {
            if verdict.notifyLowSpace {
                let size = Fmt.bytes(Int64(clamping: free))
                tell(tr("Pouco espaço no disco", "Low disk space", "Poco espacio en el disco"),
                     tr("Só \(size) livres. Abra o AllClean para ver o que dá para liberar.",
                        "Only \(size) free. Open AllClean to see what you can free.",
                        "Solo \(size) libres. Abre AllClean para ver qué puedes liberar."))
            }
            defaults.set(verdict.lowSpaceAlerted, forKey: "lowSpaceAlerted")
        }
        if settings.scanReminder, verdict.remindToScan {
            tell(tr("Hora de uma análise", "Time for a scan", "Hora de un análisis"),
                 tr("Faz uma semana desde a última análise. O AllClean só mostra o que achar, nada sai sem você escolher.",
                    "It's been a week since the last scan. AllClean only shows what it finds; nothing goes unless you choose it.",
                    "Ha pasado una semana desde el último análisis. AllClean solo muestra lo que encuentra; nada se va sin que lo elijas."))
            defaults.set(Date().timeIntervalSince1970, forKey: "lastScanReminder")
        }
    }

    /// Turning the alert on starts a new episode, so one going on is said again.
    func lowSpaceAlertChanged() {
        defaults.set(false, forKey: "lowSpaceAlerted")
    }

    /// The week counts from when the reminder was turned on, not from a scan long ago.
    func scanReminderChanged(on: Bool) {
        if on { defaults.set(Date().timeIntervalSince1970, forKey: "lastScanReminder") }
    }

    /// A notification when AllClean is in the background; the in-app message when it's in front.
    private func tell(_ title: String, _ body: String) {
        guard !NSApplication.shared.isActive, Bundle.main.bundleURL.pathExtension == "app" else {
            AppModel.shared.toast = body
            return
        }
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        UNUserNotificationCenter.current().add(request) { error in
            if let error { NSLog("AllClean alert not posted: %@", error.localizedDescription) }
        }
    }

    private static var asked = false

    /// macOS shows its question once; asking again later is quiet.
    private static func askToNotify() {
        guard !asked, Bundle.main.bundleURL.pathExtension == "app" else { return }
        asked = true
        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
        }
    }
}
