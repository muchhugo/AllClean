import AppKit
import SwiftUI

/// Top of a page: a tinted icon, the title and one line of context, with the page's controls
/// on a row of their own below. Kept as plain stacks, with no text-baseline alignment between
/// text and controls, so the layout settles in one pass.
struct PageHeader<Controls: View>: View {
    let symbol: String
    var tint: Color = .brand
    let title: String
    let detail: String
    @ViewBuilder let controls: () -> Controls

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .center, spacing: Space.m) {
                IconTile(symbol: symbol, tint: tint, size: 40)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.title2.weight(.semibold))
                        .accessibilityAddTraits(.isHeader)
                    Text(detail)
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Spacer(minLength: 0)
            }
            controls()
        }
        .padding(.horizontal, Space.xl)
        .padding(.top, Space.xl)
        .padding(.bottom, Space.m)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

extension PageHeader where Controls == EmptyView {
    init(symbol: String, tint: Color = .brand, title: String, detail: String) {
        self.init(symbol: symbol, tint: tint, title: title, detail: detail) { EmptyView() }
    }
}

/// A search field that lives in the page, not in the window's toolbar.
struct InlineSearch: View {
    @Binding var text: String
    let prompt: String

    var body: some View {
        HStack(spacing: Space.s) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField(prompt, text: $text)
                .textFieldStyle(.plain)
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(.tertiary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(tr("Limpar busca", "Clear search", "Borrar búsqueda")))
            }
        }
        .padding(.horizontal, Space.m)
        .frame(height: 30)
        .frame(maxWidth: 320)
        .background(Color.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }
}

/// Loading, empty and error states for the tool pages.
private struct ToolState: View {
    let phase: ToolsModel.Phase
    let progress: String
    let idleText: String
    let emptyText: String
    let retry: () -> Void

    var body: some View {
        switch phase {
        case .loading:
            StatusView(kind: .loading, title: tr("Procurando…", "Looking…", "Buscando…"),
                       detail: progress.isEmpty ? nil : progress)
        case .failed:
            StatusView(kind: .failed, title: tr("Não deu para terminar a busca.", "The search didn't finish.",
                                                "No se pudo terminar la búsqueda."),
                       action: (tr("Tentar de novo", "Try again", "Intentar de nuevo"), retry))
        case .idle:
            StatusView(kind: .empty, title: idleText)
        case .loaded:
            StatusView(kind: .empty, title: emptyText)
        }
    }
}

// MARK: - Uninstaller

struct UninstallerView: View {
    @EnvironmentObject private var tools: ToolsModel
    @State private var search = ""
    @State private var pending: Engine.InstalledApp?

    private var visible: [Engine.InstalledApp] {
        guard !search.isEmpty else { return tools.apps }
        return tools.apps.filter {
            $0.name.localizedCaseInsensitiveContains(search) || $0.bundleId.localizedCaseInsensitiveContains(search)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: Tool.uninstaller.symbol, title: Tool.uninstaller.title,
                       detail: tr("O app e os arquivos que ele deixa na Biblioteca vão juntos para a Lixeira. Apps da Apple não aparecem.",
                                  "The app and the files it keeps in your Library go to the Trash together. Apple apps aren't listed.",
                                  "La app y los archivos que deja en tu Biblioteca van juntos a la Papelera. Las apps de Apple no aparecen.")) {
                HStack(spacing: Space.m) {
                    InlineSearch(text: $search, prompt: tr("Buscar apps", "Search apps", "Buscar apps"))
                    Spacer(minLength: 0)
                    if tools.appsPhase == .loaded {
                        Text(tr("\(tools.apps.count) apps", "\(tools.apps.count) apps", "\(tools.apps.count) apps"))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    }
                    Button(tools.appsPhase == .loaded ? tr("Atualizar lista", "Refresh list", "Actualizar lista")
                                                      : tr("Listar apps", "List apps", "Mostrar apps")) {
                        tools.loadApps()
                    }
                    .secondaryButton()
                    .disabled(tools.appsPhase == .loading)
                }
            }
            Divider()
            if !tools.appsSupported {
                ToolState(phase: .loaded, progress: "", idleText: "",
                          emptyText: tr("Disponível só no macOS por enquanto.", "Only available on macOS for now.",
                                        "Por ahora solo está disponible en macOS."),
                          retry: tools.loadApps)
            } else if visible.isEmpty || tools.appsPhase == .loading {
                ToolState(phase: tools.appsPhase, progress: tools.progressText,
                          idleText: tr("A lista aparece quando você pedir. Medir cada app leva alguns segundos.",
                                       "The list appears when you ask. Measuring each app takes a few seconds.",
                                       "La lista aparece cuando la pidas. Medir cada app tarda unos segundos."),
                          emptyText: search.isEmpty ? tr("Nenhum app para listar.", "No apps to list.",
                                                         "No hay apps para mostrar.")
                                                    : tr("Nenhum app com “\(search)”.", "No apps match “\(search)”.",
                                                         "Ninguna app coincide con “\(search)”."),
                          retry: tools.loadApps)
            } else {
                List(visible) { app in
                    AppRow(app: app) { pending = app }
                }
                .listStyle(.inset)
            }
        }
        .navigationTitle(Tool.uninstaller.title)
        .task { if tools.appsPhase == .idle { tools.loadApps() } }
        .confirmationDialog(
            pending.map { tr("Desinstalar o \($0.name)?", "Uninstall \($0.name)?", "¿Desinstalar \($0.name)?") } ?? "",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            titleVisibility: .visible,
            presenting: pending
        ) { app in
            Button(tr("Mover \(Fmt.bytes(app.total)) à Lixeira", "Move \(Fmt.bytes(app.total)) to the Trash",
                      "Mover \(Fmt.bytes(app.total)) a la Papelera"),
                   role: .destructive) {
                tools.uninstall(app)
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: { app in
            Text(tr("O app e \(app.leftovers.count) itens da Biblioteca vão para a Lixeira. Você pode restaurá-los pelo Finder.",
                    "The app and \(app.leftovers.count) Library items go to the Trash. You can restore them from the Finder.",
                    "La app y \(app.leftovers.count) elementos de la Biblioteca van a la Papelera. Puedes restaurarlos desde el Finder."))
        }
    }
}

private struct AppRow: View {
    let app: Engine.InstalledApp
    let uninstall: () -> Void
    @EnvironmentObject private var model: AppModel
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            HStack(spacing: Space.m) {
                Image(nsImage: NSWorkspace.shared.icon(forFile: app.path))
                    .resizable()
                    .frame(width: 32, height: 32)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(app.name).font(.body.weight(.medium)).lineLimit(1)
                    Text(details)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer(minLength: Space.s)
                Text(Fmt.bytes(app.total))
                    .font(.body.weight(.semibold))
                    .monospacedDigit()
                if app.running {
                    Text(tr("Aberto", "Open", "Abierta"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .help(tr("Feche o app para desinstalar.", "Quit the app to uninstall it.",
                                 "Cierra la app para desinstalarla."))
                }
                Button(tr("Desinstalar…", "Uninstall…", "Desinstalar…"), action: uninstall)
                    .secondaryButton()
                    .disabled(app.running)
            }
            if !app.leftovers.isEmpty {
                DisclosureGroup(isExpanded: $expanded) {
                    VStack(alignment: .leading, spacing: Space.xs) {
                        ForEach(app.leftovers, id: \.path) { leftover in
                            HStack {
                                Text(Fmt.tildePath(leftover.path))
                                    .font(.caption.monospaced())
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                                Spacer()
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
                    Text(tr("\(app.leftovers.count) itens na Biblioteca · \(Fmt.bytes(app.leftoverSize))",
                            "\(app.leftovers.count) Library items · \(Fmt.bytes(app.leftoverSize))",
                            "\(app.leftovers.count) elementos en la Biblioteca · \(Fmt.bytes(app.leftoverSize))"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.leading, 44)
            }
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: app.path))
            }
        }
    }

    private var details: String {
        let version = app.version.map { tr("versão \($0)", "version \($0)", "versión \($0)") } ?? ""
        return [version, Fmt.tildePath(app.path)].filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

// MARK: - Large files

struct LargeFilesView: View {
    @EnvironmentObject private var tools: ToolsModel
    @EnvironmentObject private var model: AppModel
    @State private var selected: Set<String> = []
    @State private var confirming = false

    private static let sizes: [Int64] = [100_000_000, 500_000_000, 1_000_000_000, 5_000_000_000]

    private var chosen: [Engine.LargeFile] { tools.largeFiles.filter { selected.contains($0.id) && !$0.protected } }
    private var chosenSize: Int64 { chosen.reduce(0) { $0 + $1.size } }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: Tool.largeFiles.symbol, title: Tool.largeFiles.title,
                       detail: tr("Arquivos grandes na sua pasta pessoal, fora da Biblioteca. O que está em Nunca apagar aparece com cadeado e não pode ser movido.",
                                  "Large files in your home folder, outside the Library. Anything in Never delete shows a lock and can't be moved.",
                                  "Archivos grandes en tu carpeta personal, fuera de la Biblioteca. Lo que está en Nunca borrar aparece con un candado y no se puede mover.")) {
                HStack(spacing: Space.m) {
                    Text(tr("A partir de", "At least", "A partir de"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    Picker(tr("A partir de", "At least", "A partir de"), selection: $tools.minLargeFileSize) {
                        ForEach(Self.sizes, id: \.self) { Text(Fmt.bytes($0)).tag($0) }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(maxWidth: 360)
                    Spacer(minLength: 0)
                    Button {
                        selected = []
                        tools.loadLargeFiles()
                    } label: {
                        Label(tools.largeFilesPhase == .loaded ? tr("Buscar de novo", "Search again", "Buscar de nuevo")
                                                               : tr("Buscar", "Search", "Buscar"),
                              systemImage: "magnifyingglass")
                    }
                    .primaryButton()
                    .disabled(tools.largeFilesPhase == .loading)
                }
            }
            Divider()
            if tools.largeFiles.isEmpty || tools.largeFilesPhase == .loading {
                ToolState(phase: tools.largeFilesPhase, progress: tools.progressText,
                          idleText: tr("Escolha o tamanho mínimo e busque.", "Pick the minimum size and search.",
                                       "Elige el tamaño mínimo y busca."),
                          emptyText: tr("Nenhum arquivo desse tamanho fora das pastas ignoradas.",
                                        "No files that large outside the skipped folders.",
                                        "Ningún archivo de ese tamaño fuera de las carpetas omitidas."),
                          retry: tools.loadLargeFiles)
            } else {
                List(tools.largeFiles) { file in
                    LargeFileRow(file: file, isOn: Binding(
                        get: { selected.contains(file.id) },
                        set: { on in
                            if on { selected.insert(file.id) } else { selected.remove(file.id) }
                        }))
                }
                .listStyle(.inset)
                .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 76) }
            }
        }
        .overlay(alignment: .bottom) {
            if !tools.largeFiles.isEmpty && tools.largeFilesPhase == .loaded {
                HStack(spacing: Space.l) {
                    Text(tr("\(chosen.count) selecionados · \(Fmt.bytes(chosenSize))",
                            "\(chosen.count) selected · \(Fmt.bytes(chosenSize))",
                            "\(chosen.count) seleccionados · \(Fmt.bytes(chosenSize))"))
                        .font(.headline)
                        .monospacedDigit()
                    Spacer()
                    Button(tr("Mover à Lixeira…", "Move to Trash…", "Mover a la Papelera…")) { confirming = true }
                        .primaryButton()
                        .controlSize(.large)
                        .disabled(chosen.isEmpty)
                        .keyboardShortcut(.delete, modifiers: .command)
                }
                .padding(.leading, Space.l)
                .padding(.trailing, Space.s)
                .padding(.vertical, Space.s)
                .floatingSurface()
                .padding(.horizontal, Space.xl)
                .padding(.bottom, Space.l)
            }
        }
        .navigationTitle(Tool.largeFiles.title)
        .confirmationDialog(tr("Mover \(chosen.count) arquivos à Lixeira?", "Move \(chosen.count) files to the Trash?",
                               "¿Mover \(chosen.count) archivos a la Papelera?"),
                            isPresented: $confirming, titleVisibility: .visible) {
            Button(tr("Mover \(Fmt.bytes(chosenSize)) à Lixeira", "Move \(Fmt.bytes(chosenSize)) to the Trash",
                      "Mover \(Fmt.bytes(chosenSize)) a la Papelera"),
                   role: .destructive) {
                tools.moveLargeFilesToTrash(chosen)
                selected.subtract(chosen.map(\.id))
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(tr("Os arquivos selecionados serão movidos à Lixeira. Você pode restaurá-los pelo Finder.",
                    "The selected files will be moved to the Trash. You can restore them from the Finder.",
                    "Los archivos seleccionados se moverán a la Papelera. Puedes restaurarlos desde el Finder."))
        }
    }
}

private struct LargeFileRow: View {
    let file: Engine.LargeFile
    @Binding var isOn: Bool
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: $isOn)
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(file.protected)
                .accessibilityLabel(Text(file.name))
            Image(nsImage: NSWorkspace.shared.icon(forFile: file.path))
                .resizable()
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(file.name).font(.body.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Text(Fmt.tildePath(file.path))
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: Space.s)
            if file.protected {
                Image(systemName: "lock.fill")
                    .foregroundStyle(.secondary)
                    .help(tr("Na lista Nunca apagar", "On the Never delete list", "En la lista Nunca borrar"))
                    .accessibilityLabel(Text(tr("Protegido", "Protected", "Protegido")))
            }
            Text(file.ageDays < 9999 ? Fmt.age(days: file.ageDays) : "")
                .font(.caption)
                .foregroundStyle(.secondary)
            Text(Fmt.bytes(file.size))
                .font(.body.weight(.semibold))
                .monospacedDigit()
                .frame(width: 86, alignment: .trailing)
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: file.path))
            }
        }
    }
}
