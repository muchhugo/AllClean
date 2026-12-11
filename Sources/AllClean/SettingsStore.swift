import SwiftUI

enum Appearance: String, CaseIterable, Identifiable, Codable {
    case system, light, dark

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return tr("Automático", "Automatic")
        case .light: return tr("Claro", "Light")
        case .dark: return tr("Escuro", "Dark")
        }
    }

    var colorScheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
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
}

@MainActor
final class SettingsStore: ObservableObject {
    static let shared = SettingsStore()

    private let defaults = UserDefaults.standard

    @Published var rules: [ExclusionRule] { didSet { save() } }
    @Published var skipRecentDays: Int { didSet { save() } }
    @Published var skipDirtyWorktrees: Bool { didSet { save() } }
    @Published var skipRunningApps: Bool { didSet { save() } }
    @Published var appearance: Appearance { didSet { save() } }
    @Published var showMenuBar: Bool { didSet { save() } }
    @Published var showDockBadge: Bool { didSet { save(); AppModel.shared.updateDockBadge() } }
    @Published var devRoots: [String] { didSet { save() } }
    @Published var showInNotch: Bool { didSet { save(); NotchController.shared.refresh() } }
    @Published var checkForUpdates: Bool { didSet { save() } }

    /// Starting "never delete" list and project folders. They come from the engine,
    /// so every interface (Mac now, maybe Windows later) starts from the same list.
    static let engineDefaults = Engine.defaults()

    static let defaultRules: [ExclusionRule] = engineDefaults.rules.map {
        ExclusionRule(kind: ExclusionRule.Kind(rawValue: $0.kind) ?? .path, value: $0.value,
                      note: $0.note ?? "", isDefault: true)
    }

    static let defaultDevRoots = engineDefaults.devRoots

    private init() {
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
    }

    private func save() {
        if let data = try? JSONEncoder().encode(rules) { defaults.set(data, forKey: "rules") }
        defaults.set(skipRecentDays, forKey: "skipRecentDays")
        defaults.set(skipDirtyWorktrees, forKey: "skipDirtyWorktrees")
        defaults.set(skipRunningApps, forKey: "skipRunningApps")
        defaults.set(appearance.rawValue, forKey: "appearance")
        defaults.set(showMenuBar, forKey: "showMenuBar")
        defaults.set(showDockBadge, forKey: "showDockBadge")
        defaults.set(devRoots, forKey: "devRoots")
        defaults.set(showInNotch, forKey: "showInNotch")
        defaults.set(checkForUpdates, forKey: "checkForUpdates")
    }

    func snapshot() -> ScanOptions {
        ScanOptions(rules: rules,
                    skipRecentDays: skipRecentDays,
                    skipDirtyWorktrees: skipDirtyWorktrees,
                    skipRunningApps: skipRunningApps,
                    devRoots: devRoots)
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
                                   note: tr("Padrão de nome, vale em qualquer pasta", "Name pattern, applies anywhere")))
    }

    func restoreDefaultRules() {
        for rule in Self.defaultRules where !rules.contains(where: { $0.value == rule.value }) {
            rules.append(rule)
        }
    }
}
