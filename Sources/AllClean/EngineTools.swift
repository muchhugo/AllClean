import Foundation
import CAllCleanEngine

/// The engine calls behind the tool pages: disks, large files on any disk, the disk map,
/// duplicates, the Trash folders, login items and git branches. Same JSON in and out as
/// Engine.swift; the helpers at the bottom mirror its private ones.
extension Engine {
    // MARK: - Disks

    struct VolumesRequest: Codable {
        var lang: String
    }

    struct Volume: Codable, Hashable, Identifiable {
        var name: String
        /// Where the disk is mounted, like `/Volumes/Backup`.
        var path: String
        var totalBytes: Int64
        var freeBytes: Int64
        var isSystem: Bool
        var isRemovableOrExternal: Bool

        var id: String { path }
    }

    struct VolumesResult: Codable {
        var volumes: [Volume]
    }

    // MARK: - Large files

    /// Asks for large files under the home folder (no root) or the root of another disk.
    struct LargeFilesQuery: Codable {
        var lang: String
        var rules: [Rule]
        var minSizeBytes: Int64
        var limit: Int
        var root: String?
        var minAgeDays: Int?
    }

    // MARK: - Disk map

    struct DiskMapRequest: Codable {
        var lang: String
        var rules: [Rule]
        var root: String?
        var maxDepth: Int
        var minShare: Double
    }

    /// One folder or file in the disk map, its biggest children first.
    struct DiskNode: Codable, Identifiable {
        var name: String
        /// Empty for an "other" node, which stands for several small items.
        var path: String
        var size: Int64
        var isDir: Bool
        var protected: Bool
        var children: [DiskNode]
        /// Only on an "other" node: how many items it stands for.
        var otherCount: Int64?

        var id: String { path.isEmpty ? "other:\(name)" : path }
        var isOther: Bool { path.isEmpty }
        /// A real place that can be selected for cleaning.
        var isRemovable: Bool { !isOther && !protected }
        var canOpen: Bool { isDir && !children.isEmpty }
    }

    struct DiskMapResult: Codable {
        var root: DiskNode?
        var skippedFolders: Int64
        var cancelled: Bool
    }

    // MARK: - Duplicates

    struct DuplicatesRequest: Codable {
        var rules: [Rule]
        var root: String?
        var minSizeBytes: Int64
        var limit: Int
    }

    struct DuplicateFile: Codable, Hashable, Identifiable {
        var path: String
        var name: String
        var modified: Double?
        var protected: Bool
        /// The copy the engine suggests keeping: exactly one per group.
        var keep: Bool

        var id: String { path }
    }

    struct DuplicateGroup: Codable, Hashable, Identifiable {
        /// Bytes of one copy.
        var size: Int64
        /// Space the extra copies take.
        var wasted: Int64
        /// Every copy found, the suggested one to keep first.
        var files: [DuplicateFile]

        var id: String { files.first?.path ?? "size:\(size)" }
    }

    struct DuplicatesResult: Codable {
        var groups: [DuplicateGroup]
        var wastedBytes: Int64
        var truncated: Bool
        var cancelled: Bool
        /// Copies left out because APFS cloned them from a listed copy: they share its blocks,
        /// so removing them frees next to nothing. Missing from older engines.
        var clonedBytes: Int64?
    }

    // MARK: - Trash folders

    struct TrashesRequest: Codable {
        var lang: String
    }

    struct TrashBin: Codable, Hashable, Identifiable {
        var id: String
        var name: String
        /// "home", "volume" or "recycleBin".
        var kind: String
        var path: String
        var volume: String?
        var size: Int64
        var items: Int64
        var needsFullDiskAccess: Bool
    }

    struct TrashesResult: Codable {
        var trashes: [TrashBin]
        var needsFullDiskAccess: Bool
    }

    struct EmptyTrashesRequest: Codable {
        var ids: [String]
        var lang: String
    }

    struct TrashFailure: Codable, Hashable {
        var id: String
        var message: String
        var remainingItems: Int64
    }

    struct EmptyTrashesResult: Codable {
        var freedBytes: Int64
        var emptied: [String]
        var failed: [TrashFailure]
        var refused: [String]
        var needsFullDiskAccess: Bool
    }

    // MARK: - Login items

    struct StartupRequest: Codable {
        var lang: String
    }

    struct StartupItem: Codable, Hashable, Identifiable {
        var id: String
        var name: String
        /// "launchAgent" or "launchDaemon" on the Mac.
        var kind: String
        /// "user" or "system".
        var scope: String
        var location: String
        var program: String?
        var programMissing: Bool
        var app: String?
        var appIcon: String?
        var enabled: Bool
        var canChange: Bool
        var needsAdmin: Bool

        var isSystemWide: Bool { scope == "system" }
    }

    struct StartupResult: Codable {
        var items: [StartupItem]
        var supported: Bool
    }

    struct SetStartupRequest: Codable {
        var id: String
        var enabled: Bool
        var lang: String
    }

    struct SetStartupResult: Codable {
        var changed: Bool
        var item: StartupItem?
        var needsAdmin: Bool
        var error: String?
    }

    // MARK: - Git branches and worktrees

    struct BranchesRequest: Codable {
        var devRoots: [String]
        var rules: [Rule]
    }

    struct Branch: Codable, Hashable, Identifiable {
        var repo: String
        var name: String
        var lastCommit: Double?
        var authorDate: Double?
        var subject: String
        var ageDays: Int
        var isCurrent: Bool
        var checkedOut: Bool
        var worktree: String?
        var defaultBranch: String?
        var merged: Bool
        var upstream: String?
        var upstreamGone: Bool
        var ahead: Int?
        var behind: Int?
        var canDelete: Bool
        /// Merged with "Squash and merge" or a rebase: git calls it unmerged, but every
        /// change in it is already in the default branch. Optional for older engines.
        var squashMerged: Bool?
        /// Squash merged and nobody is using it: it can go once the person confirms it.
        var canDeleteIfConfirmed: Bool?

        var id: String { repo + "\n" + name }
        var isSquashMerged: Bool { squashMerged ?? false }
        /// Only a confirmed deletion takes it, because git can't check it by itself.
        var needsConfirmation: Bool { !canDelete && (canDeleteIfConfirmed ?? false) }
        var canBeChosen: Bool { canDelete || needsConfirmation }
    }

    struct LinkedWorktree: Codable, Hashable, Identifiable {
        var repo: String
        var path: String
        var branch: String?
        var lastCommit: Double?
        var ageDays: Int?
        /// Has work that would be lost with its folder (changes not in a commit, ignored
        /// files, commits no branch holds), is locked, or git could not tell.
        var dirty: Bool
        /// Its folder is gone already.
        var prunable: Bool

        var id: String { path }
    }

    struct BranchesResult: Codable {
        var branches: [Branch]
        var worktrees: [LinkedWorktree]
        var gitAvailable: Bool
    }

    struct BranchTarget: Codable, Hashable {
        var repo: String
        var name: String
        /// The person confirmed deleting this squash merged branch.
        var squashConfirmed: Bool = false
    }

    struct DeleteBranchesRequest: Codable {
        var branches: [BranchTarget]
        var devRoots: [String]
        var rules: [Rule]
    }

    struct BranchDeletion: Codable, Hashable {
        var repo: String
        var name: String
        var deleted: Bool
        var message: String?

        var id: String { repo + "\n" + name }
    }

    struct DeleteBranchesResult: Codable {
        var results: [BranchDeletion]
    }

    // MARK: - Review lists for a full analysis

    /// One list a full analysis asks for. The raw values are the engine's names.
    enum ReviewStep: String, Codable, CaseIterable {
        case branches, largeFiles, duplicates, biggestFolders
    }

    struct ReviewRequest: Codable {
        var lang: String
        var rules: [Rule]
        var devRoots: [String]
        var steps: [ReviewStep]
        var largeFileMinBytes: Int64
        var duplicateMinBytes: Int64
        var stepBudgetSecs: Int
        /// The disk chosen on the large files page, or nil for the home folder.
        var largeFilesRoot: String?
        /// The disk chosen on the duplicates page, or nil for the home folder.
        var duplicatesRoot: String?
    }

    /// The lists a full analysis hands to the pages. A list is missing when it wasn't asked
    /// for, ran out of time (then its step is in `timedOut`) or was cancelled.
    struct ReviewFindings: Codable {
        var largeFiles: LargeFilesResult?
        var duplicates: DuplicatesResult?
        var branches: BranchesResult?
        var timedOut: [ReviewStep]
        var cancelled: Bool
    }

    // MARK: - What an uninstall removes besides the app

    /// Removes what an app left outside the home folder, behind one password prompt.
    struct SystemRemovalRequest: Codable {
        var name: String
        var fileStem: String
        var bundleId: String
        var items: [SystemLeftover]
        var prompt: String
    }

    struct SystemRemovalResult: Codable {
        var done: [String]
        var failed: [String]
        /// The person closed the password prompt. Nothing was removed.
        var cancelled: Bool?
    }

    struct UnloadAgentsRequest: Codable {
        var paths: [String]
    }

    struct UnloadAgentsResult: Codable {
        var unloaded: [String]
    }

    struct EmptyFolderRequest: Codable {
        var path: String
    }

    struct EmptyFolderResult: Codable {
        var removed: Bool
    }

    // MARK: - Stopping long calls

    /// Stops a disk map or a duplicate search soon after `cancel()`.
    /// Keep it alive until the call that uses it returns.
    final class ToolCancel: @unchecked Sendable {
        fileprivate let token: OpaquePointer? = allclean_cancel_token_new()

        func cancel() { allclean_cancel_token_cancel(token) }

        deinit { allclean_cancel_token_free(token) }
    }

    // MARK: - Calls

    /// Lists the mounted disks, the system disk first. Quick, but it touches every disk,
    /// so call it off the main thread.
    static func listVolumes() -> [Volume] {
        let request = VolumesRequest(lang: language)
        let data = encodeRequest(request).withCString { allclean_list_volumes($0) }
        return decodeResult(VolumesResult.self, readResult(data))?.volumes ?? []
    }

    /// Lists installed apps with their leftovers. Stops soon after `cancel`, with no apps and
    /// `cancelled` set. Blocks, so call it off the main thread.
    static func listApps(rules list: [ExclusionRule], running: Running, cancel: ToolCancel,
                         progress: @escaping (String) -> Void) -> AppsResult? {
        let request = AppsRequest(lang: language, rules: rules(list), running: running,
                                  ownBundleId: Bundle.main.bundleIdentifier ?? "")
        let data = withExtendedLifetime(cancel) {
            callWithProgress(encodeRequest(request), progress) { request, callback, context in
                allclean_list_apps_cancellable(request, callback, context, cancel.token)
            }
        }
        return decodeResult(AppsResult.self, data)
    }

    /// Finds big files under the home folder, or under `root` when it is another disk.
    /// Blocks, so call it off the main thread.
    static func findLargeFiles(root: String?, minSizeBytes: Int64, minAgeDays: Int?,
                               rules list: [ExclusionRule],
                               progress: @escaping (String) -> Void) -> [LargeFile]? {
        let request = LargeFilesQuery(lang: language, rules: rules(list), minSizeBytes: minSizeBytes,
                                      limit: 300, root: root, minAgeDays: minAgeDays)
        let data = callWithProgress(encodeRequest(request), progress) { request, callback, context in
            allclean_find_large_files(request, callback, context)
        }
        return decodeResult(LargeFilesResult.self, data)?.items
    }

    /// Maps where the space goes. Blocks until done or cancelled, so call it off the main thread.
    static func diskMap(root: String?, rules list: [ExclusionRule], cancel: ToolCancel,
                        progress: @escaping (String) -> Void) -> DiskMapResult? {
        let request = DiskMapRequest(lang: language, rules: rules(list), root: root, maxDepth: 4, minShare: 0.004)
        let data = withExtendedLifetime(cancel) {
            callWithProgress(encodeRequest(request), progress) { request, callback, context in
                allclean_disk_map(request, callback, context, cancel.token)
            }
        }
        return decodeResult(DiskMapResult.self, data)
    }

    /// Finds files with the same contents. Blocks until done or cancelled, so call it off the main thread.
    static func findDuplicates(root: String?, minSizeBytes: Int64, rules list: [ExclusionRule],
                               cancel: ToolCancel, progress: @escaping (String) -> Void) -> DuplicatesResult? {
        let request = DuplicatesRequest(rules: rules(list), root: root, minSizeBytes: minSizeBytes, limit: 500)
        let data = withExtendedLifetime(cancel) {
            callWithProgress(encodeRequest(request), progress) { request, callback, context in
                allclean_find_duplicates(request, callback, context, cancel.token)
            }
        }
        return decodeResult(DuplicatesResult.self, data)
    }

    /// Lists the Trash of the home folder and of every other disk. Call it off the main thread.
    static func listTrashes() -> TrashesResult? {
        let data = encodeRequest(TrashesRequest(lang: language)).withCString { allclean_list_trashes($0) }
        return decodeResult(TrashesResult.self, readResult(data))
    }

    /// Empties the chosen Trash folders for good. Call it off the main thread.
    static func emptyTrashes(ids: [String]) -> EmptyTrashesResult? {
        let request = EmptyTrashesRequest(ids: ids, lang: language)
        let data = encodeRequest(request).withCString { allclean_empty_trashes($0) }
        return decodeResult(EmptyTrashesResult.self, readResult(data))
    }

    /// Lists what opens when the person logs in or the Mac starts. Call it off the main thread.
    static func listStartup() -> StartupResult? {
        let data = encodeRequest(StartupRequest(lang: language)).withCString { allclean_list_startup($0) }
        return decodeResult(StartupResult.self, readResult(data))
    }

    /// Turns one login item on or off. Call it off the main thread.
    static func setStartup(id: String, enabled: Bool) -> SetStartupResult? {
        let request = SetStartupRequest(id: id, enabled: enabled, lang: language)
        let data = encodeRequest(request).withCString { allclean_set_startup($0) }
        return decodeResult(SetStartupResult.self, readResult(data))
    }

    /// Lists local branches and linked worktrees in the project folders. Runs git, so call it
    /// off the main thread.
    static func listBranches(devRoots: [String], rules list: [ExclusionRule]) -> BranchesResult? {
        let request = BranchesRequest(devRoots: devRoots, rules: rules(list))
        let data = encodeRequest(request).withCString { allclean_list_branches($0) }
        return decodeResult(BranchesResult.self, readResult(data))
    }

    /// Deletes merged branches with `git branch -d`. Runs git, so call it off the main thread.
    static func deleteBranches(_ targets: [BranchTarget], devRoots: [String],
                               rules list: [ExclusionRule]) -> DeleteBranchesResult? {
        let request = DeleteBranchesRequest(branches: targets, devRoots: devRoots, rules: rules(list))
        let data = encodeRequest(request).withCString { allclean_delete_branches($0) }
        return decodeResult(DeleteBranchesResult.self, readResult(data))
    }

    /// Lists one review group in the home folder and the project folders, with the same engine
    /// call and settings its page uses. The engine gives the step `budgetSeconds` and leaves out
    /// a list that takes longer. Stops soon after `cancel`. Blocks, so call it off the main thread.
    static func reviewFindings(_ step: ReviewStep, devRoots: [String], rules list: [ExclusionRule],
                               largeFileMinBytes: Int64, duplicateMinBytes: Int64, budgetSeconds: Int,
                               largeFilesRoot: String?, duplicatesRoot: String?,
                               cancel: ToolCancel, progress: @escaping (String) -> Void) -> ReviewFindings? {
        let request = ReviewRequest(lang: language, rules: rules(list), devRoots: devRoots, steps: [step],
                                    largeFileMinBytes: largeFileMinBytes, duplicateMinBytes: duplicateMinBytes,
                                    stepBudgetSecs: budgetSeconds, largeFilesRoot: largeFilesRoot,
                                    duplicatesRoot: duplicatesRoot)
        let data = withExtendedLifetime(cancel) {
            callWithProgress(encodeRequest(request), progress) { request, callback, context in
                allclean_review_findings(request, callback, context, cancel.token)
            }
        }
        return decodeResult(ReviewFindings.self, data)
    }

    /// Removes the chosen items an app left outside the home folder. macOS asks for the
    /// administrator's password once, with `prompt`, and the items are deleted for good. The
    /// engine refuses any item it doesn't find for this app itself. Blocks until the person
    /// answers, so call it off the main thread.
    static func removeSystemLeftovers(of app: InstalledApp, items: [SystemLeftover],
                                      prompt: String) -> SystemRemovalResult {
        let stem = URL(fileURLWithPath: app.path).deletingPathExtension().lastPathComponent
        let request = SystemRemovalRequest(name: app.name, fileStem: stem, bundleId: app.bundleId,
                                           items: items, prompt: prompt)
        let data = encodeRequest(request).withCString { allclean_remove_system_leftovers($0) }
        return decodeResult(SystemRemovalResult.self, readResult(data))
            ?? SystemRemovalResult(done: [], failed: items.map(\.path), cancelled: nil)
    }

    /// Stops the launch agents among `paths` (files in ~/Library/LaunchAgents), so they don't
    /// keep running once they are in the Trash. Call it off the main thread.
    @discardableResult
    static func unloadLaunchAgents(_ paths: [String]) -> [String] {
        let data = encodeRequest(UnloadAgentsRequest(paths: paths)).withCString { allclean_unload_launch_agents($0) }
        return decodeResult(UnloadAgentsResult.self, readResult(data))?.unloaded ?? []
    }

    /// Removes the folder an uninstalled app sat in, like /Applications/Adobe X, if nothing but
    /// a .DS_Store is left in it. Call it off the main thread.
    @discardableResult
    static func removeEmptyAppFolder(_ path: String) -> Bool {
        let data = encodeRequest(EmptyFolderRequest(path: path)).withCString { allclean_remove_empty_app_folder($0) }
        return decodeResult(EmptyFolderResult.self, readResult(data))?.removed ?? false
    }

    // MARK: - JSON helpers (same behaviour as the private ones in Engine.swift)

    private struct ToolFailure: Codable {
        var error: String
    }

    /// Reads a string the engine returned, then hands it back to the engine to free.
    private static func readResult(_ pointer: UnsafeMutablePointer<CChar>?) -> Data? {
        guard let pointer else { return nil }
        defer { allclean_free_string(pointer) }
        return Data(String(cString: pointer).utf8)
    }

    private static func decodeResult<T: Decodable>(_ type: T.Type, _ data: Data?) -> T? {
        guard let data else { return nil }
        if let value = try? JSONDecoder().decode(T.self, from: data) { return value }
        if let failure = try? JSONDecoder().decode(ToolFailure.self, from: data) {
            NSLog("AllClean engine: %@", failure.error)
        } else {
            NSLog("AllClean engine: unexpected answer for %@", String(describing: T.self))
        }
        return nil
    }

    private static func encodeRequest<T: Encodable>(_ value: T) -> String {
        guard let data = try? JSONEncoder().encode(value) else { return "{}" }
        return String(decoding: data, as: UTF8.self)
    }

    private final class ToolProgressBox {
        let report: (String) -> Void
        init(_ report: @escaping (String) -> Void) { self.report = report }
    }

    private typealias ToolProgressCall = (UnsafePointer<CChar>?, allclean_progress_fn?, UnsafeMutableRawPointer?)
        -> UnsafeMutablePointer<CChar>?

    /// Calls an engine function that reports progress. The box keeps the Swift closure
    /// alive for the whole call; the engine only uses the context while the call runs.
    private static func callWithProgress(_ request: String, _ progress: @escaping (String) -> Void,
                                         _ function: ToolProgressCall) -> Data? {
        let box = Unmanaged.passRetained(ToolProgressBox(progress))
        defer { box.release() }
        let callback: allclean_progress_fn = { message, context in
            guard let message, let context else { return }
            let box = Unmanaged<ToolProgressBox>.fromOpaque(context).takeUnretainedValue()
            box.report(String(cString: message))
        }
        return readResult(request.withCString { function($0, callback, box.toOpaque()) })
    }
}
