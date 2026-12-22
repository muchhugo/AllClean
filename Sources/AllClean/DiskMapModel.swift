import SwiftUI

/// State for the disk map: the tree the engine measured, the folder being looked at and
/// what is chosen for removal. The map is built off the main thread and can be stopped.
@MainActor
final class DiskMapModel: ObservableObject {
    static let shared = DiskMapModel()

    /// Where to map: `DiskChoice.home` or a disk's root.
    @Published var place = DiskChoice.home
    @Published private(set) var phase: ToolsModel.Phase = .idle
    @Published private(set) var root: Engine.DiskNode?
    /// The place the shown map came from, so a removal asks for the right disk.
    @Published private(set) var mappedPlace = DiskChoice.home
    @Published private(set) var skippedFolders: Int64 = 0
    @Published private(set) var progressText = ""
    /// Paths of the folders opened from the root, outermost first.
    @Published private(set) var trail: [String] = []
    /// What is chosen for removal, by path, with its size.
    @Published private(set) var selection: [String: Int64] = [:]
    @Published private(set) var removing = false

    private var cancelToken: Engine.ToolCancel?
    /// Bumped on every start and cancel, so a late answer from an old map is ignored.
    private var generation = 0

    private init() {}

    // MARK: Reading the tree

    /// The folders from the root to the one being looked at, both included.
    var breadcrumb: [Engine.DiskNode] {
        guard var node = root else { return [] }
        var nodes = [node]
        for path in trail {
            guard let next = node.children.first(where: { $0.path == path }) else { break }
            nodes.append(next)
            node = next
        }
        return nodes
    }

    /// The folder being looked at.
    var current: Engine.DiskNode? { breadcrumb.last }

    var selectedSize: Int64 { selection.values.reduce(Int64(0), +) }

    func isSelected(_ node: Engine.DiskNode) -> Bool { selection[node.path] != nil }

    // MARK: Mapping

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
        Task.detached(priority: .userInitiated) {
            let result = Engine.diskMap(root: DiskChoice.root(place), rules: rules, cancel: cancel) { message in
                Task { @MainActor in
                    let model = DiskMapModel.shared
                    if model.generation == generation { model.progressText = message }
                }
            }
            await MainActor.run {
                DiskMapModel.shared.finishLoad(result, place: place, generation: generation)
            }
        }
    }

    private func finishLoad(_ result: Engine.DiskMapResult?, place: String, generation: Int) {
        guard generation == self.generation else { return }
        cancelToken = nil
        progressText = ""
        guard let result else {
            phase = .failed
            return
        }
        if result.cancelled {
            phase = root == nil ? .idle : .loaded
            return
        }
        root = result.root
        mappedPlace = place
        skippedFolders = result.skippedFolders
        trail = []
        selection = [:]
        phase = .loaded
        if let size = result.root?.size {
            Notifier.post(tr("Mapa pronto", "Map ready", "Mapa listo"),
                          tr("\(Fmt.bytes(size)) mapeados.", "\(Fmt.bytes(size)) mapped.", "\(Fmt.bytes(size)) mapeados."))
        }
    }

    /// Stops the running map. The last finished map, if any, stays on screen.
    func cancel() {
        guard phase == .loading else { return }
        cancelToken?.cancel()
        cancelToken = nil
        generation += 1
        progressText = ""
        phase = root == nil ? .idle : .loaded
    }

    // MARK: Moving around

    func open(_ node: Engine.DiskNode) {
        guard node.canOpen, current?.children.contains(where: { $0.path == node.path }) == true else { return }
        trail.append(node.path)
    }

    /// Goes back to a folder of the breadcrumb: 0 is the root.
    func showLevel(_ depth: Int) {
        trail = Array(trail.prefix(max(0, depth)))
    }

    func goUp() {
        guard !trail.isEmpty else { return }
        trail.removeLast()
    }

    // MARK: Choosing and removing

    /// Picks or drops an item. Picking a folder drops anything picked inside it or around it,
    /// so nothing is counted, or removed, twice.
    func toggle(_ node: Engine.DiskNode) {
        guard node.isRemovable, !removing else { return }
        if selection[node.path] != nil {
            selection[node.path] = nil
            return
        }
        for path in selection.keys where Self.isNested(path, node.path) {
            selection[path] = nil
        }
        selection[node.path] = node.size
    }

    func clearSelection() { selection = [:] }

    /// Removes the chosen items, to the Trash or for good as Settings say, off the main thread.
    func removeSelected() {
        guard !removing, !selection.isEmpty else { return }
        removing = true
        let chosen = selection
        let targets = chosen.keys.sorted().map { Engine.TrashTarget(path: $0, gitRepo: nil) }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        let volumes = DiskChoice.volumes(mappedPlace)
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent, volumes: volumes)
            await MainActor.run { DiskMapModel.shared.finishRemoval(result, chosen: chosen, permanent: permanent) }
        }
    }

    private func finishRemoval(_ result: Engine.TrashResult, chosen: [String: Int64], permanent: Bool) {
        removing = false
        let done = Set(result.done)
        let freed = chosen.filter { done.contains($0.key) }.reduce(Int64(0)) { $0 + $1.value }
        let gone = done.union(result.missing ?? [])
        AppModel.shared.showCleanupToast(Removal.doneMessage(freed: freed, notMoved: Removal.notRemoved(result),
                                                             permanent: permanent, changed: done.count,
                                                             missing: result.missing?.count ?? 0),
                                         result: result, freed: freed)
        // The map itself is pruned there too, with every other page.
        RemovedPaths.announce(gone, sizes: chosen.filter { gone.contains($0.key) })
    }

    /// Takes removed paths off the map, here or from another page, with the sizes above them
    /// made smaller, and drops them from the selection.
    func forget(removed: Set<String>) {
        guard !removed.isEmpty, let root else { return }
        self.root = Self.pruned(root, removing: removed)
        selection = selection.filter { !RemovedPaths.covers(removed, $0.key) }
        // Keep only the part of the trail that still exists.
        let reachable = max(0, breadcrumb.count - 1)
        if reachable < trail.count { trail = Array(trail.prefix(reachable)) }
    }

    /// Shows places that a new "never delete" rule covers as protected, as the engine would map
    /// them, and unpicks them.
    func markProtected(by rules: [ExclusionRule]) {
        guard let root, !removing else { return }
        self.root = Self.marked(root, by: rules)
        selection = selection.filter { !NeverDelete.protects(rules, $0.key) }
    }

    private static func marked(_ node: Engine.DiskNode, by rules: [ExclusionRule]) -> Engine.DiskNode {
        var copy = node
        if !node.isOther && !node.protected && NeverDelete.protects(rules, node.path) {
            copy.protected = true
        }
        copy.children = node.children.map { marked($0, by: rules) }
        return copy
    }

    /// The tree without the removed paths, with the sizes above them made smaller.
    private static func pruned(_ node: Engine.DiskNode, removing paths: Set<String>) -> Engine.DiskNode {
        var copy = node
        var kept: [Engine.DiskNode] = []
        var freed: Int64 = 0
        for child in node.children {
            if !child.isOther && paths.contains(child.path) {
                freed += child.size
                continue
            }
            let updated = pruned(child, removing: paths)
            freed += child.size - updated.size
            kept.append(updated)
        }
        copy.children = kept.sorted { $0.size > $1.size }
        copy.size = max(0, node.size - freed)
        return copy
    }

    /// True when one path is the other or sits inside it.
    private static func isNested(_ a: String, _ b: String) -> Bool {
        a == b || a.hasPrefix(b + "/") || b.hasPrefix(a + "/")
    }
}
