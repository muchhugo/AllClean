import AppKit
import SwiftUI

/// State for the tools that run on demand: the app uninstaller, the large file finder and
/// the list of disks the tools can look at.
@MainActor
final class ToolsModel: ObservableObject {
    static let shared = ToolsModel()

    enum Phase: Equatable { case idle, loading, loaded, failed }

    @Published private(set) var apps: [Engine.InstalledApp] = []
    @Published private(set) var appsPhase: Phase = .idle
    @Published private(set) var appsSupported = true
    @Published private(set) var largeFiles: [Engine.LargeFile] = []
    @Published private(set) var largeFilesPhase: Phase = .idle
    @Published var progressText = ""
    @Published var minLargeFileSize: Int64 = 500_000_000
    /// Where the large file finder looks: `DiskChoice.home` or a disk's root.
    @Published var largeFilesPlace = DiskChoice.home
    /// Only files untouched for this many days; 0 means any age.
    @Published var largeFilesMinAgeDays = 0
    /// The place the shown large files came from, so a clean asks for the right disk.
    @Published private(set) var largeFilesSearchedPlace = DiskChoice.home
    /// True while chosen large files are being removed.
    @Published private(set) var removingLargeFiles = false
    /// Mounted disks other than the system disk, for the disk pickers.
    @Published private(set) var otherVolumes: [Engine.Volume] = []
    /// The app whose own screen is open on the uninstaller page.
    @Published var openedApp: Engine.InstalledApp?
    /// Which apps the uninstaller lists: all of them or only the suggested ones.
    @Published var appFilter = AppFilter.all
    /// When each app was last opened, by path, for the apps Spotlight knows.
    @Published private(set) var lastOpened: [String: Date] = [:]
    /// Leftovers found only by an app's name that the person ticked, by app path. They start
    /// unticked, so nothing goes that the person hasn't looked at.
    @Published private(set) var tickedByName: [String: Set<String>] = [:]
    /// Leftovers named after the bundle id that the person unticked, by app path. They start ticked.
    @Published private(set) var untickedByID: [String: Set<String>] = [:]
    /// Items outside the home folder that the person ticked, by app path. They start unticked,
    /// since removing them asks for the administrator's password and deletes them for good.
    @Published private(set) var tickedSystem: [String: Set<String>] = [:]

    enum AppFilter: Hashable { case all, suggested }

    private init() {}

    private var readingVolumes = false

    /// Reads the mounted disks off the main thread. Called each time a disk picker shows,
    /// so a drive plugged in meanwhile appears.
    func loadVolumes() {
        guard !readingVolumes else { return }
        readingVolumes = true
        Task.detached(priority: .utility) {
            let volumes = Engine.listVolumes().filter { !$0.isSystem }
            await MainActor.run {
                let model = ToolsModel.shared
                model.readingVolumes = false
                if model.otherVolumes != volumes { model.otherVolumes = volumes }
            }
        }
    }

    private var readingApps = false
    /// A background listing asked for while another listing ran. It starts when that one ends.
    private var queuedQuietRead: Engine.ToolCancel?
    /// Bumped on every read of the last-opened dates, so only the newest one is kept.
    private var usageGeneration = 0

    /// The apps worth a look, with why. Recomputed from the list and the last-opened dates.
    var suggestions: [AppSuggestion] {
        AppSuggestions.list(apps: apps, lastOpened: lastOpened, now: Date())
    }

    func suggestionReasons(for app: Engine.InstalledApp) -> [AppSuggestions.Reason] {
        AppSuggestions.reasons(for: app, lastOpened: lastOpened[app.path], now: Date())
    }

    /// Lists the apps, for the uninstaller page.
    func loadApps() {
        readApps(quietly: false, cancel: Engine.ToolCancel())
    }

    /// Lists the apps in the background after a scan or a cleanup: the list on screen, if any,
    /// stays until the new one is ready, and no progress is shown. Stops soon after `cancel`,
    /// and a stopped listing changes nothing. Asked while another listing runs, it starts
    /// when that one ends.
    func loadAppsQuietly(cancel: Engine.ToolCancel) {
        guard !readingApps else {
            queuedQuietRead = cancel
            return
        }
        readApps(quietly: true, cancel: cancel)
    }

    private func readApps(quietly: Bool, cancel: Engine.ToolCancel) {
        guard !readingApps else { return }
        readingApps = true
        if !quietly || appsPhase != .loaded { appsPhase = .loading }
        let rules = SettingsStore.shared.rules
        let running = AppModel.shared.runningApps
        let priority: TaskPriority = quietly ? .utility : .userInitiated
        Task.detached(priority: priority) {
            let result = Engine.listApps(rules: rules, running: running, cancel: cancel) { message in
                guard !quietly else { return }
                Task { @MainActor in ToolsModel.shared.progressText = message }
            }
            await MainActor.run { ToolsModel.shared.finishReadingApps(result, quietly: quietly) }
        }
    }

    private func finishReadingApps(_ result: Engine.AppsResult?, quietly: Bool) {
        readingApps = false
        defer { startQueuedRead() }
        if !quietly { progressText = "" }
        let keepsShownList = quietly && result == nil && !apps.isEmpty
        if result?.cancelled == true || keepsShownList {
            if appsPhase == .loading { appsPhase = apps.isEmpty ? .idle : .loaded }
            return
        }
        apps = result?.apps ?? []
        appsSupported = result?.supported ?? true
        appsPhase = result == nil ? .failed : .loaded
        if result != nil { readLastOpened() }
    }

    private func startQueuedRead() {
        guard let next = queuedQuietRead else { return }
        queuedQuietRead = nil
        readApps(quietly: true, cancel: next)
    }

    /// Asks Spotlight when each app was last opened, off the main thread.
    private func readLastOpened() {
        usageGeneration += 1
        let generation = usageGeneration
        let paths = apps.map(\.path)
        Task.detached(priority: .utility) {
            let dates = AppUsage.lastOpened(paths)
            await MainActor.run {
                let model = ToolsModel.shared
                guard model.usageGeneration == generation else { return }
                model.lastOpened = dates
            }
        }
    }

    func loadLargeFiles() {
        guard largeFilesPhase != .loading else { return }
        largeFilesPhase = .loading
        Notifier.prepare()
        let rules = SettingsStore.shared.rules
        let minSize = minLargeFileSize
        let place = largeFilesPlace
        let minAge: Int? = largeFilesMinAgeDays > 0 ? largeFilesMinAgeDays : nil
        Task.detached(priority: .userInitiated) {
            let items = Engine.findLargeFiles(root: DiskChoice.root(place), minSizeBytes: minSize,
                                              minAgeDays: minAge, rules: rules) { message in
                Task { @MainActor in ToolsModel.shared.progressText = message }
            }
            await MainActor.run {
                let model = ToolsModel.shared
                model.largeFiles = items ?? []
                model.largeFilesSearchedPlace = place
                model.largeFilesPhase = items == nil ? .failed : .loaded
                model.progressText = ""
                if let items {
                    Notifier.post(tr("Busca concluída", "Search finished", "Búsqueda terminada"),
                                  items.count == 1
                                      ? tr("1 arquivo grande encontrado.", "1 large file found.",
                                           "1 archivo grande encontrado.")
                                      : tr("\(items.count) arquivos grandes encontrados.", "\(items.count) large files found.",
                                           "\(items.count) archivos grandes encontrados."))
                }
            }
        }
    }

    /// The app being uninstalled, so its row and its screen can show it and nothing else starts.
    @Published private(set) var uninstalling: String?

    /// What the engine did with an app and with its leftovers.
    private struct UninstallOutcome {
        let app: Engine.TrashResult
        /// Nil when the app stayed, so its data was never touched, or when nothing was ticked.
        let leftovers: Engine.TrashResult?
        /// What became of the ticked items outside the home folder. Nil when none were ticked.
        let system: Engine.SystemRemovalResult?
    }

    /// Removes the app and its ticked leftovers off the main thread, so a big app like Xcode
    /// doesn't freeze the window. An open app is never removed.
    ///
    /// The app bundle always goes to the Trash, even when Settings say to delete for good: a
    /// move to the Trash takes the whole bundle or nothing, while deleting file by file can stop
    /// halfway at a part the system protects and leave an app that no longer opens. Its leftovers
    /// follow the setting.
    func uninstall(_ app: Engine.InstalledApp) {
        guard uninstalling == nil, clearing == nil else { return }
        guard !isRunning(app) else {
            AppModel.shared.toast = tr("Feche o \(app.name) antes de desinstalar.",
                                       "Quit \(app.name) before uninstalling it.",
                                       "Cierra \(app.name) antes de desinstalar.")
            return
        }
        uninstalling = app.id
        let chosen = chosenLeftovers(of: app)
        let system = chosenSystemLeftovers(of: app)
        let prompt = Self.passwordPrompt(app)
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        Task.detached(priority: .userInitiated) {
            let outcome = ToolsModel.removeApp(app, leftovers: chosen, system: system, prompt: prompt,
                                               rules: rules, permanent: permanent)
            await MainActor.run {
                ToolsModel.shared.finishUninstall(app, leftovers: chosen, outcome: outcome, permanent: permanent)
            }
        }
    }

    /// The app goes first. Its data follows only once the app itself is in the Trash, so an app
    /// that can't be moved never loses its data. Its launch agents are stopped before their
    /// files go, the folder it sat in goes if nothing else is left there, and the ticked items
    /// outside the home folder go last, behind one password prompt. Blocks (the prompt waits for
    /// the person), so it runs off the main thread.
    nonisolated private static func removeApp(_ app: Engine.InstalledApp, leftovers: [Engine.Leftover],
                                              system: [Engine.SystemLeftover], prompt: String,
                                              rules: [ExclusionRule], permanent: Bool) -> UninstallOutcome {
        let first = Engine.moveToTrash([Engine.TrashTarget(path: app.path, gitRepo: nil)], rules: rules,
                                       permanent: false)
        guard first.done.contains(app.path) else {
            return UninstallOutcome(app: first, leftovers: nil, system: nil)
        }
        if let folder = app.vendorFolder {
            Engine.removeEmptyAppFolder(folder)
        }
        var rest: Engine.TrashResult?
        if !leftovers.isEmpty {
            Engine.unloadLaunchAgents(leftovers.map(\.path))
            rest = Engine.moveToTrash(leftovers.map { Engine.TrashTarget(path: $0.path, gitRepo: nil) },
                                      rules: rules, permanent: permanent)
        }
        let outside = system.isEmpty ? nil : Engine.removeSystemLeftovers(of: app, items: system, prompt: prompt)
        return UninstallOutcome(app: first, leftovers: rest, system: outside)
    }

    /// The line macOS shows in its password prompt.
    private static func passwordPrompt(_ app: Engine.InstalledApp) -> String {
        tr("O AllClean quer apagar os arquivos que o \(app.name) deixou fora da sua pasta.",
           "AllClean wants to delete the files \(app.name) left outside your home folder.",
           "AllClean quiere borrar los archivos que \(app.name) dejó fuera de tu carpeta.")
    }

    private func finishUninstall(_ app: Engine.InstalledApp, leftovers chosen: [Engine.Leftover],
                                 outcome: UninstallOutcome, permanent: Bool) {
        uninstalling = nil
        if outcome.app.done.contains(app.path) {
            let rest = outcome.leftovers
            let done = Set(rest?.done ?? [])
            let gone = done.union(rest?.missing ?? [])
            let freed = chosen.filter { done.contains($0.path) }.reduce(Int64(0)) { $0 + $1.size }
            apps.removeAll { $0.id == app.id }
            forgetChoices(of: app)
            let message = Self.uninstallMessage(app, freedLeftovers: freed, removedLeftovers: done.count,
                                                notRemoved: rest.map(Removal.notRemoved) ?? 0,
                                                missing: rest?.missing?.count ?? 0, permanent: permanent)
            AppModel.shared.toast = [message, outcome.system.flatMap(Self.systemMessage)]
                .compactMap { $0 }
                .joined(separator: " ")
            var sizes = RemovedPaths.sizes(of: chosen, in: gone, path: { $0.path }, size: { $0.size })
            sizes[app.path] = app.size
            RemovedPaths.announce(gone.union([app.path]), sizes: sizes, remeasureApps: false)
        } else if outcome.app.missing?.contains(app.path) == true {
            apps.removeAll { $0.id == app.id }
            forgetChoices(of: app)
            AppModel.shared.toast = Removal.missingMessage(1)
            RemovedPaths.announce([app.path], remeasureApps: false)
        } else {
            AppModel.shared.toast = tr(
                "Não deu para remover o \(app.name). Apps instalados pelo sistema ou por outro usuário pedem que você use o Finder.",
                "\(app.name) couldn't be removed. Apps installed by the system or another user need the Finder.",
                "No se pudo quitar \(app.name). Para las apps instaladas por el sistema o por otro usuario, usa el Finder.")
            loadApps()
        }
    }

    /// The toast after an uninstall. The app always went to the Trash; its leftovers went
    /// there too, or were deleted for good when Settings say so.
    private static func uninstallMessage(_ app: Engine.InstalledApp, freedLeftovers: Int64, removedLeftovers: Int,
                                         notRemoved: Int, missing: Int, permanent: Bool) -> String {
        guard permanent else {
            return Removal.doneMessage(freed: app.size + freedLeftovers, notMoved: notRemoved, permanent: false,
                                       changed: 1 + removedLeftovers, missing: missing)
        }
        let problems = Removal.problems(notMoved: notRemoved, missing: missing)
        let amount = Fmt.bytes(freedLeftovers)
        let message: String
        switch removedLeftovers {
        case 0:
            message = tr("O \(app.name) foi para a Lixeira.", "\(app.name) moved to the Trash.",
                         "\(app.name) se movió a la Papelera.")
        case 1:
            message = tr("O \(app.name) foi para a Lixeira e 1 item que ele guardava foi apagado para sempre (≈ \(amount)).",
                         "\(app.name) moved to the Trash and 1 item it kept was deleted for good (≈ \(amount)).",
                         "\(app.name) se movió a la Papelera y 1 elemento que guardaba se borró para siempre (≈ \(amount)).")
        default:
            message = tr("O \(app.name) foi para a Lixeira e \(removedLeftovers) itens que ele guardava foram apagados para sempre (≈ \(amount)).",
                         "\(app.name) moved to the Trash and \(removedLeftovers) items it kept were deleted for good (≈ \(amount)).",
                         "\(app.name) se movió a la Papelera y \(removedLeftovers) elementos que guardaba se borraron para siempre (≈ \(amount)).")
        }
        return problems.isEmpty ? message : message + " " + problems
    }

    /// What became of the items outside the home folder, when it is worth saying.
    private static func systemMessage(_ result: Engine.SystemRemovalResult) -> String? {
        if result.cancelled == true {
            return tr("Os itens fora da sua pasta ficaram, porque a senha não foi informada.",
                      "The items outside your home folder stayed, since no password was given.",
                      "Los elementos fuera de tu carpeta se quedaron, porque no se dio la contraseña.")
        }
        switch result.failed.count {
        case 0:
            return removedOutsideMessage(result.done.count)
        case 1:
            return tr("1 item fora da sua pasta não pôde ser apagado.",
                      "1 item outside your home folder couldn't be deleted.",
                      "No se pudo borrar 1 elemento fuera de tu carpeta.")
        default:
            return tr("\(result.failed.count) itens fora da sua pasta não puderam ser apagados.",
                      "\(result.failed.count) items outside your home folder couldn't be deleted.",
                      "No se pudieron borrar \(result.failed.count) elementos fuera de tu carpeta.")
        }
    }

    private static func removedOutsideMessage(_ count: Int) -> String? {
        switch count {
        case 0:
            return nil
        case 1:
            return tr("1 item fora da sua pasta foi apagado para sempre.",
                      "1 item outside your home folder was deleted for good.",
                      "1 elemento fuera de tu carpeta se borró para siempre.")
        default:
            return tr("\(count) itens fora da sua pasta foram apagados para sempre.",
                      "\(count) items outside your home folder were deleted for good.",
                      "\(count) elementos fuera de tu carpeta se borraron para siempre.")
        }
    }

    /// What clearing an app's storage takes away, like Android's "Clear cache" and "Clear storage".
    enum ClearKind {
        /// Only its caches. Logins and settings stay.
        case cache
        /// Everything it keeps in the Library: the app goes back to how it was when first installed.
        case data
    }

    /// The app whose storage is being moved to the Trash, so its screen can show it.
    @Published private(set) var clearing: String?

    /// Moves an app's caches, or all of its data, to the Trash. The app itself stays,
    /// and nothing is touched while it is open.
    func clear(_ kind: ClearKind, of app: Engine.InstalledApp) {
        guard clearing == nil, uninstalling == nil else { return }
        guard !isRunning(app) else {
            AppModel.shared.toast = tr("Feche o \(app.name) antes de limpar.", "Quit \(app.name) before clearing it.",
                                       "Cierra \(app.name) antes de limpiarla.")
            return
        }
        let chosen: [Engine.Leftover]
        switch kind {
        case .cache: chosen = chosenCaches(of: app)
        case .data: chosen = chosenLeftovers(of: app)
        }
        guard !chosen.isEmpty else { return }
        clearing = app.id
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        let stopsAgents = kind == .data
        Task.detached(priority: .userInitiated) {
            if stopsAgents { Engine.unloadLaunchAgents(chosen.map(\.path)) }
            let result = Engine.moveToTrash(chosen.map { Engine.TrashTarget(path: $0.path, gitRepo: nil) },
                                            rules: rules, permanent: permanent)
            await MainActor.run {
                let model = ToolsModel.shared
                let done = Set(result.done)
                let freed = chosen.filter { done.contains($0.path) }.reduce(Int64(0)) { $0 + $1.size }
                AppModel.shared.showCleanupToast(Removal.doneMessage(freed: freed,
                                                                     notMoved: Removal.notRemoved(result),
                                                                     permanent: permanent, changed: done.count,
                                                                     missing: result.missing?.count ?? 0),
                                                 result: result, freed: freed)
                model.clearing = nil
                let gone = done.union(result.missing ?? [])
                let sizes = RemovedPaths.sizes(of: chosen, in: gone, path: { $0.path }, size: { $0.size })
                // The page reads the apps again right below, with progress.
                RemovedPaths.announce(gone, sizes: sizes, remeasureApps: false)
                model.loadApps()
            }
        }
    }

    // MARK: - Which leftovers go

    /// Whether a leftover goes with the app. Those named after its bundle id start ticked,
    /// those found only by its name start unticked.
    func isChosen(_ leftover: Engine.Leftover, of app: Engine.InstalledApp) -> Bool {
        leftover.needsLook
            ? tickedByName[app.id, default: []].contains(leftover.path)
            : !untickedByID[app.id, default: []].contains(leftover.path)
    }

    func setChosen(_ chosen: Bool, _ leftover: Engine.Leftover, of app: Engine.InstalledApp) {
        if leftover.needsLook {
            Self.mark(leftover.path, in: &tickedByName, for: app.id, to: chosen)
        } else {
            Self.mark(leftover.path, in: &untickedByID, for: app.id, to: !chosen)
        }
    }

    /// The leftovers that go when the app is uninstalled or its data is cleared.
    func chosenLeftovers(of app: Engine.InstalledApp) -> [Engine.Leftover] {
        app.leftovers.filter { isChosen($0, of: app) }
    }

    func chosenLeftoverSize(of app: Engine.InstalledApp) -> Int64 {
        chosenLeftovers(of: app).reduce(Int64(0)) { $0 + $1.size }
    }

    /// The caches that go with "Clear cache": the ones whose leftover is ticked.
    func chosenCaches(of app: Engine.InstalledApp) -> [Engine.Leftover] {
        (app.caches ?? []).filter { cache in
            let holder = app.leftovers.first { cache.path == $0.path || cache.path.hasPrefix($0.path + "/") }
            return holder.map { isChosen($0, of: app) } ?? !cache.needsLook
        }
    }

    func chosenCacheSize(of app: Engine.InstalledApp) -> Int64 {
        chosenCaches(of: app).reduce(Int64(0)) { $0 + $1.size }
    }

    /// Whether an item outside the home folder goes with the app. They all start unticked.
    func isSystemChosen(_ item: Engine.SystemLeftover, of app: Engine.InstalledApp) -> Bool {
        tickedSystem[app.id, default: []].contains(item.path)
    }

    func setSystemChosen(_ chosen: Bool, _ item: Engine.SystemLeftover, of app: Engine.InstalledApp) {
        Self.mark(item.path, in: &tickedSystem, for: app.id, to: chosen)
    }

    /// The items outside the home folder that go when the app is uninstalled.
    func chosenSystemLeftovers(of app: Engine.InstalledApp) -> [Engine.SystemLeftover] {
        (app.systemLeftovers ?? []).filter { isSystemChosen($0, of: app) }
    }

    func chosenSystemSize(of app: Engine.InstalledApp) -> Int64 {
        chosenSystemLeftovers(of: app).reduce(Int64(0)) { $0 + $1.size }
    }

    private func forgetChoices(of app: Engine.InstalledApp) {
        tickedByName[app.id] = nil
        untickedByID[app.id] = nil
        tickedSystem[app.id] = nil
    }

    private static func mark(_ path: String, in map: inout [String: Set<String>], for appID: String, to member: Bool) {
        var paths = map[appID, default: []]
        if member { paths.insert(path) } else { paths.remove(path) }
        map[appID] = paths.isEmpty ? nil : paths
    }

    /// Removes the chosen large files, to the Trash or for good as Settings say, off the main thread.
    func removeLargeFiles(_ files: [Engine.LargeFile]) {
        let movable = files.filter { !$0.protected }
        guard !removingLargeFiles, !movable.isEmpty else { return }
        removingLargeFiles = true
        let targets = movable.map { Engine.TrashTarget(path: $0.path, gitRepo: nil) }
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        let volumes = DiskChoice.volumes(largeFilesSearchedPlace)
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(targets, rules: rules, permanent: permanent, volumes: volumes)
            await MainActor.run {
                let model = ToolsModel.shared
                let done = Set(result.done)
                let freed = movable.filter { done.contains($0.path) }.reduce(Int64(0)) { $0 + $1.size }
                let gone = done.union(result.missing ?? [])
                model.removingLargeFiles = false
                AppModel.shared.showCleanupToast(Removal.doneMessage(freed: freed,
                                                                     notMoved: Removal.notRemoved(result),
                                                                     permanent: permanent, changed: done.count,
                                                                     missing: result.missing?.count ?? 0),
                                                 result: result, freed: freed)
                let sizes = RemovedPaths.sizes(of: movable, in: gone, path: { $0.path }, size: { $0.size })
                RemovedPaths.announce(gone, sizes: sizes)
            }
        }
    }

    // MARK: - Lists from a full analysis

    /// Takes the apps a full analysis listed, with when each was last opened. A listing the
    /// page started itself wins, since it is newer.
    func adoptScannedApps(_ result: Engine.AppsResult, lastOpened dates: [String: Date]) {
        guard !readingApps else { return }
        apps = result.apps
        appsSupported = result.supported
        appsPhase = .loaded
        // A Spotlight read still running for an older list must not replace these dates.
        usageGeneration += 1
        lastOpened = dates
    }

    /// Takes the large files a full analysis found, of any age, on the disk the page had
    /// chosen. The age picker follows, so it says what the list shows. A search the page
    /// started itself wins.
    func adoptScannedLargeFiles(_ items: [Engine.LargeFile], searched place: String) {
        guard largeFilesPhase != .loading, !removingLargeFiles else { return }
        largeFiles = items
        // The disk chosen on the page stays chosen: the scan looked there.
        largeFilesSearchedPlace = place
        largeFilesMinAgeDays = 0
        largeFilesPhase = .loaded
    }

    /// Drops large files that were removed, here or from another page, so this list doesn't
    /// offer them again.
    func forgetLargeFiles(removed: Set<String>) {
        guard !removed.isEmpty else { return }
        largeFiles.removeAll { RemovedPaths.covers(removed, $0.path) }
    }

    /// Shows large files that a new "never delete" rule covers as protected, as the engine
    /// would list them, so they can't be picked and don't count.
    func markProtected(by rules: [ExclusionRule]) {
        guard largeFiles.contains(where: { !$0.protected && NeverDelete.protects(rules, $0.path) }) else { return }
        largeFiles = largeFiles.map { file -> Engine.LargeFile in
            var copy = file
            if NeverDelete.protects(rules, file.path) { copy.protected = true }
            return copy
        }
    }

    /// Drops apps whose bundle was removed from another page, like the disk map, so the
    /// uninstaller and the suggestions don't offer them again.
    func forgetApps(removed: Set<String>) {
        guard !removed.isEmpty else { return }
        let gone = apps.filter { RemovedPaths.covers(removed, $0.path) }
        guard !gone.isEmpty else { return }
        apps.removeAll { RemovedPaths.covers(removed, $0.path) }
        for app in gone { forgetChoices(of: app) }
    }

    /// Checked again right before uninstalling, since the list may be minutes old.
    /// The app is open, or a helper or agent of it is (an id that starts with the app's id).
    /// An app without a bundle id is matched by where it is.
    func isRunning(_ app: Engine.InstalledApp) -> Bool {
        let id = app.bundleId.lowercased()
        let path = URL(fileURLWithPath: app.path).standardizedFileURL.path
        return NSWorkspace.shared.runningApplications.contains { running in
            if let url = running.bundleURL, url.standardizedFileURL.path == path { return true }
            guard !id.isEmpty, let other = running.bundleIdentifier?.lowercased() else { return false }
            return other == id || other.hasPrefix(id + ".")
        }
    }
}
