import Foundation
import ServiceManagement

/// "Open AllClean when the Mac starts", through the system's own Login Items list, so the
/// person can also see and change it in System Settings. Nothing is stored here: the system
/// is the only source of truth, read again each time a settings page appears.
@MainActor
final class LaunchAtLogin: ObservableObject {
    static let shared = LaunchAtLogin()

    /// On, or waiting for the person to allow it in System Settings.
    @Published private(set) var isEnabled = false
    /// The system asks the person to allow it in System Settings › General › Login Items.
    @Published private(set) var needsApproval = false
    @Published private(set) var isChanging = false

    private init() {}

    func refresh() {
        apply(SMAppService.mainApp.status)
    }

    /// Registers or unregisters the app. The call talks to a system service, so it runs off
    /// the main thread and the window keeps answering.
    func set(_ enabled: Bool) {
        guard !isChanging, enabled != isEnabled else { return }
        isChanging = true
        Task.detached(priority: .userInitiated) {
            let service = SMAppService.mainApp
            let failure = Self.change(service, enabled: enabled)
            let status = service.status
            await MainActor.run {
                let model = LaunchAtLogin.shared
                model.isChanging = false
                model.apply(status)
                if let failure {
                    AppModel.shared.toast = tr("Não deu para mudar isso agora: \(failure)",
                                               "Couldn't change this right now: \(failure)",
                                               "No se pudo cambiar ahora: \(failure)")
                } else if model.needsApproval {
                    AppModel.shared.toast = tr("Falta permitir o AllClean em Ajustes do Sistema › Geral › Itens de Início.",
                                               "Allow AllClean in System Settings › General › Login Items to finish.",
                                               "Falta permitir AllClean en Ajustes del Sistema › General › Ítems de inicio.")
                }
            }
        }
    }

    /// Returns the system's reason when the change fails.
    nonisolated private static func change(_ service: SMAppService, enabled: Bool) -> String? {
        do {
            if enabled {
                try service.register()
            } else {
                try service.unregister()
            }
            return nil
        } catch {
            return error.localizedDescription
        }
    }

    private func apply(_ status: SMAppService.Status) {
        isEnabled = status == .enabled || status == .requiresApproval
        needsApproval = status == .requiresApproval
    }
}
