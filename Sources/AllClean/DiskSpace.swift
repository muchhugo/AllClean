import Foundation

/// Free and total space on the startup disk, for the sidebar.
///
/// Reading the space that is free "for important use" asks macOS how much it could purge,
/// which can take many seconds on a Mac with local snapshots or iCloud files. It used to run
/// inside a view's body on the main thread, so the window stopped answering clicks. Now it
/// is read here, off the main thread, and the view only shows the last value.
@MainActor
final class DiskSpace: ObservableObject {
    static let shared = DiskSpace()

    struct Usage: Equatable {
        let free: Int64
        let total: Int64
    }

    @Published private(set) var usage: Usage?

    private var reading = false
    private var readAgain = false

    private init() {}

    /// Starts a new reading. A request while one runs is kept and done right after it.
    func refresh() {
        guard !reading else {
            readAgain = true
            return
        }
        reading = true
        Task.detached(priority: .utility) {
            // The quick number first, so the sidebar fills in at once.
            if let quick = Self.read(.volumeAvailableCapacityKey) {
                await DiskSpace.shared.show(quick)
            }
            let precise = Self.read(.volumeAvailableCapacityForImportantUsageKey)
            await DiskSpace.shared.finish(precise)
        }
    }

    private func show(_ value: Usage) {
        if usage != value { usage = value }
    }

    private func finish(_ value: Usage?) {
        if let value { show(value) }
        reading = false
        if readAgain {
            readAgain = false
            refresh()
        }
    }

    /// Reads one kind of free space for the startup disk. Blocks, so never call it on the main thread.
    nonisolated static func read(_ freeKey: URLResourceKey) -> Usage? {
        // The build's smoke test sets this to make the slow reading easy to see.
        if freeKey == .volumeAvailableCapacityForImportantUsageKey,
           let seconds = Double(ProcessInfo.processInfo.environment["ALLCLEAN_TEST_SLOW_DISK"] ?? "") {
            Thread.sleep(forTimeInterval: min(seconds, 30))
        }
        let url = URL(fileURLWithPath: "/")
        guard let values = try? url.resourceValues(forKeys: [.volumeTotalCapacityKey, freeKey]),
              let total = values.volumeTotalCapacity else { return nil }
        let free: Int64?
        switch freeKey {
        case .volumeAvailableCapacityForImportantUsageKey:
            free = values.volumeAvailableCapacityForImportantUsage
        default:
            free = values.volumeAvailableCapacity.map(Int64.init)
        }
        guard let free, total > 0 else { return nil }
        return Usage(free: min(max(free, 0), Int64(total)), total: Int64(total))
    }
}
