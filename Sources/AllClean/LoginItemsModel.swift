import AppKit
import SwiftUI

/// State for the login items page: what opens when the person logs in or the Mac starts,
/// and turning each one on or off. Switching off only disables an item; it can be turned on again.
@MainActor
final class LoginItemsModel: ObservableObject {
    static let shared = LoginItemsModel()

    @Published private(set) var phase: ToolsModel.Phase = .idle
    @Published private(set) var items: [Engine.StartupItem] = []
    @Published private(set) var supported = true
    /// Items being switched right now, by id.
    @Published private(set) var changing: Set<String> = []

    private var reading = false

    private init() {}

    var userItems: [Engine.StartupItem] { items.filter { !$0.isSystemWide } }
    var systemItems: [Engine.StartupItem] { items.filter { $0.isSystemWide } }

    /// Reads the items off the main thread. A quiet read keeps the list on screen meanwhile.
    func load(quietly: Bool = false) {
        guard !reading else { return }
        reading = true
        if !quietly || phase != .loaded { phase = .loading }
        Task.detached(priority: .userInitiated) {
            let result = Engine.listStartup()
            await MainActor.run { LoginItemsModel.shared.finishLoad(result) }
        }
    }

    private func finishLoad(_ result: Engine.StartupResult?) {
        reading = false
        guard let result else {
            phase = .failed
            return
        }
        items = result.items.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        supported = result.supported
        phase = .loaded
    }

    /// Turns one item on or off off the main thread, then reads the list again.
    func set(_ item: Engine.StartupItem, enabled: Bool) {
        guard item.canChange, !changing.contains(item.id), item.enabled != enabled else { return }
        changing.insert(item.id)
        let id = item.id
        Task.detached(priority: .userInitiated) {
            let result = Engine.setStartup(id: id, enabled: enabled)
            await MainActor.run { LoginItemsModel.shared.finishChange(result, item: item, enabled: enabled) }
        }
    }

    private func finishChange(_ result: Engine.SetStartupResult?, item: Engine.StartupItem, enabled: Bool) {
        changing.remove(item.id)
        if let updated = result?.item, let index = items.firstIndex(where: { $0.id == item.id }) {
            items[index] = updated
        }
        if let result, result.changed {
            AppModel.shared.toast = enabled
                ? tr("\(item.name) vai abrir junto com o Mac.", "\(item.name) will open with your Mac.",
                     "\(item.name) se abrirá con el Mac.")
                : tr("\(item.name) não abre mais sozinho. Dá para ligar de novo quando quiser.",
                     "\(item.name) won't open by itself anymore. You can turn it back on anytime.",
                     "\(item.name) ya no se abrirá solo. Puedes volver a activarlo cuando quieras.")
        } else if result?.needsAdmin == true {
            AppModel.shared.toast = tr("Só um administrador pode mudar \(item.name).",
                                       "Only an administrator can change \(item.name).",
                                       "Solo un administrador puede cambiar \(item.name).")
        } else {
            let reason = result?.error ?? ""
            AppModel.shared.toast = tr("Não deu para mudar \(item.name). \(reason)",
                                       "\(item.name) couldn't be changed. \(reason)",
                                       "No se pudo cambiar \(item.name). \(reason)")
                .trimmingCharacters(in: .whitespaces)
        }
        load(quietly: true)
    }

    /// Opens System Settings › General › Login Items, where macOS lists the rest.
    func openSystemSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension") {
            NSWorkspace.shared.open(url)
        }
    }
}
