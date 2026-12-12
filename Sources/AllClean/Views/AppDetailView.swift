import SwiftUI

/// One app's own screen, like the app info page on a phone: how much it takes, split into
/// the app, its cache and its data, with a way to clear each one apart.
/// Clearing the cache is the light step. Clearing the data is the strong one, so it says what
/// goes and asks first. Everything goes to the Trash and the Protection rules still apply.
struct AppDetailView: View {
    let appID: String
    /// Asks the page to confirm an uninstall once this sheet is closed.
    let uninstall: (Engine.InstalledApp) -> Void

    @EnvironmentObject private var tools: ToolsModel
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var asking: ToolsModel.ClearKind?
    @State private var showFiles = false

    /// The newest copy of the app, since clearing refreshes the list.
    private var app: Engine.InstalledApp? { tools.apps.first { $0.id == appID } }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if let app {
                header(app)
                StorageSummary(app: app)
                actions(app)
                files(app)
            } else {
                Text(tr("Este app não está mais na lista.", "This app is no longer listed.",
                        "Esta app ya no está en la lista."))
                    .foregroundStyle(.secondary)
            }
            HStack {
                Spacer()
                Button(tr("Fechar", "Close", "Cerrar")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(Space.xl)
        .frame(width: 460)
        .confirmationDialog(dialogTitle, isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }),
                            titleVisibility: .visible, presenting: asking) { kind in
            if let app {
                Button(confirmLabel(kind, app), role: kind == .data || Removal.isPermanent ? .destructive : nil) {
                    tools.clear(kind, of: app)
                }
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: { kind in
            Text(confirmMessage(kind))
        }
    }

    // MARK: Parts

    private func header(_ app: Engine.InstalledApp) -> some View {
        HStack(spacing: Space.m) {
            FileIcon(path: app.path, size: 56)
            VStack(alignment: .leading, spacing: 2) {
                Text(app.name)
                    .font(.title3.weight(.semibold))
                    .lineLimit(1)
                Text([app.version.map { tr("versão \($0)", "version \($0)", "versión \($0)") }, app.bundleId]
                    .compactMap { $0 }
                    .joined(separator: " · "))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
                if let opened = tools.lastOpened[app.path] {
                    Text(Self.lastOpenedLine(opened))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                let reasons = tools.suggestionReasons(for: app)
                if !reasons.isEmpty {
                    Label(AppSuggestions.describe(reasons), systemImage: "lightbulb")
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .lineLimit(1)
                }
            }
            Spacer(minLength: Space.s)
            if app.running {
                Text(tr("Aberto", "Open", "Abierta"))
                    .font(.caption.weight(.medium))
                    .padding(.horizontal, Space.s)
                    .padding(.vertical, 2)
                    .background(Color.brand.opacity(0.14), in: Capsule())
                    .foregroundStyle(Color.brand)
            }
        }
    }

    private func actions(_ app: Engine.InstalledApp) -> some View {
        let busy = tools.clearing == app.id
        let blocked = app.running || tools.clearing != nil
        let cache = app.cacheSize ?? 0
        return VStack(alignment: .leading, spacing: Space.m) {
            if app.running {
                Label(tr("Feche o \(app.name) para limpar ou desinstalar.",
                         "Quit \(app.name) to clear or uninstall it.",
                         "Cierra \(app.name) para limpiarla o desinstalarla."),
                      systemImage: "info.circle")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            ActionRow(title: tr("Limpar cache", "Clear cache", "Borrar caché"),
                      detail: tr("Arquivos temporários. O app cria de novo quando precisar. Logins e ajustes ficam.",
                                 "Temporary files. The app makes them again when it needs them. Logins and settings stay.",
                                 "Archivos temporales. La app los vuelve a crear cuando los necesite. Las sesiones y los ajustes se quedan."),
                      button: cache > 0 ? Fmt.bytes(cache) : tr("Vazio", "Empty", "Vacío")) {
                asking = .cache
            }
            .disabled(blocked || cache == 0)

            ActionRow(title: tr("Apagar dados", "Clear data", "Borrar datos"),
                      detail: tr("Logins, ajustes e tudo o que ele guarda. O app volta a ser como recém-instalado.",
                                 "Logins, settings and everything it keeps. The app goes back to how it was when first installed.",
                                 "Sesiones, ajustes y todo lo que guarda. La app vuelve a estar como recién instalada."),
                      button: tr("Apagar…", "Clear…", "Borrar…"), destructive: true) {
                asking = .data
            }
            .disabled(blocked || app.leftovers.isEmpty)

            ActionRow(title: tr("Desinstalar", "Uninstall", "Desinstalar"),
                      detail: tr("O app e tudo o que ele deixa na Biblioteca.",
                                 "The app and everything it leaves in your Library.",
                                 "La app y todo lo que deja en tu Biblioteca."),
                      button: tr("Desinstalar…", "Uninstall…", "Desinstalar…"), destructive: true) {
                uninstall(app)
                dismiss()
            }
            .disabled(blocked)

            if busy {
                HStack(spacing: Space.s) {
                    SweepingBroom(size: 18)
                    Text(tr("Limpando…", "Cleaning…", "Limpiando…"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: busy)
    }

    @ViewBuilder
    private func files(_ app: Engine.InstalledApp) -> some View {
        if !app.leftovers.isEmpty {
            DisclosureGroup(isExpanded: $showFiles) {
                VStack(alignment: .leading, spacing: Space.xs) {
                    ForEach(app.leftovers, id: \.path) { leftover in
                        HStack(spacing: Space.s) {
                            Text(Fmt.tildePath(leftover.path))
                                .font(.caption.monospaced())
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Spacer(minLength: Space.s)
                            Text(Fmt.bytes(leftover.size))
                                .font(.caption)
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                        .contextMenu {
                            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                                model.revealInFinder(URL(fileURLWithPath: leftover.path))
                            }
                        }
                    }
                }
                .padding(.top, Space.xs)
            } label: {
                Text(tr("Ver os \(app.leftovers.count) itens na Biblioteca",
                        "See the \(app.leftovers.count) Library items",
                        "Ver los \(app.leftovers.count) elementos de la Biblioteca"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
    }

    /// When Spotlight last saw the app open, like "Aberto pela última vez em 12 de mar. de 2026".
    private static func lastOpenedLine(_ date: Date) -> String {
        let day = Fmt.day(date)
        return tr("Aberto pela última vez em \(day)", "Last opened on \(day)", "Abierta por última vez el \(day)")
    }

    // MARK: Confirmation

    private var dialogTitle: String {
        guard let app, let asking else { return "" }
        switch asking {
        case .cache: return tr("Limpar o cache do \(app.name)?", "Clear the cache of \(app.name)?",
                               "¿Borrar la caché de \(app.name)?")
        case .data: return tr("Apagar os dados do \(app.name)?", "Clear the data of \(app.name)?",
                              "¿Borrar los datos de \(app.name)?")
        }
    }

    private func confirmLabel(_ kind: ToolsModel.ClearKind, _ app: Engine.InstalledApp) -> String {
        let size = kind == .cache ? (app.cacheSize ?? 0) : app.leftoverSize
        return Removal.confirmButton(size: size)
    }

    private func confirmMessage(_ kind: ToolsModel.ClearKind) -> String {
        switch kind {
        case .cache where Removal.isPermanent:
            return tr("Logins e ajustes ficam. O cache é apagado sem passar pela Lixeira.",
                      "Logins and settings stay. The cache is deleted without going to the Trash.",
                      "Las sesiones y los ajustes se quedan. La caché se borra sin pasar por la Papelera.")
        case .data where Removal.isPermanent:
            return tr("O app continua instalado, mas perde logins, ajustes e o que guardou. Tudo é apagado na hora e não dá para desfazer.",
                      "The app stays installed but loses its logins, settings and what it kept. Everything is deleted right away and can't be undone.",
                      "La app sigue instalada, pero pierde sesiones, ajustes y lo que guardó. Todo se borra al momento y no se puede deshacer.")
        case .cache:
            return tr("Logins e ajustes ficam. Você pode restaurar tudo pelo Finder.",
                      "Logins and settings stay. You can restore everything from the Finder.",
                      "Las sesiones y los ajustes se quedan. Puedes restaurarlo todo desde el Finder.")
        case .data:
            return tr("O app continua instalado, mas perde logins, ajustes e o que guardou. Tudo vai para a Lixeira e pode ser restaurado pelo Finder.",
                      "The app stays installed but loses its logins, settings and what it kept. Everything goes to the Trash and can be restored from the Finder.",
                      "La app sigue instalada, pero pierde sesiones, ajustes y lo que guardó. Todo va a la Papelera y se puede restaurar desde el Finder.")
        }
    }
}

/// How much the app takes, as one bar split in three, with the numbers under it.
private struct StorageSummary: View {
    let app: Engine.InstalledApp

    private var parts: [(label: String, size: Int64, tint: Color)] {
        [(tr("App", "App", "App"), app.size, .brand),
         (tr("Cache", "Cache", "Caché"), app.cacheSize ?? 0, .teal),
         (tr("Dados e ajustes", "Data and settings", "Datos y ajustes"), app.dataSize, .orange)]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(alignment: .firstTextBaseline) {
                Text(tr("Armazenamento", "Storage", "Almacenamiento"))
                    .font(.headline)
                Spacer()
                Text(Fmt.bytes(app.total))
                    .font(.headline)
                    .monospacedDigit()
            }
            GeometryReader { geo in
                let total = max(1, parts.reduce(Int64(0)) { $0 + $1.size })
                let gaps = CGFloat(max(0, parts.filter { $0.size > 0 }.count - 1)) * 2
                HStack(spacing: 2) {
                    ForEach(parts.indices, id: \.self) { index in
                        let part = parts[index]
                        if part.size > 0 {
                            Rectangle()
                                .fill(part.tint)
                                .frame(width: max(3, (geo.size.width - gaps) * CGFloat(part.size) / CGFloat(total)))
                        }
                    }
                }
                .clipShape(Capsule())
            }
            .frame(height: 10)
            .accessibilityHidden(true)
            VStack(spacing: Space.xs) {
                ForEach(parts.indices, id: \.self) { index in
                    let part = parts[index]
                    HStack(spacing: Space.s) {
                        Circle().fill(part.tint).frame(width: 8, height: 8)
                        Text(part.label).font(.callout)
                        Spacer()
                        Text(Fmt.bytes(part.size))
                            .font(.callout)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
        }
        .padding(Space.l)
        .panel()
    }
}

/// A step on the app's screen: what it does in two lines, and its button.
private struct ActionRow: View {
    let title: String
    let detail: String
    let button: String
    var destructive = false
    let action: () -> Void

    var body: some View {
        HStack(alignment: .center, spacing: Space.m) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.body.weight(.medium))
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Space.m)
            Button(button, role: destructive ? .destructive : nil, action: action)
                .secondaryButton()
                .tint(destructive ? Color.red : nil)
                .frame(minWidth: 96, alignment: .trailing)
        }
    }
}
