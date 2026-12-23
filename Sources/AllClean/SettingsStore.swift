import AppKit
import SwiftUI

enum Appearance: String, CaseIterable, Identifiable, Codable {
    case system, light, dark

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return tr("Automático", "Automatic", "Automático")
        case .light: return tr("Claro", "Light", "Claro")
        case .dark: return tr("Escuro", "Dark", "Oscuro")
        }
    }

    /// Set on the whole app, so every window, menu and panel follows the same choice, and
    /// "Automatic" goes back to following the system while the app is open.
    var nsAppearance: NSAppearance? {
        switch self {
        case .system: return nil
        case .light: return NSAppearance(named: .aqua)
        case .dark: return NSAppearance(named: .darkAqua)
        }
    }

    @MainActor
    func apply() {
        NSApplication.shared.appearance = nsAppearance
    }
}

struct ExclusionRule: Identifiable, Codable, Hashable {
    enum Kind: String, Codable { case path, pattern }

    var id = UUID()
    var kind: Kind
    var value: String
    var note: String
    var isDefault = false
    var addedAt = Date()

    var expandedPath: String { Fmt.expand(value).path }
}

/// A plain copy of the settings the engine needs, so the scan can run off the main thread.
struct ScanOptions {
    var rules: [ExclusionRule]
    var skipRecentDays: Int
    var skipDirtyWorktrees: Bool
    var skipRunningApps: Bool
    var devRoots: [String]
    /// Also lists history, cookies and recent items.
    var privacy: Bool
}

@MainActor
final class SettingsStore: ObservableObject {
    static let shared = SettingsStore()

    private let defaults = UserDefaults.standard

    @Published var rules: [ExclusionRule] {
        didSet {
            save()
            // A new rule takes what it covers off the lists now, not at the next scan.
            NeverDelete.apply(NeverDelete.added(from: oldValue, to: rules))
        }
    }
    @Published var skipRecentDays: Int { didSet { save() } }
    @Published var skipDirtyWorktrees: Bool { didSet { save() } }
    @Published var skipRunningApps: Bool { didSet { save() } }
    @Published var appearance: Appearance { didSet { save(); appearance.apply() } }
    /// The app's language. Changing it switches every `tr` call at once; the windows and the
    /// notch rebuild because their root views carry `.id(settings.language)` (see `LanguageChoice`).
    @Published var language: AppLanguage {
        didSet {
            L10n.apply(language)
            save()
            translateDefaultNotes()
        }
    }
    @Published var showMenuBar: Bool { didSet { save() } }
    @Published var showDockBadge: Bool { didSet { save(); AppModel.shared.updateDockBadge() } }
    @Published var devRoots: [String] { didSet { save() } }
    @Published var showInNotch: Bool { didSet { save(); NotchController.shared.refresh() } }
    @Published var checkForUpdates: Bool { didSet { save() } }
    /// A system notification when a scan, a search or a cleanup ends while AllClean is in the background.
    @Published var notifyWhenDone: Bool { didSet { save() } }
    /// A notification when the startup disk is getting full, once per episode. On by default:
    /// it only speaks when less than 10% (at most 10 GB) is free.
    @Published var lowSpaceAlert: Bool { didSet { save(); SpaceWatch.shared.lowSpaceAlertChanged() } }
    /// A reminder to scan, a week after the last scan. Off by default. Never cleans by itself.
    @Published var scanReminder: Bool { didSet { save(); SpaceWatch.shared.scanReminderChanged(on: scanReminder) } }
    /// Cleaning deletes at once instead of using the Trash. Off unless the person turns it on.
    @Published var deleteForGood: Bool { didSet { save() } }
    /// The first-launch tour was seen or skipped.
    @Published var onboardingDone: Bool { didSet { save() } }
    /// The last scan mode chosen. The toolbar button and ⌘R run it again.
    @Published var scanMode: ScanMode { didSet { save() } }
    /// The review groups a custom scan adds to the quick one.
    @Published var customScanGroups: Set<ReviewGroup> { didSet { save() } }
    /// Shows the Privacy category: history, cookies and recent items. Off unless turned on.
    /// Turned off, what it listed leaves the lists at once.
    @Published var showPrivacyCleanup: Bool {
        didSet {
            save()
            if !showPrivacyCleanup { AppModel.shared.dropPrivacyItems() }
        }
    }

    /// The review groups the chosen mode runs after the quick part.
    var scanGroups: [ReviewGroup] { scanMode.groups(custom: customScanGroups) }

    /// Starting "never delete" list and project folders. They come from the engine,
    /// so every interface (Mac now, maybe Windows later) starts from the same list.
    /// Read each time, so the notes come in the language the app speaks now.
    static var engineDefaults: Engine.Defaults { Engine.defaults() }

    static var defaultRules: [ExclusionRule] {
        engineDefaults.rules.map {
            ExclusionRule(kind: ExclusionRule.Kind(rawValue: $0.kind) ?? .path, value: $0.value,
                          note: $0.note ?? "", isDefault: true)
        }
    }

    static var defaultDevRoots: [String] { engineDefaults.devRoots }

    private init() {
        // The language goes first: everything below, and every view after it, reads it through `tr`.
        let savedLanguage = AppLanguage(rawValue: defaults.string(forKey: "language") ?? "") ?? .system
        L10n.apply(savedLanguage)
        language = savedLanguage
        if let data = defaults.data(forKey: "rules"),
           let saved = try? JSONDecoder().decode([ExclusionRule].self, from: data) {
            rules = saved
        } else {
            rules = Self.defaultRules
        }
        skipRecentDays = defaults.object(forKey: "skipRecentDays") as? Int ?? 7
        skipDirtyWorktrees = defaults.object(forKey: "skipDirtyWorktrees") as? Bool ?? true
        skipRunningApps = defaults.object(forKey: "skipRunningApps") as? Bool ?? true
        appearance = Appearance(rawValue: defaults.string(forKey: "appearance") ?? "") ?? .system
        showMenuBar = defaults.object(forKey: "showMenuBar") as? Bool ?? true
        showDockBadge = defaults.object(forKey: "showDockBadge") as? Bool ?? true
        devRoots = defaults.stringArray(forKey: "devRoots") ?? Self.defaultDevRoots
        showInNotch = defaults.object(forKey: "showInNotch") as? Bool ?? NotchController.mainScreenHasNotch
        checkForUpdates = defaults.object(forKey: "checkForUpdates") as? Bool ?? true
        notifyWhenDone = defaults.object(forKey: "notifyWhenDone") as? Bool ?? true
        lowSpaceAlert = defaults.object(forKey: "lowSpaceAlert") as? Bool ?? true
        scanReminder = defaults.object(forKey: "scanReminder") as? Bool ?? false
        deleteForGood = defaults.object(forKey: "deleteForGood") as? Bool ?? false
        onboardingDone = defaults.object(forKey: "onboardingDone") as? Bool ?? false
        // Full by default: its quick part shows as fast as a quick scan, and the rest fills in after.
        scanMode = ScanMode(rawValue: defaults.string(forKey: "scanMode") ?? "") ?? .full
        customScanGroups = defaults.stringArray(forKey: "customScanGroups")
            .map { Set($0.compactMap(ReviewGroup.init(rawValue:))) } ?? Set(ReviewGroup.allCases)
        showPrivacyCleanup = defaults.object(forKey: "showPrivacyCleanup") as? Bool ?? false
        translateDefaultNotes()
    }

    private func save() {
        if let data = try? JSONEncoder().encode(rules) { defaults.set(data, forKey: "rules") }
        defaults.set(skipRecentDays, forKey: "skipRecentDays")
        defaults.set(skipDirtyWorktrees, forKey: "skipDirtyWorktrees")
        defaults.set(skipRunningApps, forKey: "skipRunningApps")
        defaults.set(appearance.rawValue, forKey: "appearance")
        defaults.set(language.rawValue, forKey: "language")
        defaults.set(showMenuBar, forKey: "showMenuBar")
        defaults.set(showDockBadge, forKey: "showDockBadge")
        defaults.set(devRoots, forKey: "devRoots")
        defaults.set(showInNotch, forKey: "showInNotch")
        defaults.set(checkForUpdates, forKey: "checkForUpdates")
        defaults.set(notifyWhenDone, forKey: "notifyWhenDone")
        defaults.set(lowSpaceAlert, forKey: "lowSpaceAlert")
        defaults.set(scanReminder, forKey: "scanReminder")
        defaults.set(deleteForGood, forKey: "deleteForGood")
        defaults.set(onboardingDone, forKey: "onboardingDone")
        defaults.set(scanMode.rawValue, forKey: "scanMode")
        defaults.set(customScanGroups.map(\.rawValue).sorted(), forKey: "customScanGroups")
        defaults.set(showPrivacyCleanup, forKey: "showPrivacyCleanup")
    }

    func snapshot() -> ScanOptions {
        ScanOptions(rules: rules,
                    skipRecentDays: skipRecentDays,
                    skipDirtyWorktrees: skipDirtyWorktrees,
                    skipRunningApps: skipRunningApps,
                    devRoots: devRoots,
                    privacy: showPrivacyCleanup)
    }

    func protect(path: String, note: String) {
        let value = Fmt.tildePath(path)
        guard !rules.contains(where: { $0.kind == .path && $0.value == value }) else { return }
        rules.append(ExclusionRule(kind: .path, value: value, note: note))
    }

    func protect(pattern: String) {
        let value = pattern.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty, !rules.contains(where: { $0.kind == .pattern && $0.value == value }) else { return }
        rules.append(ExclusionRule(kind: .pattern, value: value,
                                   note: tr("Padrão de nome, vale em qualquer pasta", "Name pattern, applies anywhere",
                                            "Patrón de nombre, vale en cualquier carpeta")))
    }

    /// The notes of the starting rules come from the engine in one language and are saved with
    /// the list. This rewrites them in the language the app speaks now.
    private func translateDefaultNotes() {
        var notes: [String: String] = [:]
        for rule in Self.defaultRules where notes[rule.value] == nil { notes[rule.value] = rule.note }
        let updated = rules.map { rule -> ExclusionRule in
            guard rule.isDefault, let note = notes[rule.value], note != rule.note else { return rule }
            var copy = rule
            copy.note = note
            return copy
        }
        if updated != rules { rules = updated }
    }

    func restoreDefaultRules() {
        for rule in Self.defaultRules where !rules.contains(where: { $0.value == rule.value }) {
            rules.append(rule)
        }
    }
}
