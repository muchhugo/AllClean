import AppKit
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    @Published var items: [FoundItem] = []
    @Published var selected: Set<String> = []
    @Published var isScanning = false
    @Published var progressText = ""
    @Published var lastScan: Date?
    @Published var lastScanSeconds: Int = 0
    @Published var toast: String?
    @Published var hasFullDiskAccess = true

    private init() {}

    // MARK: - Totals

    var total: Int64 { items.reduce(0) { $0 + $1.size } }

    func items(in category: CleanCategory) -> [FoundItem] {
        items.filter { $0.category == category }
    }

    func total(in category: CleanCategory) -> Int64 {
        items(in: category).reduce(0) { $0 + $1.size }
    }

    var safeCaches: [FoundItem] { items.filter { $0.isSafeCache } }

    func isSelected(_ item: FoundItem) -> Bool { selected.contains(item.id) }

    func setSelected(_ item: FoundItem, _ on: Bool) {
        if on { selected.insert(item.id) } else { selected.remove(item.id) }
    }

    // MARK: - Scan

    func scan() {
        guard !isScanning else { return }
        isScanning = true
        progressText = tr("Começando…", "Starting…")
        let options = SettingsStore.shared.snapshot()
        let started = Date()

        Task.detached(priority: .userInitiated) {
            var lastReport = Date.distantPast
            let scanner = Scanner(options: options) { message in
                let now = Date()
                guard now.timeIntervalSince(lastReport) > 0.08 else { return }
                lastReport = now
                Task { @MainActor in AppModel.shared.progressText = message }
            }
            let found = scanner.run()
            let fda = Scanner.hasFullDiskAccess()
            await MainActor.run {
                let model = AppModel.shared
                model.items = found
                model.selected = Set(found.filter { $0.preselect }.map { $0.id })
                model.hasFullDiskAccess = fda
                model.lastScan = Date()
                model.lastScanSeconds = Int(Date().timeIntervalSince(started).rounded())
                model.isScanning = false
                model.progressText = ""
                model.updateDockBadge()
            }
        }
    }

    // MARK: - Clean

    /// Moves the items to the Trash. Nothing is deleted for good; Finder's "Put Back" works.
    func moveToTrash(_ list: [FoundItem]) {
        let fm = FileManager.default
        var freed: Int64 = 0
        var done = Set<String>()
        var failed: [String] = []
        var repos = Set<URL>()

        for item in list {
            do {
                try fm.trashItem(at: item.url, resultingItemURL: nil)
                freed += item.size
                done.insert(item.id)
                if let repo = item.gitRepo { repos.insert(repo) }
            } catch {
                if !fm.fileExists(atPath: item.url.path) {
                    done.insert(item.id)
                } else {
                    failed.append(item.name)
                }
            }
        }
        for repo in repos { Git.prune(repo) }

        items.removeAll { done.contains($0.id) }
        selected.subtract(done)
        updateDockBadge()

        var message = tr("\(Fmt.bytes(freed)) foram para a Lixeira.", "\(Fmt.bytes(freed)) moved to the Trash.")
        if !failed.isEmpty {
            message += " " + tr("\(failed.count) não puderam ser movidos.", "\(failed.count) couldn't be moved.")
        }
        toast = message
    }

    func protect(_ item: FoundItem) {
        let date = Date().formatted(date: .abbreviated, time: .omitted)
        SettingsStore.shared.protect(path: item.url.path,
                                     note: tr("Adicionado por você em \(date)", "Added by you on \(date)"))
        items.removeAll { $0.id == item.id }
        selected.remove(item.id)
        updateDockBadge()
        toast = tr("\(item.name) não vai mais aparecer.", "\(item.name) won't show up again.")
    }

    func revealInFinder(_ item: FoundItem) {
        NSWorkspace.shared.activateFileViewerSelecting([item.url])
    }

    func openFullDiskAccessSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") {
            NSWorkspace.shared.open(url)
        }
    }

    func updateDockBadge() {
        let show = SettingsStore.shared.showDockBadge && total > 0
        NSApp?.dockTile.badgeLabel = show ? Fmt.short(total) : nil
    }
}
