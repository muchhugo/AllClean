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
        /// Also lists history, cookies and recent items. Off unless turned on in Settings.
        var privacy: Bool
    }

    /// For a privacy item: what it is, whose it is and what cleaning it takes away.
    struct PrivacyInfo: Codable {
        /// "history", "cookies", "cache" or "recentItems".
        var kind: String
        var owner: String
        var loss: String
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
        /// The app that owns the item, for its icon.
        var appIcon: String?
        /// Why a place is worth a look before it goes. Missing from older engines.
        var note: String?
        /// Only shown, never moved. Missing from older engines.
        var readOnly: Bool?
        /// Only on privacy items. Missing from older engines.
        var privacy: PrivacyInfo?
    }

    struct ScanResult: Codable {
        var items: [Item]
        var fullDiskAccess: Bool
        var cancelled: Bool?
    }

    /// Stops a running scan. The engine checks it often, so a scan ends soon after `cancel()`.
    final class ScanCancel: @unchecked Sendable {
        private let token = allclean_cancel_token_new()

        func cancel() { allclean_cancel_token_cancel(token) }

        fileprivate var pointer: OpaquePointer? { token }

        deinit { allclean_cancel_token_free(token) }
    }

    struct ScanOutcome {
        var items: [FoundItem]
        var fullDiskAccess: Bool
        var cancelled: Bool
    }

    struct TrashTarget: Codable {
        var path: String
        var gitRepo: String?
        /// For a worktree chosen knowing it has work not in a commit. The engine still
        /// refuses one that got such work after it was listed without it.
        var changesAccepted: Bool = false
        /// For a duplicate: the copy that stays. The engine removes the duplicate only while
        /// that copy is still there, with the same size.
        var duplicateOf: String? = nil
        /// A privacy item: the engine finds its files again, removes only those, and refuses
        /// it while its browser is open.
        var privacy: Bool = false
    }

    struct TrashRequest: Codable {
        var items: [TrashTarget]
        var rules: [Rule]
        /// Deletes at once instead of moving to the Trash. The engine's limits are the same either way.
        var permanent: Bool
        /// Roots of the other disks the person chose, so the engine may clean inside them.
        var volumes: [String]
        /// Apps open now. A privacy item whose browser is among them stays.
        var running: Running
    }

    struct TrashResult: Codable {
        var done: [String]
        var failed: [String]
        var refused: [String]?
        /// Paths already absent when cleanup started (not removed by this cleanup).
        var missing: [String]?
        /// Bytes left in swept folders (files in use in the temporary folder). Missing from
        /// older engines.
        var skippedBytes: Int64?
        /// For each swept folder in `done` (like the temporary folder): the bytes that really
        /// went. Replaces that item's scanned size. Missing from older engines.
        var sweptBytes: [String: Int64]?
        /// What went to the Trash, to empty just that from the Trash or put it back later.
        /// Absent when deleting for good, when nothing went, and from older engines.
        var receipt: Receipt?
        /// Why each path in `failed` or `refused` stayed, as the engine's codes ("inUse",
        /// "noPermission", …). Missing from older engines.
        var reasons: [String: String]?

        /// Every path that stayed, in the order the engine reported them, with its reason.
        var failures: [CleanupFailure] {
            (failed + (refused ?? [])).map { CleanupFailure(path: $0, reason: reasons?[$0]) }
        }
    }

    /// One cleanup's items in the Trash. Only the engine knows which items they are.
    struct Receipt: Codable, Equatable {
        var id: UInt64
        var count: Int
    }

    struct ReceiptRequest: Codable {
        var receipt: UInt64
    }

    /// Original paths: emptied or put back, still in the Trash, or already out of it.
    struct ReceiptOutcome: Codable {
        var done: [String]
        var failed: [String]
        var gone: [String]
    }

    struct AppsRequest: Codable {
        var lang: String
        var rules: [Rule]
        var running: Running
        var ownBundleId: String
    }

    struct Leftover: Codable, Hashable {
        var path: String
        var size: Int64
        /// "cache", "data", "settings" or "logs".
        var kind: String?
        /// "bundleId" when it is named after the app's bundle id, "name" when it is only named
        /// like the app. Missing from older engines, which matched by bundle id first.
        var matchedBy: String?

        /// Found only by the app's name, so it waits for the person to tick it.
        var foundByName: Bool { matchedBy == "name" }
        /// Found by the team that signs the app, so it waits for the person to tick it too.
        var foundByTeam: Bool { matchedBy == "team" }
        /// Not named after the bundle id: it starts unticked, so nothing goes unseen.
        var needsLook: Bool { foundByName || foundByTeam }
    }

    /// Something an app left outside the home folder. Only an administrator can remove it,
    /// and it is deleted for good.
    struct SystemLeftover: Codable, Hashable {
        /// "launchDaemon", "launchAgent", "helperTool", "appSupport" or "receipt".
        var kind: String
        /// The file's path. For a receipt, the installer package's id.
        var path: String
        var size: Int64

        var isReceipt: Bool { kind == "receipt" }
    }

    struct InstalledApp: Codable, Hashable, Identifiable {
        var path: String
        var name: String
        var bundleId: String
        var version: String?
        var size: Int64
        var leftovers: [Leftover]
        var leftoverSize: Int64
        var running: Bool
        /// The caches among the leftovers, and the cache folders inside its data folders.
        var caches: [Leftover]?
        var cacheSize: Int64?
        /// What it left outside the home folder, which needs the administrator's password.
        /// Missing from older engines.
        var systemLeftovers: [SystemLeftover]?
        /// The folder it sits in, like /Applications/Adobe X, when that folder holds nothing else.
        var vendorFolder: String?

        var id: String { path }
        var total: Int64 { size + leftoverSize }
        /// Everything it keeps besides its caches: its data, settings and logs.
        var dataSize: Int64 { max(0, leftoverSize - (cacheSize ?? 0)) }
    }

    struct AppsResult: Codable {
        var apps: [InstalledApp]
        var supported: Bool
        /// The listing was stopped before the end; `apps` is empty then.
        var cancelled: Bool?
    }

    struct LargeFilesRequest: Codable {
        var lang: String
        var rules: [Rule]
        var minSizeBytes: Int64
        var limit: Int
    }

    struct LargeFile: Codable, Hashable, Identifiable {
        var path: String
        var name: String
        var size: Int64
        var modified: Double?
        var ageDays: Int
        var kind: String
        var protected: Bool

        var id: String { path }
    }

    struct LargeFilesResult: Codable {
        var items: [LargeFile]
    }

    struct Defaults: Codable {
        var rules: [Rule]
        var devRoots: [String]
    }

    private struct Failure: Codable {
        var error: String
    }

    static var language: String { L10n.engineCode }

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

    private typealias ProgressCall = (UnsafePointer<CChar>?, allclean_progress_fn?, UnsafeMutableRawPointer?)
        -> UnsafeMutablePointer<CChar>?

    /// Calls an engine function that reports progress. The box keeps the Swift closure
    /// alive for the whole call; the engine only uses the context while the call runs.
    private static func withProgress(_ request: String, _ progress: @escaping (String) -> Void,
                                     _ function: ProgressCall) -> Data? {
        let box = Unmanaged.passRetained(ProgressBox(progress))
        defer { box.release() }
        let callback: allclean_progress_fn = { message, context in
            guard let message, let context else { return }
            let box = Unmanaged<ProgressBox>.fromOpaque(context).takeUnretainedValue()
            box.report(String(cString: message))
        }
        return take(request.withCString { function($0, callback, box.toOpaque()) })
    }

    static func rules(_ list: [ExclusionRule]) -> [Rule] {
        list.map { Rule(kind: $0.kind.rawValue, value: $0.value, note: nil) }
    }

    /// Runs a full scan. Blocks until done or cancelled, so call it off the main thread.
    /// `cancel` must stay alive until this returns; the caller's reference does that.
    static func scan(options: ScanOptions, running: Running, cancel: ScanCancel,
                     progress: @escaping (String) -> Void) -> ScanOutcome? {
        let request = ScanRequest(
            lang: language,
            rules: rules(options.rules),
            skipRecentDays: options.skipRecentDays,
            skipDirtyWorktrees: options.skipDirtyWorktrees,
            skipRunningApps: options.skipRunningApps,
            devRoots: options.devRoots,
            running: running,
            privacy: options.privacy)

        let data = withExtendedLifetime(cancel) {
            withProgress(json(request), progress) { request, callback, context in
                allclean_scan_cancellable(request, callback, context, cancel.pointer)
            }
        }
        guard let result = decode(ScanResult.self, data) else { return nil }
        return ScanOutcome(items: result.items.map(FoundItem.init(engine:)),
                           fullDiskAccess: result.fullDiskAccess,
                           cancelled: result.cancelled ?? false)
    }

    /// Moves paths to the Trash, or deletes them for good when `permanent` is set.
    /// The engine refuses anything protected or outside the places it cleans.
    /// `permanent` has no default on purpose: every caller passes the person's setting.
    static func moveToTrash(_ targets: [TrashTarget], rules list: [ExclusionRule],
                            permanent: Bool, volumes: [String] = [],
                            running: Running = Running(bundleIds: [], names: [])) -> TrashResult {
        let request = TrashRequest(items: targets, rules: rules(list), permanent: permanent, volumes: volumes,
                                   running: running)
        let data = json(request).withCString { allclean_move_to_trash($0) }
        return decode(TrashResult.self, take(data))
            ?? TrashResult(done: [], failed: targets.map(\.path), refused: nil)
    }

    /// Empties from the Trash only what the cleanup behind `receipt` moved there. Nothing
    /// else in the Trash is touched. Blocks, so call it off the main thread.
    static func emptyFromTrash(_ receipt: Receipt) -> ReceiptOutcome? {
        let data = json(ReceiptRequest(receipt: receipt.id)).withCString { allclean_empty_from_trash($0) }
        return decode(ReceiptOutcome.self, take(data))
    }

    /// Puts what the cleanup behind `receipt` moved to the Trash back where it was.
    /// Blocks, so call it off the main thread.
    static func putBack(_ receipt: Receipt) -> ReceiptOutcome? {
        let data = json(ReceiptRequest(receipt: receipt.id)).withCString { allclean_put_back($0) }
        return decode(ReceiptOutcome.self, take(data))
    }

    struct WatchRequest: Codable {
        var free: UInt64
        var total: UInt64
        var lowSpaceAlerted: Bool
        var now: UInt64
        var lastScan: UInt64?
        var lastReminder: UInt64?
    }

    struct WatchVerdict: Codable {
        var lowSpace: Bool
        var notifyLowSpace: Bool
        var lowSpaceAlerted: Bool
        var threshold: UInt64
        var remindToScan: Bool
    }

    /// What a periodic check should post: a low space alert, once per episode, or the weekly
    /// reminder to scan. Only reads the numbers given.
    static func watch(_ request: WatchRequest) -> WatchVerdict? {
        let data = json(request).withCString { allclean_watch($0) }
        return decode(WatchVerdict.self, take(data))
    }

    /// Finds big files in the home folder. Blocks, so call it off the main thread.
    static func findLargeFiles(rules list: [ExclusionRule], minSizeBytes: Int64,
                               progress: @escaping (String) -> Void) -> [LargeFile]? {
        let request = LargeFilesRequest(lang: language, rules: rules(list), minSizeBytes: minSizeBytes, limit: 300)
        return decode(LargeFilesResult.self, withProgress(json(request), progress, allclean_find_large_files))?.items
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
                  gitRepo: item.gitRepo.map { URL(fileURLWithPath: $0) },
                  appIcon: item.appIcon.flatMap { $0.hasSuffix(".app") ? $0 : nil },
                  note: item.note,
                  readOnly: item.readOnly ?? false,
                  privacyLoss: item.privacy?.loss)
    }
}
