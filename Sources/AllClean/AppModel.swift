import AppKit
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    @Published var items: [FoundItem] = []
    @Published var selected: Set<String> = []
    /// True while the quick part of an analysis runs: the cleanup categories.
    @Published var isScanning = false
    /// True while the review groups of a full or custom analysis run, after the quick results
    /// are on screen. Set by `ReviewScan`.
    @Published var isReviewing = false
    /// The mode of the last analysis that finished its quick part.
    @Published private(set) var lastScanMode: ScanMode?
    /// True while items are on their way to the Trash.
    @Published private(set) var isCleaning = false
    @Published var progressText = ""
    @Published var lastScan: Date?
    @Published var lastScanSeconds: Int = 0
    @Published var toast: String?
    @Published var hasFullDiskAccess = true
    @Published var scanFailed = false
    /// When the running scan started, for the elapsed time on the overview.
    @Published var scanStarted: Date?

    private init() {}

    // MARK: - Totals

    /// What the cleanup categories hold. `FreeableSpace` adds the review groups for the
    /// "can be freed" total.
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

    private var scanCancel: Engine.ScanCancel?
    /// Bumped on every start and cancel, so a late answer from an old scan is ignored.
    private var scanGeneration = 0

    /// True before the first scan finishes. The overview shows a start screen then.
    var neverScanned: Bool { lastScan == nil }

    /// Any part of an analysis is running, so Cancel shows.
    var isBusy: Bool { isScanning || isReviewing }

    /// Starts an analysis in `mode`, which becomes the one the toolbar and ⌘R run, or in the
    /// last mode chosen. The quick part runs first and shows its results; the review groups the
    /// mode adds run after it, in the background.
    func scan(mode: ScanMode? = nil) {
        guard !isBusy else { return }
        let settings = SettingsStore.shared
        if let mode { settings.scanMode = mode }
        let chosenMode = settings.scanMode
        let groups = settings.scanGroups
        scanGeneration += 1
        let generation = scanGeneration
        let cancel = Engine.ScanCancel()
        scanCancel = cancel
        isScanning = true
        scanFailed = false
        progressText = tr("Começando…", "Starting…", "Empezando…")
        Notifier.prepare()
        let options = settings.snapshot()
        let running = runningApps
        let started = Date()
        scanStarted = started

        Task.detached(priority: .userInitiated) {
            let result = Engine.scan(options: options, running: running, cancel: cancel) { message in
                Task { @MainActor in
                    let model = AppModel.shared
                    if model.scanGeneration == generation { model.progressText = message }
                }
            }
            await MainActor.run {
                let model = AppModel.shared
                guard model.scanGeneration == generation else { return }
                model.scanCancel = nil
                model.isScanning = false
                model.progressText = ""
                if result?.cancelled == true {
                    NSLog("AllClean scan cancelled")
                    return
                }
                let found = result?.items ?? []
                model.scanFailed = result == nil
                model.items = found
                model.selected = Set(found.filter { $0.preselect }.map { $0.id })
                model.hasFullDiskAccess = result?.fullDiskAccess ?? Engine.hasFullDiskAccess()
                model.lastScan = Date()
                model.lastScanMode = chosenMode
                model.lastScanSeconds = Int(Date().timeIntervalSince(started).rounded())
                model.updateDockBadge()
                NSLog("AllClean scan finished: %d items in %d s", found.count, model.lastScanSeconds)
                // The review groups come after the results are on screen, in the background.
                // The notice that the analysis ended waits for them.
                if model.scanFailed || groups.isEmpty {
                    ReviewScan.shared.start([])
                    model.notifyScanFinished()
                } else {
                    ReviewScan.shared.start(groups)
                }
            }
        }
    }

    /// Called by `ReviewScan` when the review groups ran to the end: the analysis is over.
    func reviewFinished() {
        if let started = scanStarted {
            lastScanSeconds = Int(Date().timeIntervalSince(started).rounded())
        }
        NSLog("AllClean scan review finished in %d s", lastScanSeconds)
        notifyScanFinished()
    }

    private func notifyScanFinished() {
        let freeable = FreeableSpace.current
        if scanFailed {
            Notifier.post(tr("A análise não terminou", "The scan didn't finish", "El análisis no terminó"),
                          tr("Abra o AllClean para tentar de novo.", "Open AllClean to try again.",
                             "Abre AllClean para intentarlo de nuevo."))
        } else if freeable.total == 0 {
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Não há nada para limpar agora.", "There's nothing to clean right now.",
                             "No hay nada que limpiar ahora."))
        } else if freeable.reviewTotal > 0 {
            let all = Fmt.bytes(freeable.total)
            let cleanup = Fmt.bytes(freeable.cleanup)
            let review = Fmt.bytes(freeable.reviewTotal)
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Dá para liberar \(all): \(cleanup) de limpeza e \(review) para revisar.",
                             "You can free \(all): \(cleanup) of cleanup and \(review) to review.",
                             "Puedes liberar \(all): \(cleanup) de limpieza y \(review) para revisar."))
        } else {
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Dá para liberar \(Fmt.bytes(total)) em \(items.count) itens.",
                             "You can free \(Fmt.bytes(total)) in \(items.count) items.",
                             "Puedes liberar \(Fmt.bytes(total)) en \(items.count) elementos."))
        }
    }

    /// Stops the running analysis, its quick part or its review groups. Results from the last
    /// finished scan, and the lists the review groups already brought, stay on screen.
    func cancelScan() {
        guard isBusy else { return }
        ReviewScan.shared.cancel()
        scanCancel?.cancel()
        scanCancel = nil
        scanGeneration += 1
        isScanning = false
        progressText = ""
        toast = tr("Análise cancelada.", "Scan cancelled.", "Análisis cancelado.")
    }

    // MARK: - Clean

    /// Moves the items to the Trash, where Finder's "Put Back" works, or deletes them for good
    /// when the person chose that in Settings. Runs off the main thread, so the window keeps
    /// answering and the broom can sweep.
    func moveToTrash(_ list: [FoundItem]) {
        guard !isCleaning, !list.isEmpty else { return }
        isCleaning = true
        let targets = list.map { Engine.TrashTarget(path: $0.url.path, gitRepo: $0.gitRepo?.path) }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent)
            await MainActor.run { AppModel.shared.finishMove(list, result: result) }
        }
    }

    private func finishMove(_ list: [FoundItem], result: Engine.TrashResult) {
        isCleaning = false
        let done = Set(result.done)
        // Files in use inside a swept folder (like the temporary folder) stay, so they don't count.
        let found = list.filter { done.contains($0.id) }.reduce(Int64(0)) { $0 + $1.size }
        let freed = max(0, found - (result.skippedBytes ?? 0))
        let notMoved = result.failed.count + (result.refused?.count ?? 0)

        items.removeAll { done.contains($0.id) }
        selected.subtract(done)
        updateDockBadge()

        toast = Self.trashMessage(freed: freed, notMoved: notMoved)
        Notifier.post(tr("Limpeza concluída", "Cleanup finished", "Limpieza terminada"),
                      Self.trashMessage(freed: freed, notMoved: notMoved))
        // Old Downloads may also be large files or copies, and app caches count in the app
        // suggestions, so the review lists drop what went and the apps are measured again.
        ToolsModel.shared.forgetLargeFiles(removed: done)
        DuplicatesModel.shared.forget(removed: done)
        if !done.isEmpty && !isBusy && ToolsModel.shared.appsPhase == .loaded {
            ToolsModel.shared.loadAppsQuietly(cancel: Engine.ToolCancel())
        }
    }

    /// Drops items that were removed from a tool page, so the categories don't offer them again.
    func forget(removed: Set<String>) {
        guard !removed.isEmpty else { return }
        items.removeAll { RemovedPaths.covers(removed, $0.id) }
        selected = selected.filter { !RemovedPaths.covers(removed, $0) }
        updateDockBadge()
    }

    /// The toast after a cleanup. It follows the "delete for good" setting, which was read
    /// on the main thread right before the cleanup started.
    static func trashMessage(freed: Int64, notMoved: Int) -> String {
        let amount = Fmt.bytes(freed)
        var message = SettingsStore.shared.deleteForGood
            ? tr("\(amount) apagados para sempre.", "\(amount) deleted for good.", "\(amount) borrados para siempre.")
            : tr("\(amount) foram para a Lixeira.", "\(amount) moved to the Trash.", "\(amount) se movieron a la Papelera.")
        if notMoved == 1 {
            message += " " + tr("1 item não pôde ser removido.", "1 item couldn't be removed.",
                                "1 elemento no se pudo quitar.")
        } else if notMoved > 1 {
            message += " " + tr("\(notMoved) itens não puderam ser removidos.", "\(notMoved) items couldn't be removed.",
                                "\(notMoved) elementos no se pudieron quitar.")
        }
        return message
    }

    func protect(_ item: FoundItem) {
        let date = Fmt.day(Date())
        SettingsStore.shared.protect(path: item.url.path,
                                     note: tr("Adicionado por você em \(date)", "Added by you on \(date)",
                                              "Añadido por ti el \(date)"))
        items.removeAll { $0.id == item.id }
        selected.remove(item.id)
        updateDockBadge()
        toast = tr("\(item.name) não vai mais aparecer.", "\(item.name) won't show up again.",
                   "\(item.name) ya no volverá a aparecer.")
    }

    func revealInFinder(_ item: FoundItem) {
        revealInFinder(item.url)
    }

    func revealInFinder(_ url: URL) {
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    var runningApps: Engine.Running {
        let open = NSWorkspace.shared.runningApplications
        return Engine.Running(bundleIds: open.compactMap { $0.bundleIdentifier },
                              names: open.compactMap { $0.localizedName })
    }

    func openFullDiskAccessSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") {
            NSWorkspace.shared.open(url)
        }
    }

    /// The badge shows the same total as the overview, review groups included.
    func updateDockBadge() {
        let freeable = FreeableSpace.current.total
        let show = SettingsStore.shared.showDockBadge && freeable > 0
        NSApp?.dockTile.badgeLabel = show ? Fmt.short(freeable) : nil
    }
}

/// Paths removed by one page, checked against another page's list.
enum RemovedPaths {
    /// True when `path` is one of the removed paths or sits inside one of them.
    static func covers(_ removed: Set<String>, _ path: String) -> Bool {
        if removed.contains(path) { return true }
        var parent = (path as NSString).deletingLastPathComponent
        while parent.count > 1 {
            if removed.contains(parent) { return true }
            parent = (parent as NSString).deletingLastPathComponent
        }
        return false
    }
}
