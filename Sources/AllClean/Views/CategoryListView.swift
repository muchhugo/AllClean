import AppKit
import SwiftUI

struct CategoryListView: View {
    let category: CleanCategory
    @EnvironmentObject private var model: AppModel
    @State private var filter: Filter = .all
    @State private var search = ""
    @State private var confirming = false

    enum Filter: Hashable { case all, unused, removed }

    private var all: [FoundItem] { model.items(in: category) }

    /// The filters that have something to show. A filter whose last item was cleaned goes away.
    private var availableFilters: Set<Filter> {
        var filters: Set<Filter> = [.all]
        if all.contains(where: { $0.tagKind == .old }) { filters.insert(.unused) }
        if all.contains(where: { $0.tagKind == .gone }) { filters.insert(.removed) }
        return filters
    }

    /// The chosen filter, or All once the chosen one has nothing left, so the list never sticks
    /// on "No items found".
    private var activeFilter: Filter { availableFilters.contains(filter) ? filter : .all }

    private var visible: [FoundItem] {
        all.filter { item in
            switch activeFilter {
            case .all: return true
            case .unused: return item.tagKind == .old
            case .removed: return item.tagKind == .gone
            }
        }
        .filter { item in
            search.isEmpty
                || item.name.localizedCaseInsensitiveContains(search)
                || item.displayPath.localizedCaseInsensitiveContains(search)
        }
    }

    /// What a clean takes: only the ticked items on screen. Ticked items that the search or the
    /// filter hide stay, and the bar says how many.
    private var chosen: [FoundItem] { visible.filter { model.isSelected($0) } }
    private var chosenSize: Int64 { chosen.reduce(0) { $0 + $1.size } }
    private var hiddenChosenCount: Int { all.filter { model.isSelected($0) }.count - chosen.count }

    /// What the chosen privacy items take away, browser by browser, said before they go.
    private var privacyLosses: [String] {
        var losses: [String] = []
        for loss in chosen.compactMap(\.privacyLoss) where !losses.contains(loss) {
            losses.append(loss)
        }
        return losses
    }

    private var confirmMessage: String {
        let removal = Removal.isPermanent
            ? tr("Os itens selecionados serão apagados agora, sem passar pela Lixeira. Não dá para desfazer.",
                 "The selected items will be deleted now, skipping the Trash. This can't be undone.",
                 "Los elementos seleccionados se borrarán ahora, sin pasar por la Papelera. No se puede deshacer.")
            : tr("Os itens selecionados serão movidos à Lixeira. Você pode restaurá-los pelo Finder. O espaço em disco será liberado quando a Lixeira for esvaziada.",
                 "The selected items will be moved to the Trash. You can restore them from the Finder. The disk space is freed when the Trash is emptied.",
                 "Los elementos seleccionados se moverán a la Papelera. Puedes restaurarlos desde el Finder. El espacio en disco se libera cuando se vacía la Papelera.")
        return (privacyLosses + [removal]).joined(separator: " ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            Divider()
            if visible.isEmpty {
                emptyState
            } else {
                List {
                    ForEach(visible) { item in
                        ItemRow(item: item)
                    }
                }
                .listStyle(.inset)
                .scrollContentBackground(.hidden)
                .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 84) }
            }
        }
        .overlay(alignment: .bottom) { actionBar }
        .navigationTitle(category.title)
        .onChange(of: availableFilters) {
            if !availableFilters.contains(filter) { filter = .all }
        }
        .confirmationDialog(
            Removal.confirmTitle(count: chosen.count, noun: .items),
            isPresented: $confirming,
            titleVisibility: .visible
        ) {
            Button(Removal.confirmButton(size: chosenSize),
                   role: category == .privacy ? ButtonRole.destructive : Removal.confirmRole) {
                model.moveToTrash(chosen)
            }
            if category == .privacy {
                // History and cookies: the safe answer is the default, so Return cancels.
                Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
                    .keyboardShortcut(.defaultAction)
            } else {
                Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
            }
        } message: {
            Text(confirmMessage)
        }
    }

    private var header: some View {
        PageHeader(symbol: category.symbol, tint: category.tint, title: category.title, detail: category.subtitle) {
            HStack(spacing: Space.m) {
                InlineSearch(text: $search, prompt: tr("Buscar", "Search", "Buscar"))
                if availableFilters.count > 1 {
                    filterPicker
                }
                Spacer(minLength: 0)
                // Items that are only shown (a browser open now) can't be ticked.
                let choosable = visible.filter { !$0.readOnly }
                if !choosable.isEmpty {
                    let allOn = choosable.allSatisfy { model.isSelected($0) }
                    Button(allOn ? tr("Desmarcar todos", "Deselect all", "Desmarcar todo")
                                 : tr("Marcar todos", "Select all", "Marcar todo")) {
                        for item in choosable { model.setSelected(item, !allOn) }
                    }
                    .secondaryButton()
                }
            }
        }
    }

    /// Where things go, or why the button waits, or how many ticked items the search or the
    /// filter hide.
    private var barHint: String {
        if model.isScanning {
            return tr("Dá para limpar quando a análise terminar.", "You can clean once the scan finishes.",
                      "Podrás limpiar cuando termine el análisis.")
        }
        let hidden = hiddenChosenCount
        guard hidden > 0 else { return Removal.hint }
        return hidden == 1
            ? tr("1 item marcado está escondido pela busca ou pelo filtro e fica de fora.",
                 "1 ticked item is hidden by the search or the filter and stays out.",
                 "1 elemento marcado está oculto por la búsqueda o el filtro y queda fuera.")
            : tr("\(hidden) itens marcados estão escondidos pela busca ou pelo filtro e ficam de fora.",
                 "\(hidden) ticked items are hidden by the search or the filter and stay out.",
                 "\(hidden) elementos marcados están ocultos por la búsqueda o el filtro y quedan fuera.")
    }

    private var filterPicker: some View {
        Picker(tr("Mostrar", "Show", "Mostrar"), selection: $filter) {
            Text(tr("Todos (\(all.count))", "All (\(all.count))", "Todos (\(all.count))")).tag(Filter.all)
            if availableFilters.contains(.unused) {
                Text(tr("Sem uso há tempo", "Unused for a while", "Sin usar desde hace tiempo")).tag(Filter.unused)
            }
            if availableFilters.contains(.removed) {
                Text(tr("De apps removidos", "From removed apps", "De apps eliminadas")).tag(Filter.removed)
            }
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .fixedSize()
    }

    @ViewBuilder
    private var emptyState: some View {
        if model.isScanning {
            StatusView(kind: .loading, title: tr("Analisando…", "Scanning…", "Analizando…"),
                       detail: model.progressText.isEmpty ? nil : model.progressText)
        } else if model.neverScanned {
            StatusView(kind: .empty, title: tr("Ainda sem análise", "Not scanned yet", "Aún sin analizar"),
                       detail: tr("Analise o Mac para ver o que esta categoria encontra.",
                                  "Scan this Mac to see what this category finds.",
                                  "Analiza este Mac para ver lo que encuentra esta categoría."),
                       action: (tr("Analisar o Mac", "Scan this Mac", "Analizar este Mac"), { model.scan() }))
        } else if !search.isEmpty {
            StatusView(kind: .empty, title: tr("Nenhum item com “\(search)”.", "No items match “\(search)”.",
                                               "Ningún elemento coincide con “\(search)”."))
        } else {
            StatusView(kind: .empty, title: tr("Nenhum item encontrado nesta categoria.", "No items found in this category.",
                                               "No se encontraron elementos en esta categoría."))
        }
    }

    @ViewBuilder
    private var actionBar: some View {
        if !all.isEmpty {
            HStack(spacing: Space.l) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: Space.xs) {
                        Text(Fmt.bytes(chosenSize))
                            .foregroundStyle(chosen.isEmpty ? Color.secondary : Color.brand)
                        Text(chosen.count == 1
                             ? tr("· 1 selecionado", "· 1 selected", "· 1 seleccionado")
                             : tr("· \(chosen.count) selecionados", "· \(chosen.count) selected",
                                  "· \(chosen.count) seleccionados"))
                    }
                    .font(.headline)
                    .monospacedDigit()
                    Text(barHint)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    confirming = true
                } label: {
                    HStack(spacing: Space.s) {
                        if model.isCleaning {
                            SweepingBroom(size: 16)
                        }
                        Text(model.isCleaning ? tr("Limpando…", "Cleaning…", "Limpiando…")
                                              : Removal.barButton)
                    }
                    .padding(.horizontal, Space.xs)
                }
                .primaryButton()
                .controlSize(.large)
                .disabled(chosen.isEmpty || !model.canClean)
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
}

struct ItemRow: View {
    let item: FoundItem
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: Binding(
                get: { model.isSelected(item) },
                set: { model.setSelected(item, $0) }
            ))
            .toggleStyle(.checkbox)
            .labelsHidden()
            .disabled(item.readOnly)
            .accessibilityLabel(Text(item.name))

            summary
                .togglesOnClick { model.setSelected(item, !model.isSelected(item)) }
                .opacity(item.readOnly ? 0.6 : 1)

            Button {
                model.protect(item)
            } label: {
                Image(systemName: "lock.shield")
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.borderless)
            .help(tr("Nunca apagar", "Never delete", "Nunca borrar"))
            .accessibilityLabel(Text(tr("Nunca apagar \(item.name)", "Never delete \(item.name)",
                                        "Nunca borrar \(item.name)")))
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) { model.revealInFinder(item) }
            Button(tr("Nunca apagar", "Never delete", "Nunca borrar")) { model.protect(item) }
        }
    }

    /// The icon, the name, the path, the tag and the size: a click anywhere here ticks the box too.
    private var summary: some View {
        HStack(spacing: Space.m) {
            FileIcon(path: item.appIcon ?? item.url.path, size: 28)

            VStack(alignment: .leading, spacing: 2) {
                Text(item.name)
                    .font(.body.weight(.medium))
                    .lineLimit(1)
                if let note = item.note {
                    // A place worth a look says why in place of its path.
                    Text(note)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .help(note)
                } else {
                    Text(item.displayPath)
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }

            Spacer(minLength: Space.s)

            Text(item.tag)
                .font(.caption)
                .foregroundStyle(item.tagKind.color)

            Text(Fmt.bytes(item.size))
                .font(.body.weight(.semibold))
                .monospacedDigit()
                .frame(width: 86, alignment: .trailing)
        }
    }
}
