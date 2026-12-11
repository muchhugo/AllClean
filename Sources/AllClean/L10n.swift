import Foundation

/// Tiny two-language helper: Portuguese when the Mac is set to Portuguese, English otherwise.
enum L10n {
    static let isPortuguese: Bool = {
        let lang = Locale.preferredLanguages.first ?? "en"
        return lang.lowercased().hasPrefix("pt")
    }()
}

func tr(_ pt: String, _ en: String) -> String {
    L10n.isPortuguese ? pt : en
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
            return y == 1 ? tr("Sem uso há 1 ano", "Unused for 1 year")
                          : tr("Sem uso há \(y) anos", "Unused for \(y) years")
        }
        if days >= 60 {
            let m = days / 30
            return tr("Sem uso há \(m) meses", "Unused for \(m) months")
        }
        return tr("Sem uso há \(days) dias", "Unused for \(days) days")
    }

    static func relative(_ date: Date) -> String {
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .full
        return f.localizedString(for: date, relativeTo: Date())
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
