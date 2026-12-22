import Foundation

/// What "can be freed" adds up to on the overview, in the sidebar and in the menu bar panel:
/// the cleanup categories plus what the review groups found. The review part is never picked
/// and never joins the one-click clean, so the screens show it apart, as something to look at
/// first. The Dock badge, the menu bar figure and the notch show only the cleanup part.
///
/// The same bytes can turn up in more than one list: an old installer in Downloads is also a
/// large file, a repeated copy can be a large file too, and an app's caches are cleanup items
/// as well. Each path counts once, in the first list that holds it, in this order: cleanup
/// items, suggested apps, large files, duplicates. A cleanup item inside a suggested app's
/// folder, like a cache inside its data folder, is taken off the app's share. Branches add
/// nothing: their clean worktrees are cleanup items already (Developer), and a branch itself
/// takes next to no space.
///
/// Copies that APFS cloned share their blocks on disk, so the duplicate finder leaves them out
/// and they add nothing here. Still counted twice, as not worth the cost to find: hard links
/// to one file that sit in two different items (inside one item the engine counts a file once).
struct FreeableSpace {
    /// The cleanup categories, as their pages list them. The one-click clean takes only the
    /// safe caches among them.
    let cleanup: Int64
    /// Each review group's share, without the bytes counted by a list before it.
    let review: [ReviewGroup: Int64]

    var reviewTotal: Int64 { review.values.reduce(0, +) }
    var total: Int64 { cleanup + reviewTotal }

    /// Read from the lists on screen now, the same ones the cards and the pages show.
    @MainActor
    static var current: FreeableSpace {
        let model = AppModel.shared
        var counted = Set(model.items.map(\.id))
        var review: [ReviewGroup: Int64] = [:]
        review[.suggestedApps] = appsShare(cleanupItems: model.items, counted: &counted)
        review[.largeFiles] = largeFilesShare(counted: &counted)
        review[.duplicates] = duplicatesShare(counted: &counted)
        review[.branches] = 0
        return FreeableSpace(cleanup: model.total, review: review)
    }

    // MARK: - Each group's share

    /// What the suggested apps free: the whole app when it isn't used, its caches otherwise.
    @MainActor
    private static func appsShare(cleanupItems: [FoundItem], counted: inout Set<String>) -> Int64 {
        let tools = ToolsModel.shared
        guard tools.appsPhase == .loaded else { return 0 }
        var parts: [String: Int64] = [:]
        for suggestion in tools.suggestions {
            for (path, size) in pieces(of: suggestion) where !RemovedPaths.covers(counted, path) {
                parts[path, default: 0] += size
                counted.insert(path)
            }
        }
        var share = parts.values.reduce(0, +)
        // A cleanup item inside one of those folders is in the cleanup total already.
        for item in cleanupItems where hasAncestor(of: item.id, in: parts) {
            share -= item.size
        }
        return max(0, share)
    }

    /// The folders acting on a suggestion would remove, with their sizes. Matches
    /// `AppSuggestion.reclaimable`.
    private static func pieces(of suggestion: AppSuggestion) -> [(String, Int64)] {
        let app = suggestion.app
        if suggestion.isUnused {
            return [(app.path, app.size)] + app.leftovers.map { ($0.path, $0.size) }
        }
        return (app.caches ?? []).map { ($0.path, $0.size) }
    }

    /// The large files that may go and no list before counted.
    @MainActor
    private static func largeFilesShare(counted: inout Set<String>) -> Int64 {
        let tools = ToolsModel.shared
        guard tools.largeFilesPhase == .loaded else { return 0 }
        var share: Int64 = 0
        for file in tools.largeFiles where !file.protected && !RemovedPaths.covers(counted, file.path) {
            share += file.size
            counted.insert(file.path)
        }
        return share
    }

    /// The extra copies, never the one to keep, as the page counts them, less the listed
    /// copies that can't go or that a list before counted. The page's figure also counts
    /// copies of very large groups that the list cuts short, so it starts from that.
    @MainActor
    private static func duplicatesShare(counted: inout Set<String>) -> Int64 {
        let finder = DuplicatesModel.shared
        guard finder.phase == .loaded else { return 0 }
        var share = finder.wastedBytes
        for group in finder.groups {
            let kept = group.files.first(where: \.keep) ?? group.files.first
            for file in group.files where file.path != kept?.path {
                if file.protected || RemovedPaths.covers(counted, file.path) {
                    share -= group.size
                } else {
                    counted.insert(file.path)
                }
            }
        }
        return max(0, share)
    }

    /// True when a folder above `path`, not `path` itself, is a key of `folders`.
    private static func hasAncestor(of path: String, in folders: [String: Int64]) -> Bool {
        var parent = (path as NSString).deletingLastPathComponent
        while parent.count > 1 {
            if folders[parent] != nil { return true }
            parent = (parent as NSString).deletingLastPathComponent
        }
        return false
    }
}
