import SwiftUI

/// What opens by itself when you log in or the Mac starts, with a switch for each item
/// AllClean can change. Switching off never deletes anything.
struct LoginItemsView: View {
    @ObservedObject private var startup = LoginItemsModel.shared

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: Tool.loginItems.symbol, title: Tool.loginItems.title,
                       detail: tr("O que abre sozinho quando você entra no Mac. Desligar não apaga nada e dá para ligar de novo quando quiser.",
                                  "What opens by itself when you log in. Switching off deletes nothing and you can turn it back on anytime.",
                                  "Lo que se abre solo al iniciar sesión. Desactivar no borra nada y puedes volver a activarlo cuando quieras.")) {
                HStack(spacing: Space.m) {
                    Button {
                        startup.openSystemSettings()
                    } label: {
                        Label(tr("Abrir nos Ajustes do Sistema", "Open in System Settings", "Abrir en Ajustes del Sistema"),
                              systemImage: "gearshape")
                    }
                    .secondaryButton()
                    Spacer(minLength: 0)
                    Button(tr("Atualizar", "Refresh", "Actualizar")) { startup.load() }
                        .secondaryButton()
                        .disabled(startup.phase == .loading)
                }
            }
            Divider()
            if !startup.supported {
                ToolState(phase: .loaded, progress: "", idleText: "",
                          emptyText: tr("Disponível só no macOS por enquanto.", "Only available on macOS for now.",
                                        "Por ahora solo está disponible en macOS."),
                          retry: { startup.load() })
            } else if startup.phase != .loaded || startup.items.isEmpty {
                // The page reads the items as soon as it opens, so "not read yet" shows as loading.
                ToolState(phase: startup.phase == .idle ? .loading : startup.phase, progress: "",
                          idleText: tr("Lendo os itens de login…", "Reading the login items…",
                                       "Leyendo los elementos de inicio…"),
                          emptyText: tr("Nada abre sozinho além do que os Ajustes do Sistema mostram.",
                                        "Nothing opens by itself besides what System Settings shows.",
                                        "Nada se abre solo además de lo que muestran los Ajustes del Sistema."),
                          retry: { startup.load() })
            } else {
                List {
                    Section {
                        OtherLoginItemsRow { startup.openSystemSettings() }
                    }
                    if !startup.userItems.isEmpty {
                        Section(tr("Só para você", "Just for you", "Solo para ti")) {
                            ForEach(startup.userItems) { item in row(item) }
                        }
                    }
                    if !startup.systemItems.isEmpty {
                        Section(tr("Para todos os usuários do Mac", "For everyone on this Mac",
                                   "Para todos los usuarios del Mac")) {
                            ForEach(startup.systemItems) { item in row(item) }
                        }
                    }
                }
                .listStyle(.inset)
            }
        }
        .navigationTitle(Tool.loginItems.title)
        .task { if startup.phase == .idle { startup.load() } }
    }

    private func row(_ item: Engine.StartupItem) -> some View {
        LoginItemRow(item: item, busy: startup.changing.contains(item.id)) { enabled in
            startup.set(item, enabled: enabled)
        }
    }
}

/// The apps in "Open at Login" can only be read through private files or by asking System
/// Events (which brings up a permission prompt), so this row points to where macOS shows them.
private struct OtherLoginItemsRow: View {
    let open: () -> Void

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: "macwindow.on.rectangle")
                .font(.system(size: 18))
                .foregroundStyle(.secondary)
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(tr("Outros apps que abrem ao iniciar sessão", "Other apps that open at login",
                        "Otras apps que se abren al iniciar sesión"))
                    .font(.body.weight(.medium))
                    .lineLimit(1)
                Text(tr("A lista \"Abrir ao iniciar sessão\" fica nos Ajustes do Sistema.",
                        "The \"Open at Login\" list is in System Settings.",
                        "La lista \"Abrir al iniciar sesión\" está en Ajustes del Sistema."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
            }
            Spacer(minLength: Space.s)
            Button(tr("Ver nos Ajustes", "View in Settings", "Ver en Ajustes"), action: open)
                .secondaryButton()
        }
        .padding(.vertical, Space.xs)
    }
}

private struct LoginItemRow: View {
    let item: Engine.StartupItem
    let busy: Bool
    let setEnabled: (Bool) -> Void
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            icon
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: Space.s) {
                    Text(item.name).font(.body.weight(.medium)).lineLimit(1)
                    if item.programMissing {
                        StateBadge(text: tr("Programa não existe mais", "Program is gone", "El programa ya no existe"),
                                   tint: .orange)
                    }
                }
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: Space.s)
            if busy {
                ProgressView().controlSize(.small)
            }
            control
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: item.location))
            }
        }
    }

    @ViewBuilder
    private var icon: some View {
        if let path = item.appIcon ?? item.app {
            FileIcon(path: path, size: 28)
        } else {
            Image(systemName: item.kind == "launchDaemon" ? "gearshape.2" : "gearshape")
                .font(.system(size: 18))
                .foregroundStyle(.secondary)
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
        }
    }

    @ViewBuilder
    private var control: some View {
        if item.canChange {
            Toggle(tr("Abrir sozinho", "Open by itself", "Abrir solo"),
                   isOn: Binding(get: { item.enabled }, set: { setEnabled($0) }))
                .toggleStyle(.switch)
                .controlSize(.small)
                .labelsHidden()
                .disabled(busy)
                .accessibilityLabel(Text(item.name))
        } else {
            Text(item.needsAdmin ? tr("Só um administrador muda", "Only an admin can change it", "Solo un administrador lo cambia")
                                 : tr("Mude pelos Ajustes do Sistema", "Change it in System Settings",
                                      "Cámbialo en Ajustes del Sistema"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.trailing)
        }
    }

    /// What it runs, or where it is set, and whether it is on.
    private var detail: String {
        let state = item.enabled ? tr("Ligado", "On", "Activado") : tr("Desligado", "Off", "Desactivado")
        let what = item.program.map { Fmt.tildePath($0) } ?? Fmt.tildePath(item.location)
        return state + " · " + what
    }
}
