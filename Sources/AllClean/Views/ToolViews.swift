import AppKit
import SwiftUI

/// Header shared by the tool pages: title, one line of context and the main action.
private struct ToolHeader<Action: View>: View {
    let title: String
    let detail: String
    @ViewBuilder let action: () -> Action

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(title).font(.title2.weight(.semibold))
                Text(detail)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Space.l)
            action()
        }
        .padding(.horizontal, Space.xl)
        .padding(.top, Space.xl)
        .padding(.bottom, Space.m)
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
        VStack(spacing: Space.s) {
            Spacer()
            switch phase {
            case .loading:
                ProgressView().controlSize(.small)
                Text(progress.isEmpty ? tr("Procurando…", "Looking…") : progress)
                    .font(.callout.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: 480)
            case .failed:
                Text(tr("Não deu para terminar a busca.", "The search didn't finish."))
                Button(tr("Tentar de novo", "Try again"), action: retry).secondaryButton()
            case .idle:
                Text(idleText).foregroundStyle(.secondary)
            case .loaded:
                Text(emptyText).foregroundStyle(.secondary)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity)
        .padding(Space.xl)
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
            ToolHeader(title: Tool.uninstaller.title,
                       detail: tr("O app e os arquivos que ele deixa na Biblioteca vão juntos para a Lixeira. Apps da Apple não aparecem.",
                                  "The app and the files it keeps in your Library go to the Trash together. Apple apps aren't listed.")) {
                Button(tools.appsPhase == .loaded ? tr("Atualizar lista", "Refresh list") : tr("Listar apps", "List apps")) {
                    tools.loadApps()
                }
                .secondaryButton()
                .disabled(tools.appsPhase == .loading)
            }
            if !tools.appsSupported {
                ToolState(phase: .loaded, progress: "", idleText: "",
                          emptyText: tr("Disponível só no macOS por enquanto.", "Only available on macOS for now."),
                          retry: tools.loadApps)
            } else if visible.isEmpty || tools.appsPhase == .loading {
                ToolState(phase: tools.appsPhase, progress: tools.progressText,
                          idleText: tr("A lista aparece quando você pedir. Medir cada app leva alguns segundos.",
                                       "The list appears when you ask. Measuring each app takes a few seconds."),
                          emptyText: search.isEmpty ? tr("Nenhum app para listar.", "No apps to list.")
                                                    : tr("Nenhum app com “\(search)”.", "No apps match “\(search)”."),
                          retry: tools.loadApps)
            } else {
                List(visible) { app in
                    AppRow(app: app) { pending = app }
                }
                .listStyle(.inset)
            }
        }
        .searchable(text: $search, placement: .toolbar, prompt: tr("Buscar apps", "Search apps"))
        .navigationTitle(Tool.uninstaller.title)
        .task { if tools.appsPhase == .idle { tools.loadApps() } }
        .confirmationDialog(
            pending.map { tr("Desinstalar o \($0.name)?", "Uninstall \($0.name)?") } ?? "",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            titleVisibility: .visible,
            presenting: pending
        ) { app in
            Button(tr("Mover \(Fmt.bytes(app.total)) à Lixeira", "Move \(Fmt.bytes(app.total)) to the Trash"),
                   role: .destructive) {
                tools.uninstall(app)
            }
            Button(tr("Cancelar", "Cancel"), role: .cancel) {}
        } message: { app in
            Text(tr("O app e \(app.leftovers.count) itens da Biblioteca vão para a Lixeira. Você pode restaurá-los pelo Finder.",
                    "The app and \(app.leftovers.count) Library items go to the Trash. You can restore them from the Finder."))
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
                    Text(tr("Aberto", "Open"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .help(tr("Feche o app para desinstalar.", "Quit the app to uninstall it."))
                }
                Button(tr("Desinstalar…", "Uninstall…"), action: uninstall)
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
                                Button(tr("Mostrar no Finder", "Show in Finder")) {
                                    model.revealInFinder(URL(fileURLWithPath: leftover.path))
                                }
                            }
                        }
                    }
                    .padding(.top, Space.xs)
                } label: {
                    Text(tr("\(app.leftovers.count) itens na Biblioteca · \(Fmt.bytes(app.leftoverSize))",
                            "\(app.leftovers.count) Library items · \(Fmt.bytes(app.leftoverSize))"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(.leading, 44)
            }
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder")) { model.revealInFinder(URL(fileURLWithPath: app.path)) }
        }
    }

    private var details: String {
        let version = app.version.map { tr("versão \($0)", "version \($0)") } ?? ""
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
            ToolHeader(title: Tool.largeFiles.title,
                       detail: tr("Arquivos grandes na sua pasta pessoal, fora da Biblioteca. O que está em Nunca apagar aparece com cadeado e não pode ser movido.",
                                  "Large files in your home folder, outside the Library. Anything in Never delete shows a lock and can't be moved.")) {
                HStack(spacing: Space.s) {
                    Picker(tr("A partir de", "At least"), selection: $tools.minLargeFileSize) {
                        ForEach(Self.sizes, id: \.self) { Text(Fmt.bytes($0)).tag($0) }
                    }
                    .fixedSize()
                    Button(tools.largeFilesPhase == .loaded ? tr("Buscar de novo", "Search again") : tr("Buscar", "Search")) {
                        selected = []
                        tools.loadLargeFiles()
                    }
                    .secondaryButton()
                    .disabled(tools.largeFilesPhase == .loading)
                }
            }
            if tools.largeFiles.isEmpty || tools.largeFilesPhase == .loading {
                ToolState(phase: tools.largeFilesPhase, progress: tools.progressText,
                          idleText: tr("Escolha o tamanho mínimo e busque.", "Pick the minimum size and search."),
                          emptyText: tr("Nenhum arquivo desse tamanho fora das pastas ignoradas.",
                                        "No files that large outside the skipped folders."),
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
                            "\(chosen.count) selected · \(Fmt.bytes(chosenSize))"))
                        .font(.headline)
                        .monospacedDigit()
                    Spacer()
                    Button(tr("Mover à Lixeira…", "Move to Trash…")) { confirming = true }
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
        .confirmationDialog(tr("Mover \(chosen.count) arquivos à Lixeira?", "Move \(chosen.count) files to the Trash?"),
                            isPresented: $confirming, titleVisibility: .visible) {
            Button(tr("Mover \(Fmt.bytes(chosenSize)) à Lixeira", "Move \(Fmt.bytes(chosenSize)) to the Trash"),
                   role: .destructive) {
                tools.moveLargeFilesToTrash(chosen)
                selected.subtract(chosen.map(\.id))
            }
            Button(tr("Cancelar", "Cancel"), role: .cancel) {}
        } message: {
            Text(tr("Os arquivos selecionados serão movidos à Lixeira. Você pode restaurá-los pelo Finder.",
                    "The selected files will be moved to the Trash. You can restore them from the Finder."))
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
                    .help(tr("Na lista Nunca apagar", "On the Never delete list"))
                    .accessibilityLabel(Text(tr("Protegido", "Protected")))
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
            Button(tr("Mostrar no Finder", "Show in Finder")) { model.revealInFinder(URL(fileURLWithPath: file.path)) }
        }
    }
}
