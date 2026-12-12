import Foundation

/// The languages the app speaks. `system` follows the Mac's preferred language.
enum AppLanguage: String, CaseIterable, Identifiable, Codable {
    case system, en, es, pt

    var id: String { rawValue }

    /// Each language is written in itself, so anyone can find theirs.
    var title: String {
        switch self {
        case .system: return tr("Sistema", "System", "Sistema")
        case .en: return "English"
        case .es: return "Español"
        case .pt: return "Português"
        }
    }

    /// The language actually used: `system` becomes Portuguese or Spanish when the Mac's
    /// first preferred language is one of them, English otherwise.
    var resolved: AppLanguage {
        guard self == .system else { return self }
        let first = (Locale.preferredLanguages.first ?? "en").lowercased()
        if first.hasPrefix("pt") { return .pt }
        if first.hasPrefix("es") { return .es }
        return .en
    }
}

/// Three-language helper: English, Spanish and Portuguese, following the Mac or the choice in Settings.
enum L10n {
    /// The language `tr` uses right now, never `.system`. Written only on the main thread, by
    /// `apply(_:)`: once at launch, before any view is built, and again when the person picks
    /// another language in Settings. The engine requests built off the main thread read it too;
    /// during a switch they may see the old or the new language, and either is fine.
    nonisolated(unsafe) private(set) static var current: AppLanguage = AppLanguage.system.resolved

    /// Switches every `tr` call to this language from now on. Windows rebuild on their own,
    /// since their root views carry `.id(settings.language)`.
    @MainActor
    static func apply(_ language: AppLanguage) {
        current = language.resolved
    }

    /// The language code the Rust engine expects.
    static var engineCode: String {
        switch current {
        case .pt: return "pt"
        case .es: return "es"
        case .en, .system: return "en"
        }
    }

    /// For formatters, so dates read in the app's language.
    static var locale: Locale {
        switch current {
        case .pt: return Locale(identifier: "pt_BR")
        case .es: return Locale(identifier: "es")
        case .en, .system: return Locale(identifier: "en")
        }
    }
}

/// Picks the text for the current language. Always pass all three, so nothing falls back silently.
func tr(_ pt: String, _ en: String, _ es: String) -> String {
    switch L10n.current {
    case .pt: return pt
    case .es: return es
    case .en, .system: return en
    }
}

enum Fmt {
    static func bytes(_ b: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: b, countStyle: .file)
    }

    /// Short label for the Dock badge and the menu bar, like "18 GB".
    static func short(_ b: Int64) -> String {
        let gb = Double(b) / 1_000_000_000
        if gb >= 10 { return "\(Int(gb.rounded())) GB" }
        if gb >= 1 { return String(format: "%.1f GB", gb) }
        return "\(max(1, Int(Double(b) / 1_000_000))) MB"
    }

    static func age(days: Int) -> String {
        if days >= 365 {
            let y = days / 365
            return y == 1 ? tr("Sem uso há 1 ano", "Unused for 1 year", "Sin usar desde hace 1 año")
                          : tr("Sem uso há \(y) anos", "Unused for \(y) years", "Sin usar desde hace \(y) años")
        }
        if days >= 60 {
            let m = days / 30
            return tr("Sem uso há \(m) meses", "Unused for \(m) months", "Sin usar desde hace \(m) meses")
        }
        return tr("Sem uso há \(days) dias", "Unused for \(days) days", "Sin usar desde hace \(days) días")
    }

    static func relative(_ date: Date) -> String {
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .full
        f.locale = L10n.locale
        return f.localizedString(for: date, relativeTo: Date())
    }

    /// A day like "Dec 12, 2026", in the app's language. Used in the notes of the "never delete" list.
    static func day(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = L10n.locale
        f.dateStyle = .medium
        f.timeStyle = .none
        return f.string(from: date)
    }

    static func tildePath(_ path: String) -> String {
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        if path == home { return "~" }
        if path.hasPrefix(home + "/") { return "~" + path.dropFirst(home.count) }
        return path
    }

    static func expand(_ path: String) -> URL {
        URL(fileURLWithPath: (path as NSString).expandingTildeInPath).standardizedFileURL
    }
}
