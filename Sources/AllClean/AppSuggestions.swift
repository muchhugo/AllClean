import Foundation

/// Reads when each app was last opened, from Spotlight's `kMDItemLastUsedDate`.
/// Spotlight doesn't always know (indexing turned off, an app copied over and never opened),
/// and then the date is simply missing: an unknown date never counts as "not used".
enum AppUsage {
    private static let lastUsedKey = "kMDItemLastUsedDate"

    /// The last-opened date of every app Spotlight knows, by path. Asks Spotlight once per
    /// app, so call it off the main thread.
    static func lastOpened(_ paths: [String]) -> [String: Date] {
        var dates: [String: Date] = [:]
        for path in paths {
            if let date = lastOpened(path) {
                dates[path] = date
            }
        }
        return dates
    }

    private static func lastOpened(_ path: String) -> Date? {
        guard let item = NSMetadataItem(url: URL(fileURLWithPath: path)) else { return nil }
        return item.value(forAttribute: lastUsedKey) as? Date
    }
}

/// Apps worth a look in the uninstaller: the ones not opened in a long time and the ones whose
/// caches grew large. Only a hint: nothing is ever picked for removal because of it.
enum AppSuggestions {
    /// An app not opened for this many days is suggested.
    static let unusedDays = 180
    /// An app whose caches take at least this much is suggested.
    static let largeCacheBytes: Int64 = 1_000_000_000

    enum Reason: Hashable {
        case unused(days: Int)
        case largeCache(bytes: Int64)

        var text: String {
            switch self {
            case .unused(let days) where days >= 365:
                let years = days / 365
                return years == 1
                    ? tr("Não abre há mais de 1 ano", "Not opened in over a year", "Sin abrir desde hace más de 1 año")
                    : tr("Não abre há \(years) anos", "Not opened in \(years) years",
                         "Sin abrir desde hace \(years) años")
            case .unused(let days):
                let months = days / 30
                return tr("Não abre há \(months) meses", "Not opened in \(months) months",
                          "Sin abrir desde hace \(months) meses")
            case .largeCache(let bytes):
                let size = Fmt.bytes(bytes)
                return tr("\(size) de cache", "\(size) of cache", "\(size) de caché")
            }
        }
    }

    /// Why an app is suggested, or nothing when it isn't. An app that is open now is in use,
    /// so only its cache can make it a suggestion.
    static func reasons(for app: Engine.InstalledApp, lastOpened: Date?, now: Date) -> [Reason] {
        guard canSuggest(app) else { return [] }
        var found: [Reason] = []
        if !app.running, let lastOpened {
            let days = Int(now.timeIntervalSince(lastOpened) / 86_400)
            if days >= unusedDays {
                found.append(.unused(days: days))
            }
        }
        let cache = app.cacheSize ?? 0
        if cache >= largeCacheBytes {
            found.append(.largeCache(bytes: cache))
        }
        return found
    }

    /// The suggested apps, the ones that would free the most first.
    static func list(apps: [Engine.InstalledApp], lastOpened: [String: Date], now: Date) -> [AppSuggestion] {
        apps.compactMap { app in
            let why = Self.reasons(for: app, lastOpened: lastOpened[app.path], now: now)
            return why.isEmpty ? nil : AppSuggestion(app: app, reasons: why)
        }
        .sorted { $0.reclaimable > $1.reclaimable }
    }

    /// One line with every reason, like "Não abre há 8 meses · 3,2 GB de cache".
    static func describe(_ reasons: [Reason]) -> String {
        reasons.map(\.text).joined(separator: " · ")
    }

    /// The months in `unusedDays`, for the text that explains the suggestions.
    static var unusedMonths: Int { unusedDays / 30 }

    /// Apple's apps and AllClean itself are never suggested. The engine leaves them out of the
    /// list already; this keeps it true whatever the list holds.
    private static func canSuggest(_ app: Engine.InstalledApp) -> Bool {
        let id = app.bundleId.lowercased()
        if id.isEmpty || id.hasPrefix("com.apple.") || app.path.hasPrefix("/System/") {
            return false
        }
        if let own = Bundle.main.bundleIdentifier?.lowercased(), id == own {
            return false
        }
        return true
    }
}

/// An app the uninstaller suggests, with why.
struct AppSuggestion: Identifiable {
    let app: Engine.InstalledApp
    let reasons: [AppSuggestions.Reason]

    var id: String { app.id }

    /// Not opened in a long time, so the whole app is worth removing, not only its cache.
    var isUnused: Bool {
        reasons.contains { reason in
            if case .unused = reason { return true }
            return false
        }
    }

    /// What acting on the suggestion frees: the whole app when it isn't used, its cache otherwise.
    var reclaimable: Int64 { isUnused ? app.total : (app.cacheSize ?? 0) }
}
