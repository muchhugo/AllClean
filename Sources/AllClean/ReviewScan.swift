import SwiftUI

/// The second part of a full or custom analysis: large files, repeated copies, apps worth a
/// look and old git branches. It starts once the quick part's results are on screen, runs one
/// group at a time off the main thread, and hands each group's whole list to the page that
/// shows it, so opening that page shows the same list and the same numbers without searching
/// again. Nothing here is ever picked for removal or joins the one-click clean.
///
/// Each group gets a time budget and is marked as unfinished when it takes longer. Cancel stops
/// the pass soon after; the lists that already arrived stay on their pages.
@MainActor
final class ReviewScan: ObservableObject {
    static let shared = ReviewScan()

    /// Where a group stands in the last analysis.
    enum Status: String, Equatable {
        /// Not part of the last analysis.
        case skipped
        case waiting
        case running
        case done
        /// Ran out of its time budget.
        case timedOut
        case failed
        /// Stopped by Cancel before it finished.
        case cancelled
    }

    /// Seconds each group may take before it is left out. Generous, since the person asked for
    /// a full analysis, but bounded, so a huge home folder can't keep it going for good.
    private static let groupBudgetSeconds = 120

    @Published private(set) var statuses: [ReviewGroup: Status] = [:]
    @Published private(set) var isRunning = false
    /// The place the running group is reading now.
    @Published private(set) var progressText = ""

    private var cancelToken: Engine.ToolCancel?
    /// Bumped on every start and stop, so a late answer from an old pass is ignored.
    private var generation = 0

    private init() {}

    func status(of group: ReviewGroup) -> Status { statuses[group] ?? .skipped }

    /// How many groups the last pass planned, and how many of them ended, for "2 of 4".
    var plannedCount: Int { statuses.values.filter { $0 != .skipped }.count }
    var endedCount: Int { statuses.values.filter { [Status.done, .timedOut, .failed].contains($0) }.count }
    var runningGroup: ReviewGroup? { statuses.first { $0.value == .running }?.key }

    /// Runs `groups` one after another. An empty list marks every group as skipped.
    func start(_ groups: [ReviewGroup]) {
        stop()
        statuses = Dictionary(uniqueKeysWithValues: groups.map { ($0, Status.waiting) })
        guard !groups.isEmpty else { return }
        let generation = self.generation
        let token = Engine.ToolCancel()
        cancelToken = token
        setRunning(true)
        let inputs = Inputs.current(budgetSeconds: Self.groupBudgetSeconds)
        Task.detached(priority: .utility) {
            for group in groups {
                let current = await MainActor.run { ReviewScan.shared.begin(group, generation: generation) }
                guard current else { return }
                let outcome = ReviewScan.run(group, inputs: inputs, cancel: token) { message in
                    Task { @MainActor in ReviewScan.shared.report(message, generation: generation) }
                }
                await MainActor.run { ReviewScan.shared.adopt(outcome, for: group, generation: generation) }
            }
            await MainActor.run { ReviewScan.shared.finish(generation: generation) }
        }
    }

    /// Stops the running pass. Groups that hadn't ended are marked as cancelled; the lists that
    /// already arrived stay on their pages.
    func cancel() {
        guard isRunning else { return }
        statuses = statuses.mapValues { $0 == .waiting || $0 == .running ? Status.cancelled : $0 }
        stop()
        NSLog("AllClean scan review cancelled")
    }

    private func stop() {
        cancelToken?.cancel()
        cancelToken = nil
        generation += 1
        progressText = ""
        setRunning(false)
    }

    private func setRunning(_ running: Bool) {
        isRunning = running
        AppModel.shared.isReviewing = running
    }

    // MARK: - One group at a time

    /// Marks the group as running. False when the pass was stopped meanwhile.
    private func begin(_ group: ReviewGroup, generation: Int) -> Bool {
        guard generation == self.generation else { return false }
        statuses[group] = .running
        progressText = ""
        return true
    }

    private func report(_ message: String, generation: Int) {
        guard generation == self.generation else { return }
        progressText = message
    }

    /// Hands a group's list to its page.
    private func adopt(_ outcome: Outcome, for group: ReviewGroup, generation: Int) {
        guard generation == self.generation else { return }
        progressText = ""
        let status: Status
        switch outcome {
        case .apps(let result, let lastOpened):
            ToolsModel.shared.adoptScannedApps(result, lastOpened: lastOpened)
            status = .done
        case .largeFiles(let items, let place):
            ToolsModel.shared.adoptScannedLargeFiles(items, searched: place)
            status = .done
        case .duplicates(let result, let place):
            DuplicatesModel.shared.adoptScanned(result, searched: place)
            status = .done
        case .branches(let result):
            BranchesModel.shared.adoptScanned(result)
            status = .done
        case .timedOut:
            status = .timedOut
        case .failed:
            status = .failed
        case .cancelled:
            status = .cancelled
        }
        statuses[group] = status
        // The group may have listed paths that were removed while it ran. Dropping them also
        // sets the badge again, in case a cleanup item went with them.
        AppModel.shared.dropRemovedDuringScan()
        AppModel.shared.updateDockBadge()
        NSLog("AllClean scan part %@ ended: %@", group.rawValue, status.rawValue)
    }

    private func finish(generation: Int) {
        guard generation == self.generation else { return }
        cancelToken = nil
        setRunning(false)
        AppModel.shared.reviewFinished()
    }

    // MARK: - Off the main thread

    /// The settings a pass reads, copied on the main thread so the pass can run off it.
    private struct Inputs {
        let rules: [ExclusionRule]
        let devRoots: [String]
        let largeFileMinBytes: Int64
        let duplicateMinBytes: Int64
        /// The disk each page has chosen, `DiskChoice.home` or a disk's root. A scan looks
        /// there too, so it never sends a page back to the home folder.
        let largeFilesPlace: String
        let duplicatesPlace: String
        let running: Engine.Running
        let budgetSeconds: Int

        /// The pages' own minimum sizes and disks, so the lists match what a search on the
        /// page finds.
        @MainActor
        static func current(budgetSeconds: Int) -> Inputs {
            let settings = SettingsStore.shared
            return Inputs(rules: settings.rules,
                          devRoots: settings.devRoots,
                          largeFileMinBytes: ToolsModel.shared.minLargeFileSize,
                          duplicateMinBytes: DuplicatesModel.shared.minSize,
                          largeFilesPlace: ToolsModel.shared.largeFilesPlace,
                          duplicatesPlace: DuplicatesModel.shared.place,
                          running: AppModel.shared.runningApps,
                          budgetSeconds: budgetSeconds)
        }
    }

    /// What one group brought back.
    private enum Outcome {
        case apps(Engine.AppsResult, lastOpened: [String: Date])
        case largeFiles([Engine.LargeFile], place: String)
        case duplicates(Engine.DuplicatesResult, place: String)
        case branches(Engine.BranchesResult)
        case timedOut
        case failed
        case cancelled
    }

    /// Lists one group. Blocks until done, out of time or cancelled.
    nonisolated private static func run(_ group: ReviewGroup, inputs: Inputs, cancel: Engine.ToolCancel,
                                        progress: @escaping (String) -> Void) -> Outcome {
        guard let step = group.engineStep else {
            return listApps(inputs: inputs, cancel: cancel, progress: progress)
        }
        guard let findings = Engine.reviewFindings(step, devRoots: inputs.devRoots, rules: inputs.rules,
                                                   largeFileMinBytes: inputs.largeFileMinBytes,
                                                   duplicateMinBytes: inputs.duplicateMinBytes,
                                                   budgetSeconds: inputs.budgetSeconds,
                                                   largeFilesRoot: DiskChoice.root(inputs.largeFilesPlace),
                                                   duplicatesRoot: DiskChoice.root(inputs.duplicatesPlace),
                                                   cancel: cancel, progress: progress)
        else { return .failed }
        if findings.cancelled { return .cancelled }
        if findings.timedOut.contains(step) { return .timedOut }
        let outcome: Outcome?
        switch group {
        case .largeFiles: outcome = findings.largeFiles.map { .largeFiles($0.items, place: inputs.largeFilesPlace) }
        case .duplicates: outcome = findings.duplicates.map { .duplicates($0, place: inputs.duplicatesPlace) }
        case .branches: outcome = findings.branches.map { .branches($0) }
        case .suggestedApps: outcome = nil
        }
        return outcome ?? .failed
    }

    /// Lists the apps and asks Spotlight when each was last opened, which the suggestions need.
    nonisolated private static func listApps(inputs: Inputs, cancel: Engine.ToolCancel,
                                             progress: @escaping (String) -> Void) -> Outcome {
        guard let result = Engine.listApps(rules: inputs.rules, running: inputs.running, cancel: cancel,
                                           progress: progress)
        else { return .failed }
        if result.cancelled == true { return .cancelled }
        return .apps(result, lastOpened: AppUsage.lastOpened(result.apps.map(\.path)))
    }
}

/// What a review group holds now, read from its page's own list, so the sidebar, the overview
/// and the page always show the same numbers.
struct ReviewFinding {
    /// Space acting on it would free. 0 where that isn't measured, as for branches.
    let bytes: Int64
    /// How many things are worth a look.
    let count: Int
    /// A short line, like "11 arquivos" or "3 branches · 1 worktree".
    let summary: String
}

extension ReviewGroup {
    /// What the group's page lists now, or nothing when the page has no list yet.
    @MainActor
    var finding: ReviewFinding? {
        switch self {
        case .largeFiles:
            let tools = ToolsModel.shared
            guard tools.largeFilesPhase == .loaded else { return nil }
            let files = tools.largeFiles.filter { !$0.protected }
            return ReviewFinding(bytes: files.reduce(Int64(0)) { $0 + $1.size }, count: files.count,
                                 summary: Self.files(files.count))
        case .duplicates:
            let finder = DuplicatesModel.shared
            guard finder.phase == .loaded else { return nil }
            let count = finder.groups.count
            return ReviewFinding(bytes: finder.wastedBytes, count: count, summary: Self.copied(count))
        case .suggestedApps:
            let tools = ToolsModel.shared
            guard tools.appsPhase == .loaded else { return nil }
            let suggestions = tools.suggestions
            return ReviewFinding(bytes: suggestions.reduce(Int64(0)) { $0 + $1.reclaimable },
                                 count: suggestions.count, summary: Self.apps(suggestions.count))
        case .branches:
            let git = BranchesModel.shared
            guard git.phase == .loaded else { return nil }
            let branches = git.deletableBranchCount
            let worktrees = git.idleWorktreeCount
            return ReviewFinding(bytes: 0, count: branches + worktrees,
                                 summary: Self.branches(branches, worktrees: worktrees))
        }
    }

    private static func files(_ count: Int) -> String {
        count == 1 ? tr("1 arquivo", "1 file", "1 archivo")
                   : tr("\(count) arquivos", "\(count) files", "\(count) archivos")
    }

    private static func copied(_ count: Int) -> String {
        count == 1 ? tr("1 arquivo com cópias", "1 file with copies", "1 archivo con copias")
                   : tr("\(count) arquivos com cópias", "\(count) files with copies", "\(count) archivos con copias")
    }

    private static func apps(_ count: Int) -> String {
        count == 1 ? tr("1 app", "1 app", "1 app") : tr("\(count) apps", "\(count) apps", "\(count) apps")
    }

    private static func branches(_ branches: Int, worktrees: Int) -> String {
        var parts: [String] = []
        if branches > 0 {
            parts.append(branches == 1 ? tr("1 branch", "1 branch", "1 rama")
                                       : tr("\(branches) branches", "\(branches) branches", "\(branches) ramas"))
        }
        if worktrees > 0 {
            parts.append(worktrees == 1 ? tr("1 worktree", "1 worktree", "1 worktree")
                                        : tr("\(worktrees) worktrees", "\(worktrees) worktrees", "\(worktrees) worktrees"))
        }
        return parts.joined(separator: " · ")
    }
}
