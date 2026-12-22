import SwiftUI

/// State for the duplicate finder: groups of identical files and the copies chosen for removal.
/// The copy the engine suggests keeping is never picked by AllClean, and no group can lose
/// every copy it has.
@MainActor
final class DuplicatesModel: ObservableObject {
    static let shared = DuplicatesModel()

    /// Where to look: `DiskChoice.home` or a disk's root.
    @Published var place = DiskChoice.home
    @Published var minSize: Int64 = 1_000_000
    @Published private(set) var phase: ToolsModel.Phase = .idle
    @Published private(set) var groups: [Engine.DuplicateGroup] = []
    /// Space all extra copies take, groups left out by the limit included.
    @Published private(set) var wastedBytes: Int64 = 0
    /// More groups were found than the list shows.
    @Published private(set) var truncated = false
    /// Copies left out of the groups because APFS cloned them: they share blocks on disk.
    @Published private(set) var clonedBytes: Int64 = 0
    @Published private(set) var progressText = ""
    /// Paths of the copies chosen for removal.
    @Published private(set) var selected: Set<String> = []
    @Published private(set) var removing = false
    /// The place the shown groups came from, so a removal asks for the right disk.
    private var searchedPlace = DiskChoice.home

    private var cancelToken: Engine.ToolCancel?
    /// Bumped on every start and cancel, so a late answer from an old search is ignored.
    private var generation = 0

    private init() {}

    // MARK: Searching

    func load() {
        guard phase != .loading else { return }
        generation += 1
        let generation = self.generation
        let cancel = Engine.ToolCancel()
        cancelToken = cancel
        phase = .loading
        progressText = ""
        Notifier.prepare()
        let rules = SettingsStore.shared.rules
        let place = self.place
        let minSize = self.minSize
        Task.detached(priority: .userInitiated) {
            let result = Engine.findDuplicates(root: DiskChoice.root(place), minSizeBytes: minSize, rules: rules,
                                               cancel: cancel) { message in
                Task { @MainActor in
                    let model = DuplicatesModel.shared
                    if model.generation == generation { model.progressText = message }
                }
            }
            await MainActor.run {
                DuplicatesModel.shared.finishLoad(result, place: place, generation: generation)
            }
        }
    }

    private func finishLoad(_ result: Engine.DuplicatesResult?, place: String, generation: Int) {
        guard generation == self.generation else { return }
        cancelToken = nil
        progressText = ""
        guard let result else {
            phase = .failed
            return
        }
        if result.cancelled {
            phase = groups.isEmpty ? .idle : .loaded
            return
        }
        groups = result.groups.filter { $0.files.count > 1 }
        wastedBytes = result.wastedBytes
        truncated = result.truncated
        clonedBytes = result.clonedBytes ?? 0
        searchedPlace = place
        selected = []
        phase = .loaded
        Notifier.post(tr("Busca concluída", "Search finished", "Búsqueda terminada"),
                      tr("\(Fmt.bytes(result.wastedBytes)) em cópias repetidas.",
                         "\(Fmt.bytes(result.wastedBytes)) in repeated copies.",
                         "\(Fmt.bytes(result.wastedBytes)) en copias repetidas."))
    }

    /// Takes the groups a full analysis found on the disk the page had chosen. A search the
    /// page started itself wins, and nothing changes while copies are being removed.
    func adoptScanned(_ result: Engine.DuplicatesResult, searched place: String) {
        guard phase != .loading, !removing else { return }
        groups = result.groups.filter { $0.files.count > 1 }
        wastedBytes = result.wastedBytes
        truncated = result.truncated
        clonedBytes = result.clonedBytes ?? 0
        // The disk chosen on the page stays chosen: the scan looked there.
        searchedPlace = place
        selected = []
        phase = .loaded
    }

    /// Drops copies that were removed, here or from another page, so this list doesn't offer
    /// them again.
    func forget(removed: Set<String>) {
        guard !removed.isEmpty, !removing else { return }
        drop { RemovedPaths.covers(removed, $0) }
        selected = selected.filter { !RemovedPaths.covers(removed, $0) }
    }

    /// Shows copies that a new "never delete" rule covers as protected, as the engine would list
    /// them, and unpicks them.
    func markProtected(by rules: [ExclusionRule]) {
        guard !removing else { return }
        var changed = false
        let updated = groups.map { group -> Engine.DuplicateGroup in
            var copy = group
            for index in copy.files.indices
            where !copy.files[index].protected && NeverDelete.protects(rules, copy.files[index].path) {
                copy.files[index].protected = true
                changed = true
            }
            return copy
        }
        guard changed else { return }
        groups = updated
        selected = selected.filter { !NeverDelete.protects(rules, $0) }
    }

    /// Stops the running search. The last results, if any, stay on screen.
    func cancel() {
        guard phase == .loading else { return }
        cancelToken?.cancel()
        cancelToken = nil
        generation += 1
        progressText = ""
        phase = groups.isEmpty ? .idle : .loaded
    }

    // MARK: Choosing

    func isSelected(_ file: Engine.DuplicateFile) -> Bool { selected.contains(file.path) }

    /// A copy can be picked when it isn't protected and at least one other copy of its group stays.
    func canSelect(_ file: Engine.DuplicateFile, in group: Engine.DuplicateGroup) -> Bool {
        guard !file.protected, !removing else { return false }
        return isSelected(file) || selectedCount(in: group) < group.files.count - 1
    }

    func toggle(_ file: Engine.DuplicateFile, in group: Engine.DuplicateGroup) {
        if isSelected(file) {
            selected.remove(file.path)
        } else if canSelect(file, in: group) {
            selected.insert(file.path)
        }
    }

    /// Picks every copy of the group except the suggested original. The engine suggests the
    /// copy outside Downloads and, among those, the oldest; the shortest path breaks a tie.
    func selectCopies(in group: Engine.DuplicateGroup) {
        guard let original = group.files.first(where: \.keep) ?? group.files.first else { return }
        keepOnly(original, in: group)
    }

    /// Picks every copy except the suggested original, in every group.
    func selectAllCopies() {
        for group in groups { selectCopies(in: group) }
    }

    /// Keeps this copy and picks every other copy of its group that may go.
    func keepOnly(_ kept: Engine.DuplicateFile, in group: Engine.DuplicateGroup) {
        guard !removing else { return }
        for file in group.files {
            if file.path == kept.path {
                selected.remove(file.path)
            } else if !file.protected {
                selected.insert(file.path)
            }
        }
    }

    func clearSelection() {
        guard !removing else { return }
        selected = []
    }

    func selectedCount(in group: Engine.DuplicateGroup) -> Int {
        group.files.filter { selected.contains($0.path) }.count
    }

    /// The space the chosen copies take.
    var selectedSize: Int64 {
        groups.reduce(Int64(0)) { total, group in total + Int64(selectedCount(in: group)) * group.size }
    }

    // MARK: Removing

    /// Removes the chosen copies, to the Trash or for good as Settings say, off the main thread.
    func removeSelected() {
        let chosen = safeSelection()
        guard !removing, !chosen.isEmpty else { return }
        removing = true
        let targets = chosen.sorted { $0.path < $1.path }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        let volumes = DiskChoice.volumes(searchedPlace)
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent, volumes: volumes)
            await MainActor.run { DuplicatesModel.shared.finishRemoval(result, permanent: permanent) }
        }
    }

    /// The chosen copies, checked once more so every group keeps at least one copy. Each one
    /// names the copy that stays, which the engine checks is still there before removing it.
    private func safeSelection() -> [Engine.TrashTarget] {
        var chosen: [Engine.TrashTarget] = []
        for group in groups {
            var picked = group.files.filter { selected.contains($0.path) && !$0.protected }
            if picked.count >= group.files.count {
                picked.removeAll { $0.keep }
                if picked.count >= group.files.count { picked.removeLast() }
            }
            let pickedPaths = Set(picked.map(\.path))
            let staying = group.files.filter { !pickedPaths.contains($0.path) }
            guard let kept = staying.first(where: { $0.keep }) ?? staying.first else { continue }
            chosen.append(contentsOf: picked.map {
                Engine.TrashTarget(path: $0.path, gitRepo: nil, duplicateOf: kept.path)
            })
        }
        return chosen
    }

    private func finishRemoval(_ result: Engine.TrashResult, permanent: Bool) {
        removing = false
        let done = Set(result.done)
        let missing = Set(result.missing ?? [])
        let gone = done.union(missing)
        let removedSizes = sizes(of: gone)
        let freed = drop { done.contains($0) }
        drop { missing.contains($0) }
        selected.subtract(gone)
        AppModel.shared.showCleanupToast(Removal.doneMessage(freed: freed, notMoved: Removal.notRemoved(result),
                                                             permanent: permanent, changed: done.count,
                                                             missing: missing.count),
                                         result: result, freed: freed)
        RemovedPaths.announce(gone, sizes: removedSizes)
    }

    /// What each copy in `paths` weighs, read before the copies leave their groups.
    private func sizes(of paths: Set<String>) -> [String: Int64] {
        var sizes: [String: Int64] = [:]
        for group in groups {
            for file in group.files where paths.contains(file.path) {
                sizes[file.path] = group.size
            }
        }
        return sizes
    }

    /// Takes the copies whose path `isGone` out of their groups, drops groups left with one
    /// copy and returns the space freed.
    @discardableResult
    private func drop(_ isGone: (String) -> Bool) -> Int64 {
        var freed: Int64 = 0
        var updated: [Engine.DuplicateGroup] = []
        for var group in groups {
            let before = group.files.count
            group.files.removeAll { isGone($0.path) }
            let removed = Int64(before - group.files.count)
            freed += removed * group.size
            group.wasted = max(0, group.wasted - removed * group.size)
            if group.files.count > 1 { updated.append(group) }
        }
        groups = updated.sorted { $0.wasted > $1.wasted }
        wastedBytes = max(0, wastedBytes - freed)
        return freed
    }
}
