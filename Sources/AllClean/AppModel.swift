import AppKit
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    @Published var items: [FoundItem] = []
    @Published var selected: Set<String> = []
    @Published var isScanning = false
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

    func scan() {
        guard !isScanning else { return }
        InsightsModel.shared.cancel()
        scanGeneration += 1
        let generation = scanGeneration
        let cancel = Engine.ScanCancel()
        scanCancel = cancel
        isScanning = true
        scanFailed = false
        progressText = tr("Começando…", "Starting…", "Empezando…")
        Notifier.prepare()
        let options = SettingsStore.shared.snapshot()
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
                model.lastScanSeconds = Int(Date().timeIntervalSince(started).rounded())
                model.updateDockBadge()
                NSLog("AllClean scan finished: %d items in %d s", found.count, model.lastScanSeconds)
                model.notifyScanFinished()
                // The tools' summaries come after the results are on screen, in the background.
                if !model.scanFailed { InsightsModel.shared.refresh() }
            }
        }
    }

    private func notifyScanFinished() {
        if scanFailed {
            Notifier.post(tr("A análise não terminou", "The scan didn't finish", "El análisis no terminó"),
                          tr("Abra o AllClean para tentar de novo.", "Open AllClean to try again.",
                             "Abre AllClean para intentarlo de nuevo."))
        } else if items.isEmpty {
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Não há nada para limpar agora.", "There's nothing to clean right now.",
                             "No hay nada que limpiar ahora."))
        } else {
            Notifier.post(tr("Análise concluída", "Scan finished", "Análisis terminado"),
                          tr("Dá para liberar \(Fmt.bytes(total)) em \(items.count) itens.",
                             "You can free \(Fmt.bytes(total)) in \(items.count) items.",
                             "Puedes liberar \(Fmt.bytes(total)) en \(items.count) elementos."))
        }
    }

    /// Stops the running scan. Results from the last finished scan stay on screen.
    func cancelScan() {
        guard isScanning else { return }
        InsightsModel.shared.cancel()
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
        let freed = list.filter { done.contains($0.id) }.reduce(Int64(0)) { $0 + $1.size }
        let notMoved = result.failed.count + (result.refused?.count ?? 0)

        items.removeAll { done.contains($0.id) }
        selected.subtract(done)
        updateDockBadge()

        toast = Self.trashMessage(freed: freed, notMoved: notMoved)
        Notifier.post(tr("Limpeza concluída", "Cleanup finished", "Limpieza terminada"),
                      Self.trashMessage(freed: freed, notMoved: notMoved))
        // App caches and old Downloads may have gone, so the summaries are counted again.
        if !done.isEmpty && !isScanning { InsightsModel.shared.refresh() }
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

    func updateDockBadge() {
        let show = SettingsStore.shared.showDockBadge && total > 0
        NSApp?.dockTile.badgeLabel = show ? Fmt.short(total) : nil
    }
}
