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
    /// A short message over the bottom of the window. Setting it takes away the buttons of the
    /// message before; `showToast(_:actions:)` adds them.
    @Published var toast: String? {
        didSet {
            toastActions = []
            if let toast { Toast.announce(toast) }
        }
    }
    /// Buttons on the toast, like Undo.
    @Published private(set) var toastActions: [ToastAction] = []
    /// What the last cleanup left where it was, and why, for the toast's "Ver detalhes".
    @Published private(set) var cleanupFailures: [CleanupFailure] = []
    /// The list of `cleanupFailures` is open.
    @Published var showingCleanupFailures = false
    @Published var hasFullDiskAccess = true
    @Published var scanFailed = false
    /// When the running scan started, for the elapsed time on the overview.
    @Published var scanStarted: Date?

    private init() {}

    // MARK: - Toast

    struct ToastAction {
        let title: String
        let perform: () -> Void
    }

    func showToast(_ text: String, action: ToastAction) {
        showToast(text, actions: [action])
    }

    func showToast(_ text: String, actions: [ToastAction]) {
        toast = text
        toastActions = actions
    }

    /// The toast after any removal. When something stayed, it offers "Ver detalhes", which
    /// lists each item that stayed and why. When things went to the Trash and `freed` is
    /// known, it also offers to empty just those from the Trash, or to put them back.
    func showCleanupToast(_ text: String, result: Engine.TrashResult, freed: Int64? = nil) {
        var actions: [ToastAction] = []
        let failures = result.failures
        if !failures.isEmpty {
            cleanupFailures = failures
            actions.append(ToastAction(title: tr("Ver detalhes", "See details", "Ver detalles")) {
                AppModel.shared.showingCleanupFailures = true
            })
        }
        if let freed {
            actions += CleanupToast.actions(for: result.receipt, freed: freed)
        }
        showToast(text, actions: actions)
    }

    /// Runs one of the toast's buttons and closes the toast.
    func performToastAction(at index: Int) {
        guard toastActions.indices.contains(index) else { return }
        let action = toastActions[index]
        toast = nil
        action.perform()
    }

    // MARK: - Totals

    /// What the cleanup categories hold. `FreeableSpace` adds the review groups for the
    /// "can be freed" total. Privacy items are about what browsers remember, not space, so
    /// they never count.
    var total: Int64 { items.filter { $0.category != .privacy }.reduce(0) { $0 + $1.size } }

    func items(in category: CleanCategory) -> [FoundItem] {
        items.filter { $0.category == category }
    }

    func total(in category: CleanCategory) -> Int64 {
        items(in: category).reduce(0) { $0 + $1.size }
    }

    var safeCaches: [FoundItem] { items.filter { $0.isSafeCache } }

    /// Every ticked item in every cleanup category. The review groups (large files,
    /// duplicates, apps and branches) have their own lists and never join it, and neither
    /// does Privacy: it is cleaned from its own page, which says what each browser loses.
    var chosenItems: [FoundItem] {
        items.filter { selected.contains($0.id) && $0.category != .privacy }
    }

    /// What `chosenItems` takes by category, in the sidebar's order, for the overview's
    /// question. Categories with nothing ticked are left out.
    var chosenByCategory: [(category: CleanCategory, count: Int, size: Int64)] {
        CleanCategory.spaceCategories.compactMap { category in
            let chosen = items(in: category).filter { selected.contains($0.id) }
            guard !chosen.isEmpty else { return nil }
            return (category: category, count: chosen.count, size: chosen.reduce(Int64(0)) { $0 + $1.size })
        }
    }

    func isSelected(_ item: FoundItem) -> Bool { selected.contains(item.id) }

    /// An item that is only shown (a browser open now) can't be ticked.
    func setSelected(_ item: FoundItem, _ on: Bool) {
        if on && !item.readOnly { selected.insert(item.id) } else { selected.remove(item.id) }
    }

    /// The Privacy category was turned off: what it listed leaves the lists and the selection.
    func dropPrivacyItems() {
        let gone = Set(items.filter { $0.category == .privacy }.map(\.id))
        guard !gone.isEmpty else { return }
        items.removeAll { gone.contains($0.id) }
        selected.subtract(gone)
    }

    // MARK: - Scan

    private var scanCancel: Engine.ScanCancel?
    /// Bumped on every start and cancel, so a late answer from an old scan is ignored.
    private var scanGeneration = 0

    /// Paths removed while an analysis runs. The analysis may have listed them before they went,
    /// so they are taken off its lists again as they arrive. Emptied when a new analysis starts.
    private var removedDuringScan: Set<String> = []

    /// True before the first scan finishes. The overview shows a start screen then.
    var neverScanned: Bool { lastScan == nil }

    /// Any part of an analysis is running, so Cancel shows.
    var isBusy: Bool { isScanning || isReviewing }

    /// Cleaning waits while the quick part of a scan runs: its results replace the lists, and
    /// would bring back what was just cleaned.
    var canClean: Bool { !isScanning && !isCleaning }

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
        removedDuringScan = []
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
                guard let result else {
                    model.keepResultsAfterFailedScan()
                    return
                }
                let found = result.items.filter { !RemovedPaths.covers(model.removedDuringScan, $0.id) }
                model.scanFailed = false
                model.items = found
                model.selected = Set(found.filter { $0.preselect }.map { $0.id })
                model.hasFullDiskAccess = result.fullDiskAccess
                model.lastScan = Date()
                model.lastScanMode = chosenMode
                model.lastScanSeconds = Int(Date().timeIntervalSince(started).rounded())
                model.updateDockBadge()
                NSLog("AllClean scan finished: %d items in %d s", found.count, model.lastScanSeconds)
                // The review groups come after the results are on screen, in the background.
                // The notice that the analysis ended waits for them.
                if groups.isEmpty {
                    model.removedDuringScan = []
                    ReviewScan.shared.start([])
                    model.notifyScanFinished()
                } else {
                    ReviewScan.shared.start(groups)
                }
            }
        }
    }

    /// A scan that failed changes nothing on screen: the results, the selection and the date of
    /// the last scan that worked stay, so the overview never reads "All clean" by mistake. Only
    /// the notice that the scan didn't finish is added.
    private func keepResultsAfterFailedScan() {
        scanFailed = true
        hasFullDiskAccess = Engine.hasFullDiskAccess()
        NSLog("AllClean scan failed; the last results stay")
        notifyScanFinished()
    }

    /// Called by `ReviewScan` when the review groups ran to the end: the analysis is over.
    func reviewFinished() {
        removedDuringScan = []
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
            let count = items.filter { $0.category != .privacy }.count
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Dá para liberar \(Fmt.bytes(total)) em \(Removal.Noun.items.counted(count)).",
                             "You can free \(Fmt.bytes(total)) in \(Removal.Noun.items.counted(count)).",
                             "Puedes liberar \(Fmt.bytes(total)) en \(Removal.Noun.items.counted(count))."))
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
        removedDuringScan = []
        progressText = ""
        toast = tr("Análise cancelada.", "Scan cancelled.", "Análisis cancelado.")
    }

    // MARK: - Clean

    /// Moves the items to the Trash, where Finder's "Put Back" works, or deletes them for good
    /// when the person chose that in Settings. Runs off the main thread, so the window keeps
    /// answering and the broom can sweep.
    func moveToTrash(_ list: [FoundItem]) {
        guard !isScanning else {
            toast = tr("Espere a análise terminar para limpar.", "Wait for the scan to finish before cleaning.",
                       "Espera a que termine el análisis para limpiar.")
            return
        }
        let list = list.filter { !$0.readOnly }
        guard !isCleaning, !list.isEmpty else { return }
        isCleaning = true
        // Worktrees with work not in a commit are only listed when Settings allow it.
        let changesAccepted = !SettingsStore.shared.skipDirtyWorktrees
        let targets = list.map {
            Engine.TrashTarget(path: $0.url.path, gitRepo: $0.gitRepo?.path, changesAccepted: changesAccepted,
                               privacy: $0.category == .privacy)
        }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        // A browser opened since the scan keeps its history and cookies: the engine checks.
        let running = runningApps
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent, running: running)
            await MainActor.run { AppModel.shared.finishMove(list, result: result, permanent: permanent) }
        }
    }

    private func finishMove(_ list: [FoundItem], result: Engine.TrashResult, permanent: Bool) {
        isCleaning = false
        let done = Set(result.done)
        // Files in use or changed since the scan inside a swept folder (like the temporary
        // folder) stay, so they don't count: a swept folder counts what really left it.
        let freed: Int64
        if let swept = result.sweptBytes {
            freed = list.filter { done.contains($0.id) }.reduce(Int64(0)) { $0 + (swept[$1.id] ?? $1.size) }
        } else {
            let found = list.filter { done.contains($0.id) }.reduce(Int64(0)) { $0 + $1.size }
            freed = max(0, found - (result.skippedBytes ?? 0))
        }
        let notMoved = result.failed.count + (result.refused?.count ?? 0)

        let gone = done.union(result.missing ?? [])

        let message = Removal.doneMessage(freed: freed, notMoved: notMoved, permanent: permanent,
                                          changed: done.count, missing: result.missing?.count ?? 0)
        showCleanupToast(message, result: result, freed: freed)
        Notifier.post(tr("Limpeza concluída", "Cleanup finished", "Limpieza terminada"), message)
        // Old Downloads may also be large files or copies, and app caches count in the app
        // suggestions, so every page drops what went and the apps are measured again.
        RemovedPaths.announce(gone)
    }

    /// Notes paths removed while an analysis runs, so they don't come back with its lists.
    func rememberIfScanning(_ gone: Set<String>) {
        guard isBusy else { return }
        removedDuringScan.formUnion(gone)
    }

    /// Takes the paths removed while the analysis ran off a list the analysis just handed over.
    func dropRemovedDuringScan() {
        RemovedPaths.announce(removedDuringScan, remeasureApps: false)
    }

    /// Drops items that were removed, here or from another page, so the categories don't offer
    /// them again. `sizes` says what removed paths weighed, so an item holding one shrinks.
    /// Called through `RemovedPaths.announce`, which sets the Dock badge once every list is pruned.
    func forget(removed: Set<String>, sizes: [String: Int64] = [:]) {
        guard !removed.isEmpty else { return }
        items.removeAll { RemovedPaths.covers(removed, $0.id) }
        selected = selected.filter { !RemovedPaths.covers(removed, $0) }
        shrinkItems(holding: sizes)
    }

    /// A cleanup item that held a removed path, like a cache folder with one file deleted from
    /// the disk map, gets smaller by what that path weighed, so its size and the totals stay true.
    private func shrinkItems(holding sizes: [String: Int64]) {
        guard !sizes.isEmpty, !items.isEmpty else { return }
        let indexByPath = Dictionary(items.indices.map { (items[$0].id, $0) }, uniquingKeysWith: { first, _ in first })
        for (path, size) in sizes {
            var parent = (path as NSString).deletingLastPathComponent
            while parent.count > 1 {
                if let index = indexByPath[parent] {
                    items[index].size = max(0, items[index].size - size)
                    break
                }
                parent = (parent as NSString).deletingLastPathComponent
            }
        }
    }

    /// Drops the items a new "never delete" rule covers, so they leave the lists at once.
    func dropProtected(by rules: [ExclusionRule]) {
        items.removeAll { NeverDelete.protects(rules, $0.id) }
        selected = selected.filter { !NeverDelete.protects(rules, $0) }
    }

    /// Adds the item to "never delete" and takes it off the list. The toast can undo both.
    func protect(_ item: FoundItem) {
        let date = Fmt.day(Date())
        let settings = SettingsStore.shared
        let rulesBefore = settings.rules
        let index = items.firstIndex { $0.id == item.id }
        let wasSelected = selected.contains(item.id)
        let scan = lastScan
        // Adding the rule takes the item, and anything else it covers, off every list.
        settings.protect(path: item.url.path,
                         note: tr("Adicionado por você em \(date)", "Added by you on \(date)",
                                  "Añadido por ti el \(date)"))
        let added = settings.rules.filter { !rulesBefore.contains($0) }
        items.removeAll { $0.id == item.id }
        selected.remove(item.id)
        updateDockBadge()
        showToast(tr("\(item.name) não vai mais aparecer.", "\(item.name) won't show up again.",
                     "\(item.name) ya no volverá a aparecer."),
                  action: ToastAction(title: tr("Desfazer", "Undo", "Deshacer")) {
                      AppModel.shared.unprotect(item, removing: added, at: index, selected: wasSelected, scan: scan)
                  })
    }

    /// Takes back what `protect` did: the rule it added goes, and the item comes back where it
    /// was, unless a new scan has replaced the list since.
    private func unprotect(_ item: FoundItem, removing added: [ExclusionRule], at index: Int?, selected wasSelected: Bool,
                           scan: Date?) {
        SettingsStore.shared.rules.removeAll { added.contains($0) }
        if lastScan == scan && !items.contains(where: { $0.id == item.id }) {
            items.insert(item, at: min(index ?? items.count, items.count))
            if wasSelected { selected.insert(item.id) }
            updateDockBadge()
        }
        toast = tr("\(item.name) voltou para a lista.", "\(item.name) is back on the list.",
                   "\(item.name) volvió a la lista.")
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

    /// Reads Full Disk Access again, off the main thread: at launch, each time AllClean comes back
    /// to the front (the person may have just allowed it in System Settings) and on the tour.
    func refreshFullDiskAccess() {
        Task.detached(priority: .utility) {
            let granted = Engine.hasFullDiskAccess()
            await MainActor.run { AppModel.shared.adoptFullDiskAccess(granted) }
        }
    }

    private func adoptFullDiskAccess(_ granted: Bool) {
        guard granted != hasFullDiskAccess else { return }
        hasFullDiskAccess = granted
        // Results from before the access was allowed miss what it opens up.
        if granted && lastScan != nil && !isBusy {
            toast = tr("Acesso Total ao Disco liberado. Analise de novo para ver o que faltava.",
                       "Full Disk Access is on. Scan again to see what was missing.",
                       "Acceso total al disco activado. Analiza de nuevo para ver lo que faltaba.")
        }
    }

    func openFullDiskAccessSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") {
            NSWorkspace.shared.open(url)
        }
    }

    /// The badge shows only what cleaning takes. Large files, duplicates and apps to review
    /// are the person's own things, so a figure that held them would read as junk.
    func updateDockBadge() {
        let cleanup = total
        let show = SettingsStore.shared.showDockBadge && cleanup > 0
        NSApp?.dockTile.badgeLabel = show ? Fmt.short(cleanup) : nil
    }
}

/// Paths removed by one page, checked against another page's list.
enum RemovedPaths {
    /// Tells every page that `gone` left the disk, so no list offers those paths again or counts
    /// their size. Every removal ends here, whatever page started it: the cleanup categories,
    /// the disk map, large files, duplicates, worktrees and the uninstaller. `sizes` holds what
    /// removed paths weighed, when the page knows it, so a cleanup item that held one shrinks.
    /// The apps are measured again in the background unless the page that removed them
    /// reads them itself. The Dock badge is set last, once every list is pruned.
    @MainActor
    static func announce(_ gone: Set<String>, sizes: [String: Int64] = [:], remeasureApps: Bool = true) {
        guard !gone.isEmpty else { return }
        let model = AppModel.shared
        let tools = ToolsModel.shared
        model.rememberIfScanning(gone)
        model.forget(removed: gone, sizes: sizes)
        tools.forgetLargeFiles(removed: gone)
        tools.forgetApps(removed: gone)
        DuplicatesModel.shared.forget(removed: gone)
        DiskMapModel.shared.forget(removed: gone)
        BranchesModel.shared.forget(removed: gone)
        if remeasureApps && !model.isBusy && tools.appsPhase == .loaded {
            tools.loadAppsQuietly(cancel: Engine.ToolCancel())
        }
        model.updateDockBadge()
    }

    /// What each removed path weighed, read from the list a page removed it from.
    static func sizes<Entry>(of list: [Entry], in gone: Set<String>, path: (Entry) -> String,
                             size: (Entry) -> Int64) -> [String: Int64] {
        var sizes: [String: Int64] = [:]
        for entry in list where gone.contains(path(entry)) {
            sizes[path(entry)] = size(entry)
        }
        return sizes
    }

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
