import AppKit
import UserNotifications

/// System notifications for work that ends while AllClean is in the background: a scan, a
/// search for large files, the app list and a cleanup. While the window is in front, the
/// in-app message is enough, so nothing is posted then.
@MainActor
enum Notifier {
    private static var asked = false

    /// Asks macOS once per launch, when the person starts something that may end in the background.
    static func prepare() {
        guard SettingsStore.shared.notifyWhenDone, !asked, isAppBundle else { return }
        asked = true
        Task {
            _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
        }
    }

    static func post(_ title: String, _ body: String) {
        guard SettingsStore.shared.notifyWhenDone, !NSApplication.shared.isActive, isAppBundle else { return }
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.sound = .default
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        UNUserNotificationCenter.current().add(request) { error in
            if let error { NSLog("AllClean notification not posted: %@", error.localizedDescription) }
        }
    }

    /// The notification center only works for a real app bundle, not for a bare binary.
    private static var isAppBundle: Bool { Bundle.main.bundleURL.pathExtension == "app" }
}
