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
struct ToolState: View {
    let phase: ToolsModel.Phase
    let progress: String
    let idleText: String
    let emptyText: String
    let retry: () -> Void
    /// Shown as a Cancel button while loading, for searches that can be stopped.
    var cancel: (() -> Void)? = nil

    var body: some View {
        switch phase {
        case .loading:
            StatusView(kind: .loading, title: tr("Procurando…", "Looking…", "Buscando…"),
                       detail: progress.isEmpty ? nil : progress,
                       action: cancel.map { stop in (label: tr("Cancelar", "Cancel", "Cancelar"), perform: stop) })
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

/// Every app, or the ones worth a look first. The same page serves the Uninstall apps tool,
/// which opens on every app, and the Apps to review group, which opens on the suggestions.
struct UninstallerView: View {
    /// The list the page opens on.
    let focus: ToolsModel.AppFilter
    @EnvironmentObject private var tools: ToolsModel
    @State private var search = ""
    @State private var pending: Engine.InstalledApp?
    /// An uninstall asked for on an app's own screen, confirmed once that screen is closed.
    @State private var uninstallAfterSheet: Engine.InstalledApp?

    /// The apps shown: the suggested ones when that filter is on and there are any, all of them
    /// otherwise, narrowed by the search.
    private func appsToShow(_ suggestions: [AppSuggestion]) -> [Engine.InstalledApp] {
        let shown = showsSuggestions(suggestions) ? suggestions.map(\.app) : tools.apps
        guard !search.isEmpty else { return shown }
        return shown.filter {
            $0.name.localizedCaseInsensitiveContains(search) || $0.bundleId.localizedCaseInsensitiveContains(search)
        }
    }

    private func showsSuggestions(_ suggestions: [AppSuggestion]) -> Bool {
        tools.appFilter == .suggested && !suggestions.isEmpty
    }

    private var title: String { focus == .suggested ? ReviewGroup.suggestedApps.title : Tool.uninstaller.title }
    private var symbol: String { focus == .suggested ? ReviewGroup.suggestedApps.symbol : Tool.uninstaller.symbol }

    var body: some View {
        let suggestions = tools.suggestions
        let shown = appsToShow(suggestions)
        return VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: symbol, title: title,
                       detail: tr("Clique num app para limpar só o cache, apagar os dados ou desinstalar. Apps da Apple não aparecem.",
                                  "Click an app to clear just its cache, clear its data or uninstall it. Apple apps aren't listed.",
                                  "Haz clic en una app para borrar solo su caché, borrar sus datos o desinstalarla. Las apps de Apple no aparecen.")) {
                HStack(spacing: Space.m) {
                    if !suggestions.isEmpty {
                        SuggestionFilter(filter: $tools.appFilter, count: suggestions.count)
                    }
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
                    .disabled(tools.appsPhase == .loading || tools.uninstalling != nil)
                }
            }
            Divider()
            if showsSuggestions(suggestions) && tools.appsPhase != .loading {
                ToolNotice(symbol: "lightbulb", text: SuggestionFilter.explanation)
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.m)
            } else if focus == .suggested && suggestions.isEmpty && tools.appsPhase == .loaded {
                ToolNotice(symbol: "checkmark.circle",
                           text: tr("Nenhum app parado nem com cache grande agora. Abaixo estão todos os seus apps.",
                                    "No idle apps and no large caches right now. All your apps are below.",
                                    "Ninguna app sin uso ni con mucha caché ahora. Abajo están todas tus apps."))
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.m)
            }
            if !tools.appsSupported {
                ToolState(phase: .loaded, progress: "", idleText: "",
                          emptyText: tr("Disponível só no macOS por enquanto.", "Only available on macOS for now.",
                                        "Por ahora solo está disponible en macOS."),
                          retry: tools.loadApps)
            } else if shown.isEmpty || tools.appsPhase == .loading {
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
                List(shown) { app in
                    AppRow(app: app, reasons: tools.suggestionReasons(for: app),
                           uninstalling: tools.uninstalling == app.id, canUninstall: tools.uninstalling == nil,
                           open: { tools.openedApp = app }, uninstall: { pending = app })
                }
                .listStyle(.inset)
            }
        }
        .navigationTitle(title)
        .onAppear { tools.appFilter = focus }
        .task { if tools.appsPhase == .idle { tools.loadApps() } }
        .sheet(item: $tools.openedApp, onDismiss: {
            pending = uninstallAfterSheet
            uninstallAfterSheet = nil
        }) { app in
            AppDetailView(appID: app.id) { uninstallAfterSheet = $0 }
                .environmentObject(tools)
                .environmentObject(AppModel.shared)
        }
        .confirmationDialog(
            pending.map { tr("Desinstalar o \($0.name)?", "Uninstall \($0.name)?", "¿Desinstalar \($0.name)?") } ?? "",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            titleVisibility: .visible,
            presenting: pending
        ) { app in
            // Only a removal that can't be undone is destructive: by default it all goes to the Trash.
            Button(uninstallButton(app), role: Removal.confirmRole) {
                tools.uninstall(app)
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: { app in
            Text(uninstallMessage(app))
        }
    }

    private func uninstallButton(_ app: Engine.InstalledApp) -> String {
        let amount = Fmt.bytes(app.size + tools.chosenLeftoverSize(of: app) + tools.chosenSystemSize(of: app))
        return tr("Desinstalar (\(amount))", "Uninstall (\(amount))", "Desinstalar (\(amount))")
    }

    /// What an uninstall takes: the app and its ticked items. Items found only by the app's
    /// name stay unless they were ticked on its screen. The app itself always goes to the Trash,
    /// so it can't be left half deleted; see `ToolsModel.uninstall`.
    private func uninstallMessage(_ app: Engine.InstalledApp) -> String {
        let count = tools.chosenLeftovers(of: app).count
        let kept = app.leftovers.count - count
        var main = Removal.isPermanent ? Self.permanentMessage(count) : Self.trashMessage(count)
        if let outside = Self.systemMessage(tools.chosenSystemLeftovers(of: app).count) {
            main += " " + outside
        }
        guard kept > 0 else { return main }
        let rest = kept == 1
            ? tr("1 item desmarcado fica. Abra o app na lista para conferir.",
                 "1 unticked item stays. Open the app in the list to check it.",
                 "1 elemento sin marcar se queda. Abre la app en la lista para revisarlo.")
            : tr("\(kept) itens desmarcados ficam. Abra o app na lista para conferir.",
                 "\(kept) unticked items stay. Open the app in the list to check them.",
                 "\(kept) elementos sin marcar se quedan. Abre la app en la lista para revisarlos.")
        return main + " " + rest
    }

    private static func trashMessage(_ count: Int) -> String {
        switch count {
        case 0:
            return tr("O app vai para a Lixeira. Você pode restaurá-lo pelo Finder.",
                      "The app goes to the Trash. You can restore it from the Finder.",
                      "La app va a la Papelera. Puedes restaurarla desde el Finder.")
        case 1:
            return tr("O app e 1 item que ele guarda vão para a Lixeira. Você pode restaurá-los pelo Finder.",
                      "The app and 1 item it keeps go to the Trash. You can restore them from the Finder.",
                      "La app y 1 elemento que guarda van a la Papelera. Puedes restaurarlos desde el Finder.")
        default:
            return tr("O app e \(count) itens que ele guarda vão para a Lixeira. Você pode restaurá-los pelo Finder.",
                      "The app and \(count) items it keeps go to the Trash. You can restore them from the Finder.",
                      "La app y \(count) elementos que guarda van a la Papelera. Puedes restaurarlos desde el Finder.")
        }
    }

    /// What happens to the ticked items outside the home folder, if any.
    private static func systemMessage(_ count: Int) -> String? {
        switch count {
        case 0:
            return nil
        case 1:
            return tr("O item marcado fora da sua pasta é apagado para sempre, e o macOS vai pedir a senha de administrador.",
                      "The ticked item outside your home folder is deleted for good, and macOS will ask for the administrator password.",
                      "El elemento marcado fuera de tu carpeta se borra para siempre, y macOS pedirá la contraseña de administrador.")
        default:
            return tr("Os \(count) itens marcados fora da sua pasta são apagados para sempre, e o macOS vai pedir a senha de administrador.",
                      "The \(count) ticked items outside your home folder are deleted for good, and macOS will ask for the administrator password.",
                      "Los \(count) elementos marcados fuera de tu carpeta se borran para siempre, y macOS pedirá la contraseña de administrador.")
        }
    }

    private static func permanentMessage(_ count: Int) -> String {
        let app = tr("O app vai para a Lixeira, para não ficar pela metade se alguma parte dele estiver protegida.",
                     "The app goes to the Trash, so it can't be left half deleted if part of it is protected.",
                     "La app va a la Papelera, para que no quede a medias si alguna parte está protegida.")
        switch count {
        case 0:
            return app
        case 1:
            return app + " " + tr("O item que ele guarda é apagado na hora, sem passar pela Lixeira. Não dá para desfazer.",
                                  "The item it keeps is deleted right away, skipping the Trash. This can't be undone.",
                                  "El elemento que guarda se borra al momento, sin pasar por la Papelera. No se puede deshacer.")
        default:
            return app + " " + tr("Os \(count) itens que ele guarda são apagados na hora, sem passar pela Lixeira. Não dá para desfazer.",
                                  "The \(count) items it keeps are deleted right away, skipping the Trash. This can't be undone.",
                                  "Los \(count) elementos que guarda se borran al momento, sin pasar por la Papelera. No se puede deshacer.")
        }
    }
}

/// Switches the uninstaller between every app and the suggested ones.
private struct SuggestionFilter: View {
    @Binding var filter: ToolsModel.AppFilter
    let count: Int

    var body: some View {
        Picker(tr("Mostrar", "Show", "Mostrar"), selection: $filter) {
            Text(tr("Todos", "All", "Todas")).tag(ToolsModel.AppFilter.all)
            Text(tr("Sugestões (\(count))", "Suggestions (\(count))", "Sugerencias (\(count))"))
                .tag(ToolsModel.AppFilter.suggested)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }

    /// What makes an app a suggestion, shown above the suggested list.
    static var explanation: String {
        let months = AppSuggestions.unusedMonths
        let size = Fmt.bytes(AppSuggestions.largeCacheBytes)
        return tr("Apps que você não abre há mais de \(months) meses ou que guardam mais de \(size) de cache. É só uma sugestão: nada é marcado para remover.",
                  "Apps you haven't opened in over \(months) months or that keep more than \(size) of cache. Just a suggestion: nothing is picked for removal.",
                  "Apps que no abres desde hace más de \(months) meses o que guardan más de \(size) de caché. Es solo una sugerencia: no se marca nada para borrar.")
    }
}

private struct AppRow: View {
    let app: Engine.InstalledApp
    /// Why the app is suggested, if it is.
    let reasons: [AppSuggestions.Reason]
    /// This app is being removed now.
    let uninstalling: Bool
    /// No other uninstall is running, so this one can start.
    let canUninstall: Bool
    let open: () -> Void
    let uninstall: () -> Void
    @EnvironmentObject private var model: AppModel
    @State private var hovering = false

    var body: some View {
        HStack(spacing: Space.m) {
            FileIcon(path: app.path, size: 32)
            VStack(alignment: .leading, spacing: 2) {
                Text(app.name).font(.body.weight(.medium)).lineLimit(1)
                if reasons.isEmpty {
                    Text(details)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                } else {
                    Label(AppSuggestions.describe(reasons), systemImage: "lightbulb")
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .lineLimit(1)
                }
            }
            Spacer(minLength: Space.s)
            if uninstalling {
                SweepingBroom(size: 16)
                Text(tr("Desinstalando…", "Uninstalling…", "Desinstalando…"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            } else if app.running {
                Text(tr("Aberto", "Open", "Abierta"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Text(Fmt.bytes(app.total))
                .font(.body.weight(.semibold))
                .monospacedDigit()
            Image(systemName: "chevron.right")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.tertiary)
                .opacity(hovering ? 1 : 0.6)
                .accessibilityHidden(true)
        }
        .padding(.vertical, Space.xs)
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
        .onHover { hovering = $0 }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(named: tr("Abrir", "Open", "Abrir"), open)
        .contextMenu {
            Button(tr("Abrir", "Open", "Abrir"), action: open)
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: app.path))
            }
            Divider()
            Button(tr("Desinstalar…", "Uninstall…", "Desinstalar…"), action: uninstall)
                .disabled(app.running || !canUninstall)
        }
    }

    /// Version, then how the space splits between cache and data, so the list says at a
    /// glance which apps keep the most.
    private var details: String {
        let version = app.version.map { tr("versão \($0)", "version \($0)", "versión \($0)") }
        let cache = (app.cacheSize ?? 0) > 0
            ? tr("cache \(Fmt.bytes(app.cacheSize ?? 0))", "cache \(Fmt.bytes(app.cacheSize ?? 0))",
                 "caché \(Fmt.bytes(app.cacheSize ?? 0))")
            : nil
        return [version, cache].compactMap { $0 }.joined(separator: " · ")
    }
}


// MARK: - Large files

/// The kinds of file the engine tells apart, with a name and a symbol for the filter.
enum LargeFileKind: String, CaseIterable, Identifiable {
    case video, image, audio, archive, diskImage, document, appOrInstaller, other

    var id: String { rawValue }

    var title: String {
        switch self {
        case .video: return tr("Vídeos", "Videos", "Vídeos")
        case .image: return tr("Imagens", "Images", "Imágenes")
        case .audio: return tr("Áudio", "Audio", "Audio")
        case .archive: return tr("Compactados", "Archives", "Comprimidos")
        case .diskImage: return tr("Imagens de disco", "Disk images", "Imágenes de disco")
        case .document: return tr("Documentos", "Documents", "Documentos")
        case .appOrInstaller: return tr("Apps e instaladores", "Apps and installers", "Apps e instaladores")
        case .other: return tr("Outros", "Other", "Otros")
        }
    }

    var symbol: String {
        switch self {
        case .video: return "film"
        case .image: return "photo"
        case .audio: return "music.note"
        case .archive: return "doc.zipper"
        case .diskImage: return "opticaldiscdrive"
        case .document: return "doc.text"
        case .appOrInstaller: return "shippingbox"
        case .other: return "doc"
        }
    }
}

struct LargeFilesView: View {
    enum Order: Hashable { case size, date }

    @EnvironmentObject private var tools: ToolsModel
    @State private var selected: Set<String> = []
    @State private var confirming = false
    @State private var kind: LargeFileKind?
    @State private var order: Order = .size

    private static let sizes: [Int64] = [100_000_000, 500_000_000, 1_000_000_000, 5_000_000_000]
    private static let ages: [Int] = [0, 90, 180, 365]

    /// The files that pass the kind filter, in the chosen order (oldest first by date).
    private var visible: [Engine.LargeFile] {
        let filtered = kind.map { chosenKind in tools.largeFiles.filter { $0.kind == chosenKind.rawValue } }
            ?? tools.largeFiles
        switch order {
        case .size:
            return filtered.sorted { $0.size > $1.size }
        case .date:
            return filtered.sorted {
                ($0.modified ?? Double.greatestFiniteMagnitude) < ($1.modified ?? Double.greatestFiniteMagnitude)
            }
        }
    }

    /// Only what is selected and shown can be removed, so a hidden file never goes by surprise.
    private var chosen: [Engine.LargeFile] { visible.filter { selected.contains($0.id) && !$0.protected } }
    private var chosenSize: Int64 { chosen.reduce(Int64(0)) { $0 + $1.size } }
    private var showsResults: Bool { !tools.largeFiles.isEmpty && tools.largeFilesPhase == .loaded }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: ReviewGroup.largeFiles.symbol, title: ReviewGroup.largeFiles.title,
                       detail: tr("Arquivos grandes na sua pasta pessoal ou em outro disco. O que está em Nunca apagar aparece com cadeado e não sai.",
                                  "Large files in your home folder or on another disk. Anything in Never delete shows a lock and stays.",
                                  "Archivos grandes en tu carpeta personal o en otro disco. Lo que está en Nunca borrar aparece con un candado y se queda.")) {
                VStack(alignment: .leading, spacing: Space.m) {
                    searchControls
                    if showsResults {
                        resultControls
                    }
                }
            }
            Divider()
            if tools.largeFiles.isEmpty || tools.largeFilesPhase == .loading {
                ToolState(phase: tools.largeFilesPhase, progress: tools.progressText,
                          idleText: tr("Escolha onde procurar e o tamanho mínimo, depois busque.",
                                       "Pick where to look and the minimum size, then search.",
                                       "Elige dónde buscar y el tamaño mínimo, luego busca."),
                          emptyText: tr("Nenhum arquivo assim fora das pastas ignoradas.",
                                        "No files like that outside the skipped folders.",
                                        "Ningún archivo así fuera de las carpetas omitidas."),
                          retry: tools.loadLargeFiles)
            } else {
                List(visible) { file in
                    LargeFileRow(file: file, showDate: order == .date, isOn: Binding(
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
            if showsResults {
                SelectionBar(summary: selectionSummary, actionTitle: Removal.barButton,
                             destructive: Removal.isPermanent, busy: tools.removingLargeFiles,
                             disabled: chosen.isEmpty) {
                    confirming = true
                }
            }
        }
        .navigationTitle(ReviewGroup.largeFiles.title)
        .onChange(of: tools.largeFiles) {
            // A new search may not have the kind that was picked.
            if let kind, !tools.largeFiles.contains(where: { $0.kind == kind.rawValue }) { self.kind = nil }
        }
        .confirmationDialog(Removal.confirmTitle(count: chosen.count, noun: .files),
                            isPresented: $confirming, titleVisibility: .visible) {
            Button(Removal.confirmButton(size: chosenSize), role: Removal.confirmRole) {
                let files = chosen
                tools.removeLargeFiles(files)
                selected.subtract(files.map(\.id))
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(Removal.confirmMessage)
        }
    }

    // MARK: Controls

    private var searchControls: some View {
        HStack(spacing: Space.m) {
            DiskPicker(choice: $tools.largeFilesPlace)
            Picker(tr("Tamanho mínimo", "Minimum size", "Tamaño mínimo"), selection: $tools.minLargeFileSize) {
                ForEach(Self.sizes, id: \.self) { size in
                    Text(tr("A partir de \(Fmt.bytes(size))", "At least \(Fmt.bytes(size))",
                            "Desde \(Fmt.bytes(size))")).tag(size)
                }
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
            Picker(tr("Sem uso há", "Unused for", "Sin usar desde hace"), selection: $tools.largeFilesMinAgeDays) {
                ForEach(Self.ages, id: \.self) { days in
                    Text(Self.ageTitle(days)).tag(days)
                }
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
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

    private var resultControls: some View {
        HStack(spacing: Space.m) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: Space.s) {
                    KindChip(title: tr("Todos", "All", "Todos"), symbol: "square.grid.2x2",
                             count: tools.largeFiles.count, isOn: kind == nil) { kind = nil }
                    ForEach(presentKinds) { item in
                        KindChip(title: item.title, symbol: item.symbol,
                                 count: tools.largeFiles.filter { $0.kind == item.rawValue }.count,
                                 isOn: kind == item) { kind = item }
                    }
                }
            }
            Picker(tr("Ordem", "Order", "Orden"), selection: $order) {
                Text(tr("Maiores", "Largest", "Más grandes")).tag(Order.size)
                Text(tr("Mais antigos", "Oldest", "Más antiguos")).tag(Order.date)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        }
    }

    private var presentKinds: [LargeFileKind] {
        LargeFileKind.allCases.filter { item in tools.largeFiles.contains { $0.kind == item.rawValue } }
    }

    private var selectionSummary: String {
        let size = Fmt.bytes(chosenSize)
        return chosen.count == 1
            ? tr("1 selecionado · \(size)", "1 selected · \(size)", "1 seleccionado · \(size)")
            : tr("\(chosen.count) selecionados · \(size)", "\(chosen.count) selected · \(size)",
                 "\(chosen.count) seleccionados · \(size)")
    }

    private static func ageTitle(_ days: Int) -> String {
        switch days {
        case 0: return tr("Qualquer data", "Any date", "Cualquier fecha")
        case 365: return tr("Sem uso há 1 ano", "Unused for 1 year", "Sin usar desde hace 1 año")
        default:
            let months = days / 30
            return tr("Sem uso há \(months) meses", "Unused for \(months) months", "Sin usar desde hace \(months) meses")
        }
    }
}

/// A filter button with a symbol, a name and how many files it holds.
private struct KindChip: View {
    let title: String
    let symbol: String
    let count: Int
    let isOn: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.xs) {
                Image(systemName: symbol)
                    .accessibilityHidden(true)
                Text(title)
                Text(verbatim: "\(count)")
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
            .font(.callout)
            .padding(.horizontal, Space.m)
            .frame(height: 26)
            .background(isOn ? Color.brand.opacity(0.16) : Color.primary.opacity(0.05), in: Capsule())
            .foregroundStyle(isOn ? Color.brand : Color.primary)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

private struct LargeFileRow: View {
    let file: Engine.LargeFile
    let showDate: Bool
    @Binding var isOn: Bool
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: $isOn)
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(file.protected)
                .accessibilityLabel(Text(file.name))
            summary
                .togglesOnClick {
                    if !file.protected { isOn.toggle() }
                }
            Button {
                model.revealInFinder(URL(fileURLWithPath: file.path))
            } label: {
                Image(systemName: "magnifyingglass")
            }
            .buttonStyle(.borderless)
            .help(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder"))
            .accessibilityLabel(Text(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")))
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

    /// The icon, the name, the path and the age: a click anywhere here ticks the box too.
    private var summary: some View {
        HStack(spacing: Space.m) {
            FileIcon(path: file.path, size: 28)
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
            Text(when)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    /// The day it last changed when sorting by date, how long it sat unused otherwise.
    private var when: String {
        if showDate, let day = ToolDate.short(file.modified) { return day }
        return file.ageDays < 9999 ? Fmt.age(days: file.ageDays) : ""
    }
}
