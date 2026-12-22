import SwiftUI

/// State for the branches and worktrees page: local git branches in the project folders,
/// the linked worktrees, and what is chosen to clean. Only branches the engine marks as safe
/// (merged, not in use, not a main line) can be picked, and git checks each one again.
@MainActor
final class BranchesModel: ObservableObject {
    static let shared = BranchesModel()

    @Published private(set) var phase: ToolsModel.Phase = .idle
    @Published private(set) var branches: [Engine.Branch] = []
    @Published private(set) var worktrees: [Engine.LinkedWorktree] = []
    @Published private(set) var gitAvailable = true
    @Published private(set) var selectedBranches: Set<String> = []
    @Published private(set) var selectedWorktrees: Set<String> = []
    /// Lets worktrees with uncommitted changes be picked too.
    @Published var includeDirty = false {
        didSet {
            guard !includeDirty else { return }
            let dirty = Set(worktrees.filter(\.dirty).map(\.path))
            selectedWorktrees.subtract(dirty)
        }
    }
    /// What git said about branches it did not delete, by branch id.
    @Published private(set) var refusals: [String: String] = [:]
    @Published private(set) var working = false

    private var reading = false

    private init() {}

    // MARK: Reading

    /// The repositories with branches, by path.
    var repos: [String] { Array(Set(branches.map(\.repo))).sorted() }

    /// A repository's branches: the ones that can go first, then the oldest.
    func branches(in repo: String) -> [Engine.Branch] {
        branches.filter { $0.repo == repo }.sorted {
            if $0.canDelete != $1.canDelete { return $0.canDelete }
            if $0.canBeChosen != $1.canBeChosen { return $0.canBeChosen }
            return $0.ageDays > $1.ageDays
        }
    }

    /// Reads branches and worktrees off the main thread; git runs once per repository.
    func load(quietly: Bool = false) {
        guard !reading else { return }
        reading = true
        if !quietly || phase != .loaded { phase = .loading }
        let devRoots = SettingsStore.shared.devRoots
        let rules = SettingsStore.shared.rules
        Task.detached(priority: .userInitiated) {
            let result = Engine.listBranches(devRoots: devRoots, rules: rules)
            await MainActor.run { BranchesModel.shared.finishLoad(result) }
        }
    }

    private func finishLoad(_ result: Engine.BranchesResult?) {
        reading = false
        guard let result else {
            phase = .failed
            return
        }
        apply(result)
    }

    /// Takes the branches and worktrees a full analysis listed. A reading the page started
    /// itself wins, and nothing changes while git is at work.
    func adoptScanned(_ result: Engine.BranchesResult) {
        guard !reading, !working else { return }
        apply(result)
    }

    private func apply(_ result: Engine.BranchesResult) {
        branches = result.branches
        worktrees = result.worktrees.sorted { ($0.ageDays ?? 0) > ($1.ageDays ?? 0) }
        gitAvailable = result.gitAvailable
        selectedBranches = selectedBranches.intersection(branches.filter(\.canBeChosen).map(\.id))
        selectedWorktrees = selectedWorktrees.intersection(worktrees.filter { canPick($0) }.map(\.path))
        phase = .loaded
    }

    // MARK: Counting

    /// A worktree with nothing uncommitted and no commit for this many days counts as idle,
    /// the same rule as the engine's review summary.
    static let idleWorktreeDays = 30

    /// Merged branches that can be deleted.
    var deletableBranchCount: Int { branches.filter(\.canDelete).count }

    /// Worktrees worth a look: clean, still on disk, and without a commit for a month.
    var idleWorktreeCount: Int {
        worktrees.filter { !$0.dirty && !$0.prunable && ($0.ageDays ?? 0) >= Self.idleWorktreeDays }.count
    }

    // MARK: Choosing

    /// Squash merged branches can be picked one by one; the question before deleting names them.
    func canSelect(_ branch: Engine.Branch) -> Bool { branch.canBeChosen && !working }

    func canSelect(_ worktree: Engine.LinkedWorktree) -> Bool { canPick(worktree) && !working }

    private func canPick(_ worktree: Engine.LinkedWorktree) -> Bool {
        !worktree.prunable && (includeDirty || !worktree.dirty)
    }

    func toggle(_ branch: Engine.Branch) {
        if selectedBranches.contains(branch.id) {
            selectedBranches.remove(branch.id)
        } else if canSelect(branch) {
            selectedBranches.insert(branch.id)
        }
    }

    func toggle(_ worktree: Engine.LinkedWorktree) {
        if selectedWorktrees.contains(worktree.path) {
            selectedWorktrees.remove(worktree.path)
        } else if canSelect(worktree) {
            selectedWorktrees.insert(worktree.path)
        }
    }

    /// How many chosen branches were merged with squash.
    var chosenSquashedCount: Int {
        branches.filter { selectedBranches.contains($0.id) && $0.needsConfirmation }.count
    }

    /// Picks every merged branch. Squash merged ones are left for the person to pick.
    func selectDeletableBranches() {
        guard !working else { return }
        selectedBranches = Set(branches.filter(\.canDelete).map(\.id))
    }

    var chosenWorktrees: [Engine.LinkedWorktree] { worktrees.filter { selectedWorktrees.contains($0.path) } }

    // MARK: Cleaning

    /// Deletes the chosen branches, off the main thread: merged ones with `git branch -d`, and
    /// squash merged ones (which the question named) after the engine checks them again.
    func deleteSelectedBranches() {
        let chosen = branches.filter { selectedBranches.contains($0.id) && $0.canBeChosen }
        guard !working, !chosen.isEmpty else { return }
        working = true
        refusals = [:]
        let targets = chosen.map {
            Engine.BranchTarget(repo: $0.repo, name: $0.name, squashConfirmed: $0.needsConfirmation)
        }
        let devRoots = SettingsStore.shared.devRoots
        let rules = SettingsStore.shared.rules
        Task.detached(priority: .userInitiated) {
            let result = Engine.deleteBranches(targets, devRoots: devRoots, rules: rules)
            await MainActor.run { BranchesModel.shared.finishDeletion(result, asked: targets) }
        }
    }

    private func finishDeletion(_ result: Engine.DeleteBranchesResult?, asked targets: [Engine.BranchTarget]) {
        working = false
        guard let result else {
            AppModel.shared.toast = tr("Não deu para apagar as branches.", "The branches couldn't be deleted.",
                                       "No se pudieron borrar las ramas.")
            return
        }
        let deleted = Set(result.results.filter(\.deleted).map(\.id))
        var reasons: [String: String] = [:]
        for entry in result.results where !entry.deleted {
            reasons[entry.id] = entry.message ?? tr("O git não apagou esta branch.", "git didn't delete this branch.",
                                                     "git no borró esta rama.")
        }
        branches.removeAll { deleted.contains($0.id) }
        selectedBranches.subtract(deleted)
        refusals = reasons

        let count = deleted.count
        var message = count == 1 ? tr("1 branch apagada.", "1 branch deleted.", "1 rama borrada.")
                                 : tr("\(count) branches apagadas.", "\(count) branches deleted.", "\(count) ramas borradas.")
        if !reasons.isEmpty {
            message += " " + tr("O git recusou \(reasons.count). O motivo aparece na lista.",
                                "git refused \(reasons.count). The reason shows in the list.",
                                "git rechazó \(reasons.count). El motivo aparece en la lista.")
        }
        AppModel.shared.toast = message
    }

    /// Removes the chosen worktrees, to the Trash or for good as Settings say, off the main thread.
    /// The engine tells git to forget each one afterwards.
    func removeSelectedWorktrees() {
        let chosen = chosenWorktrees.filter { canPick($0) }
        guard !working, !chosen.isEmpty else { return }
        working = true
        let targets = chosen.map { Engine.TrashTarget(path: $0.path, gitRepo: $0.repo, changesAccepted: $0.dirty) }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent, volumes: [])
            await MainActor.run { BranchesModel.shared.finishWorktreeRemoval(result, permanent: permanent) }
        }
    }

    private func finishWorktreeRemoval(_ result: Engine.TrashResult, permanent: Bool) {
        working = false
        let done = Set(result.done)
        let gone = done.union(result.missing ?? [])
        let count = done.count
        var message: String
        if count == 0 {
            message = tr("Nenhuma worktree foi removida.", "No worktrees were removed.",
                         "No se quitó ningún worktree.")
        } else if permanent {
            message = count == 1 ? tr("1 worktree apagada.", "1 worktree deleted.", "1 worktree borrado.")
                                 : tr("\(count) worktrees apagadas.", "\(count) worktrees deleted.",
                                      "\(count) worktrees borrados.")
        } else {
            message = count == 1 ? tr("1 worktree foi para a Lixeira.", "1 worktree moved to the Trash.",
                                      "1 worktree se movió a la Papelera.")
                                 : tr("\(count) worktrees foram para a Lixeira.", "\(count) worktrees moved to the Trash.",
                                      "\(count) worktrees se movieron a la Papelera.")
        }
        let notRemoved = Removal.notRemoved(result)
        if notRemoved > 0 {
            message += " " + tr("\(notRemoved) não puderam ser removidas.", "\(notRemoved) couldn't be removed.",
                                "\(notRemoved) no se pudieron quitar.")
        }
        if let missing = result.missing, !missing.isEmpty {
            message += " " + Removal.missingMessage(missing.count)
        }
        AppModel.shared.showCleanupToast(message, result: result)
        // Clean worktrees are cleanup items too (Developer), so every page drops them.
        RemovedPaths.announce(gone)
        // Branches that were checked out in those worktrees may be free to delete now.
        load(quietly: true)
    }

    /// Drops worktrees and repositories that a new "never delete" rule covers, as the engine
    /// would leave them out.
    func dropProtected(by rules: [ExclusionRule]) {
        guard !working else { return }
        worktrees.removeAll { NeverDelete.protects(rules, $0.path) }
        selectedWorktrees = selectedWorktrees.filter { !NeverDelete.protects(rules, $0) }
        branches.removeAll { NeverDelete.protects(rules, $0.repo) }
        selectedBranches = selectedBranches.intersection(branches.map(\.id))
    }

    /// Drops worktrees removed here or from another page, and the branches of a repository
    /// whose folder was removed, so the lists don't offer them again.
    func forget(removed: Set<String>) {
        guard !removed.isEmpty else { return }
        worktrees.removeAll { RemovedPaths.covers(removed, $0.path) }
        selectedWorktrees = selectedWorktrees.filter { !RemovedPaths.covers(removed, $0) }
        let goneBranches = Set(branches.filter { RemovedPaths.covers(removed, $0.repo) }.map(\.id))
        guard !goneBranches.isEmpty else { return }
        branches.removeAll { goneBranches.contains($0.id) }
        selectedBranches.subtract(goneBranches)
    }
}
