import SwiftUI

/// What the tools would find, summed up after a scan for the overview's "More to review":
/// large files, repeated copies, merged branches and idle worktrees, and the biggest folders.
/// The apps worth uninstalling come from `ToolsModel`, which this model asks to list them.
/// None of it joins the one-click clean, since each needs a look first.
///
/// It starts once the scan's results are on screen and works in the background, one summary
/// at a time. The engine gives each summary a time budget and leaves out one that takes
/// longer. A new scan, or a cancelled one, stops it.
@MainActor
final class InsightsModel: ObservableObject {
    static let shared = InsightsModel()

    /// Seconds each summary may take before it is left out.
    private static let stepBudgetSeconds = 45

    @Published private(set) var isRunning = false
    @Published private(set) var largeFiles: Engine.FilesSummary?
    /// The minimum size the large files summary used, for its text.
    @Published private(set) var largeFileMinBytes: Int64 = 0
    @Published private(set) var duplicates: Engine.DuplicatesSummary?
    @Published private(set) var branches: Engine.BranchesSummary?
    @Published private(set) var biggestFolders: [Engine.FolderSize] = []

    private var cancelToken: Engine.ToolCancel?
    /// Bumped on every start and stop, so a late answer from an old run is ignored.
    private var generation = 0
    /// The summaries the running pass has brought so far. The others keep their last value
    /// until the pass ends, so the overview doesn't flicker while it runs.
    private var delivered: Set<Engine.ReviewStep> = []
    /// The minimum size the running pass looks for large files with.
    private var passLargeFileMinBytes: Int64 = 0

    private init() {}

    /// Sums everything up again, after a scan or a cleanup finished.
    func refresh() {
        cancel()
        let generation = self.generation
        let token = Engine.ToolCancel()
        cancelToken = token
        isRunning = true
        delivered = []

        ToolsModel.shared.loadAppsQuietly(cancel: token)

        let rules = SettingsStore.shared.rules
        let devRoots = SettingsStore.shared.devRoots
        let largeMin = ToolsModel.shared.minLargeFileSize
        let duplicateMin = DuplicatesModel.shared.minSize
        let budget = Self.stepBudgetSeconds
        passLargeFileMinBytes = largeMin
        Task.detached(priority: .utility) {
            for step in Engine.ReviewStep.allCases {
                let summary = Engine.reviewSummary(step, devRoots: devRoots, rules: rules,
                                                   largeFileMinBytes: largeMin, duplicateMinBytes: duplicateMin,
                                                   budgetSeconds: budget, cancel: token)
                guard let summary else { continue }
                if summary.cancelled { break }
                await MainActor.run { InsightsModel.shared.adopt(summary, generation: generation) }
            }
            await MainActor.run { InsightsModel.shared.finish(generation: generation) }
        }
    }

    /// Stops the running summaries, and the app listing they started. The summaries on
    /// screen stay as they are.
    func cancel() {
        cancelToken?.cancel()
        cancelToken = nil
        generation += 1
        isRunning = false
    }

    private func adopt(_ summary: Engine.ReviewSummary, generation: Int) {
        guard generation == self.generation else { return }
        if let value = summary.largeFiles {
            largeFiles = value
            largeFileMinBytes = passLargeFileMinBytes
            delivered.insert(.largeFiles)
        }
        if let value = summary.duplicates {
            duplicates = value
            delivered.insert(.duplicates)
        }
        if let value = summary.branches {
            branches = value
            delivered.insert(.branches)
        }
        if let value = summary.biggestFolders {
            biggestFolders = value
            delivered.insert(.biggestFolders)
        }
    }

    /// Ends a pass that ran to the end. A summary it didn't bring (out of time, or nothing to
    /// count) is dropped, so no number from an older pass stays on screen.
    private func finish(generation: Int) {
        guard generation == self.generation else { return }
        cancelToken = nil
        isRunning = false
        if !delivered.contains(.largeFiles) { largeFiles = nil }
        if !delivered.contains(.duplicates) { duplicates = nil }
        if !delivered.contains(.branches) { branches = nil }
        if !delivered.contains(.biggestFolders) { biggestFolders = [] }
    }
}
