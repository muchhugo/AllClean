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

    func loadApps() {
        guard appsPhase != .loading else { return }
        appsPhase = .loading
        let rules = SettingsStore.shared.rules
        let running = AppModel.shared.runningApps
        Task.detached(priority: .userInitiated) {
            let result = Engine.listApps(rules: rules, running: running) { message in
                Task { @MainActor in ToolsModel.shared.progressText = message }
            }
            await MainActor.run {
                let model = ToolsModel.shared
                model.apps = result?.apps ?? []
                model.appsSupported = result?.supported ?? true
                model.appsPhase = result == nil ? .failed : .loaded
                model.progressText = ""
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
                                  tr("\(items.count) arquivos grandes encontrados.", "\(items.count) large files found.",
                                     "\(items.count) archivos grandes encontrados."))
                }
            }
        }
    }

    /// Moves the app and its leftovers to the Trash. An open app is never moved.
    func uninstall(_ app: Engine.InstalledApp) {
        guard !isRunning(app) else {
            AppModel.shared.toast = tr("Feche o \(app.name) antes de desinstalar.",
                                       "Quit \(app.name) before uninstalling it.",
                                       "Cierra \(app.name) antes de desinstalar.")
            return
        }
        // The app goes first. Its data follows only once the app itself is in the Trash,
        // so an app that can't be moved never loses its data.
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        let first = Engine.moveToTrash([Engine.TrashTarget(path: app.path, gitRepo: nil)], rules: rules,
                                       permanent: permanent)
        let appGone = first.done.contains(app.path)
        var freed: Int64 = appGone ? app.size : 0
        var notMoved = 0
        if appGone {
            let rest = Engine.moveToTrash(app.leftovers.map { Engine.TrashTarget(path: $0.path, gitRepo: nil) },
                                          rules: rules, permanent: permanent)
            let done = Set(rest.done)
            freed += app.leftovers.filter { done.contains($0.path) }.reduce(Int64(0)) { $0 + $1.size }
            notMoved = rest.failed.count + (rest.refused?.count ?? 0)
        }

        if appGone {
            apps.removeAll { $0.id == app.id }
            AppModel.shared.toast = AppModel.trashMessage(freed: freed, notMoved: notMoved)
        } else {
            AppModel.shared.toast = tr(
                "O \(app.name) não pôde ir para a Lixeira. Apps instalados pelo sistema ou por outro usuário pedem que você use o Finder.",
                "\(app.name) couldn't be moved to the Trash. Apps installed by the system or another user need the Finder.",
                "No se pudo mover \(app.name) a la Papelera. Para las apps instaladas por el sistema o por otro usuario, usa el Finder.")
            loadApps()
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
        guard clearing == nil else { return }
        guard !isRunning(app) else {
            AppModel.shared.toast = tr("Feche o \(app.name) antes de limpar.", "Quit \(app.name) before clearing it.",
                                       "Cierra \(app.name) antes de limpiarla.")
            return
        }
        let chosen: [Engine.Leftover]
        switch kind {
        case .cache: chosen = app.caches ?? []
        case .data: chosen = app.leftovers
        }
        guard !chosen.isEmpty else { return }
        clearing = app.id
        let rules = SettingsStore.shared.rules
        let permanent = SettingsStore.shared.deleteForGood
        Task.detached(priority: .userInitiated) {
            let result = Engine.moveToTrash(chosen.map { Engine.TrashTarget(path: $0.path, gitRepo: nil) },
                                            rules: rules, permanent: permanent)
            await MainActor.run {
                let model = ToolsModel.shared
                let done = Set(result.done)
                let freed = chosen.filter { done.contains($0.path) }.reduce(Int64(0)) { $0 + $1.size }
                AppModel.shared.toast = AppModel.trashMessage(
                    freed: freed, notMoved: result.failed.count + (result.refused?.count ?? 0))
                model.clearing = nil
                model.loadApps()
            }
        }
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
                model.largeFiles.removeAll { done.contains($0.path) }
                model.removingLargeFiles = false
                AppModel.shared.toast = Removal.doneMessage(freed: freed, notMoved: Removal.notRemoved(result))
            }
        }
    }

    /// Checked again right before uninstalling, since the list may be minutes old.
    func isRunning(_ app: Engine.InstalledApp) -> Bool {
        NSWorkspace.shared.runningApplications.contains {
            $0.bundleIdentifier?.caseInsensitiveCompare(app.bundleId) == .orderedSame
        }
    }
}
