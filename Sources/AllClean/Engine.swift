import Foundation
import CAllCleanEngine

/// The Swift side of the Rust engine in engine/.
/// Scanning, the "never delete" rules and moving to the Trash all happen there;
/// this file only turns Swift values into JSON and back.
enum Engine {
    // MARK: - Messages shared with the engine (JSON)

    struct Rule: Codable {
        var kind: String
        var value: String
        var note: String?
    }

    struct Running: Codable {
        var bundleIds: [String]
        var names: [String]
    }

    struct ScanRequest: Codable {
        var lang: String
        var rules: [Rule]
        var skipRecentDays: Int
        var skipDirtyWorktrees: Bool
        var skipRunningApps: Bool
        var devRoots: [String]
        var running: Running
    }

    struct Item: Codable {
        var path: String
        var name: String
        var category: String
        var size: Int64
        var modified: Double?
        var ageDays: Int
        var tag: String
        var tagKind: String
        var safeCache: Bool
        var preselect: Bool
        var gitRepo: String?
    }

    struct ScanResult: Codable {
        var items: [Item]
        var fullDiskAccess: Bool
    }

    struct TrashTarget: Codable {
        var path: String
        var gitRepo: String?
    }

    struct TrashRequest: Codable {
        var items: [TrashTarget]
    }

    struct TrashResult: Codable {
        var done: [String]
        var failed: [String]
    }

    struct Defaults: Codable {
        var rules: [Rule]
        var devRoots: [String]
    }

    private struct Failure: Codable {
        var error: String
    }

    static var language: String { L10n.isPortuguese ? "pt" : "en" }

    // MARK: - Calls

    /// Reads a string the engine returned, then hands it back to the engine to free.
    private static func take(_ pointer: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let pointer else { return nil }
        defer { allclean_free_string(pointer) }
        return Data(String(cString: pointer).utf8)
    }

    private static func decode<T: Decodable>(_ type: T.Type, _ data: Data?) -> T? {
        guard let data else { return nil }
        if let value = try? JSONDecoder().decode(T.self, from: data) { return value }
        if let failure = try? JSONDecoder().decode(Failure.self, from: data) {
            NSLog("AllClean engine: %@", failure.error)
        }
        return nil
    }

    private static func json<T: Encodable>(_ value: T) -> String {
        guard let data = try? JSONEncoder().encode(value) else { return "{}" }
        return String(decoding: data, as: UTF8.self)
    }

    private final class ProgressBox {
        let report: (String) -> Void
        init(_ report: @escaping (String) -> Void) { self.report = report }
    }

    /// Runs a full scan. Blocks until done, so call it off the main thread.
    static func scan(options: ScanOptions, running: Running,
                     progress: @escaping (String) -> Void) -> (items: [FoundItem], fullDiskAccess: Bool) {
        let request = ScanRequest(
            lang: language,
            rules: options.rules.map { Rule(kind: $0.kind.rawValue, value: $0.value, note: nil) },
            skipRecentDays: options.skipRecentDays,
            skipDirtyWorktrees: options.skipDirtyWorktrees,
            skipRunningApps: options.skipRunningApps,
            devRoots: options.devRoots,
            running: running)

        let box = Unmanaged.passRetained(ProgressBox(progress))
        defer { box.release() }
        let callback: allclean_progress_fn = { message, context in
            guard let message, let context else { return }
            let box = Unmanaged<ProgressBox>.fromOpaque(context).takeUnretainedValue()
            box.report(String(cString: message))
        }
        let data = json(request).withCString { allclean_scan($0, callback, box.toOpaque()) }
        guard let result = decode(ScanResult.self, take(data)) else {
            return ([], hasFullDiskAccess())
        }
        return (result.items.map(FoundItem.init(engine:)), result.fullDiskAccess)
    }

    /// Moves the items to the Trash. Returns the paths that are gone and the ones that failed.
    static func moveToTrash(_ items: [FoundItem]) -> TrashResult {
        let request = TrashRequest(items: items.map { TrashTarget(path: $0.url.path, gitRepo: $0.gitRepo?.path) })
        let data = json(request).withCString { allclean_move_to_trash($0) }
        return decode(TrashResult.self, take(data)) ?? TrashResult(done: [], failed: items.map { $0.url.path })
    }

    static func defaults() -> Defaults {
        let data = language.withCString { allclean_defaults($0) }
        return decode(Defaults.self, take(data)) ?? Defaults(rules: [], devRoots: [])
    }

    static func hasFullDiskAccess() -> Bool {
        allclean_has_full_disk_access()
    }

    static var version: String {
        guard let data = take(allclean_engine_version()) else { return "?" }
        return String(decoding: data, as: UTF8.self)
    }
}

extension FoundItem {
    init(engine item: Engine.Item) {
        let kind: TagKind
        switch item.tagKind {
        case "cache": kind = .cache
        case "old": kind = .old
        case "gone": kind = .gone
        default: kind = .info
        }
        self.init(url: URL(fileURLWithPath: item.path),
                  name: item.name,
                  category: CleanCategory(rawValue: item.category) ?? .system,
                  size: item.size,
                  lastModified: item.modified.map { Date(timeIntervalSince1970: $0) },
                  tag: item.tag,
                  tagKind: kind,
                  isSafeCache: item.safeCache,
                  preselect: item.preselect,
                  gitRepo: item.gitRepo.map { URL(fileURLWithPath: $0) })
    }
}
