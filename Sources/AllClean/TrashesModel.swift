import SwiftUI

/// State for the Trash bins page: the Trash of the home folder and of each other disk.
/// Emptying is for good, so the page asks first in strong words.
@MainActor
final class TrashesModel: ObservableObject {
    static let shared = TrashesModel()

    @Published private(set) var phase: ToolsModel.Phase = .idle
    @Published private(set) var bins: [Engine.TrashBin] = []
    /// At least one Trash could not be read without Full Disk Access.
    @Published private(set) var needsFullDiskAccess = false
    @Published private(set) var selected: Set<String> = []
    @Published private(set) var emptying = false
    /// Why a bin was not fully emptied, by its id, from the last try.
    @Published private(set) var failures: [String: String] = [:]

    private init() {}

    var selectedBins: [Engine.TrashBin] { bins.filter { selected.contains($0.id) } }
    var selectedSize: Int64 { selectedBins.reduce(Int64(0)) { $0 + $1.size } }

    private var reading = false

    /// Reads the bins off the main thread. A quiet read keeps the list on screen meanwhile.
    func load(quietly: Bool = false) {
        guard !reading else { return }
        reading = true
        if !quietly || phase != .loaded { phase = .loading }
        Task.detached(priority: .userInitiated) {
            let result = Engine.listTrashes()
            await MainActor.run { TrashesModel.shared.finishLoad(result) }
        }
    }

    private func finishLoad(_ result: Engine.TrashesResult?) {
        reading = false
        guard let result else {
            phase = .failed
            return
        }
        bins = result.trashes
        needsFullDiskAccess = result.needsFullDiskAccess
        let ids = Set(bins.map(\.id))
        selected = selected.intersection(ids)
        phase = .loaded
    }

    /// A bin that can't be read can't be emptied from here either.
    func canSelect(_ bin: Engine.TrashBin) -> Bool {
        !bin.needsFullDiskAccess && bin.items > 0 && !emptying
    }

    func toggle(_ bin: Engine.TrashBin) {
        if selected.contains(bin.id) {
            selected.remove(bin.id)
        } else if canSelect(bin) {
            selected.insert(bin.id)
        }
    }

    /// Empties the chosen bins for good, off the main thread, then reads them again.
    func emptySelected() {
        let ids = selectedBins.map(\.id)
        guard !emptying, !ids.isEmpty else { return }
        emptying = true
        failures = [:]
        Task.detached(priority: .userInitiated) {
            let result = Engine.emptyTrashes(ids: ids)
            await MainActor.run { TrashesModel.shared.finishEmptying(result, asked: ids) }
        }
    }

    private func finishEmptying(_ result: Engine.EmptyTrashesResult?, asked ids: [String]) {
        emptying = false
        guard let result else {
            AppModel.shared.toast = tr("Não deu para esvaziar as lixeiras.", "The Trash bins couldn't be emptied.",
                                       "No se pudieron vaciar las papeleras.")
            load(quietly: true)
            return
        }
        var reasons: [String: String] = [:]
        for failure in result.failed { reasons[failure.id] = failure.message }
        for id in result.refused where reasons[id] == nil {
            reasons[id] = tr("O AllClean não esvazia esta lixeira.", "AllClean doesn't empty this Trash.",
                             "AllClean no vacía esta papelera.")
        }
        failures = reasons
        selected.subtract(result.emptied)
        if result.needsFullDiskAccess { needsFullDiskAccess = true }

        let freed = Fmt.bytes(result.freedBytes)
        var message = tr("\(freed) liberados para sempre.", "\(freed) freed for good.", "\(freed) liberados para siempre.")
        if !reasons.isEmpty {
            message += " " + tr("Algumas lixeiras não ficaram vazias.", "Some Trash bins weren't fully emptied.",
                                "Algunas papeleras no quedaron vacías.")
        }
        AppModel.shared.toast = message
        load(quietly: true)
    }
}
