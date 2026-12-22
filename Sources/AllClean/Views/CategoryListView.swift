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

    private var visible: [FoundItem] {
        all.filter { item in
            switch filter {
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

    private var chosen: [FoundItem] { all.filter { model.isSelected($0) } }
    private var chosenSize: Int64 { chosen.reduce(0) { $0 + $1.size } }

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
        .confirmationDialog(
            Removal.confirmTitle(count: chosen.count, noun: .items),
            isPresented: $confirming,
            titleVisibility: .visible
        ) {
            Button(Removal.confirmButton(size: chosenSize), role: Removal.confirmRole) {
                model.moveToTrash(chosen)
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(Removal.isPermanent
                 ? tr("Os itens selecionados serão apagados agora, sem passar pela Lixeira. Não dá para desfazer.",
                      "The selected items will be deleted now, skipping the Trash. This can't be undone.",
                      "Los elementos seleccionados se borrarán ahora, sin pasar por la Papelera. No se puede deshacer.")
                 : tr("Os itens selecionados serão movidos à Lixeira. Você pode restaurá-los pelo Finder. O espaço em disco será liberado quando a Lixeira for esvaziada.",
                      "The selected items will be moved to the Trash. You can restore them from the Finder. The disk space is freed when the Trash is emptied.",
                      "Los elementos seleccionados se moverán a la Papelera. Puedes restaurarlos desde el Finder. El espacio en disco se libera cuando se vacía la Papelera."))
        }
    }

    private var header: some View {
        PageHeader(symbol: category.symbol, tint: category.tint, title: category.title, detail: category.subtitle) {
            HStack(spacing: Space.m) {
                InlineSearch(text: $search, prompt: tr("Buscar", "Search", "Buscar"))
                if all.contains(where: { $0.tagKind == .old || $0.tagKind == .gone }) {
                    filterPicker
                }
                Spacer(minLength: 0)
                if !visible.isEmpty {
                    let allOn = visible.allSatisfy { model.isSelected($0) }
                    Button(allOn ? tr("Desmarcar todos", "Deselect all", "Desmarcar todo")
                                 : tr("Marcar todos", "Select all", "Marcar todo")) {
                        for item in visible { model.setSelected(item, !allOn) }
                    }
                    .secondaryButton()
                }
            }
        }
    }

    private var filterPicker: some View {
        Picker(tr("Mostrar", "Show", "Mostrar"), selection: $filter) {
            Text(tr("Todos (\(all.count))", "All (\(all.count))", "Todos (\(all.count))")).tag(Filter.all)
            if all.contains(where: { $0.tagKind == .old }) {
                Text(tr("Sem uso há tempo", "Unused for a while", "Sin usar desde hace tiempo")).tag(Filter.unused)
            }
            if all.contains(where: { $0.tagKind == .gone }) {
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
                        Text(tr("· \(chosen.count) selecionados", "· \(chosen.count) selected",
                                "· \(chosen.count) seleccionados"))
                    }
                    .font(.headline)
                    .monospacedDigit()
                    Text(model.isScanning
                         ? tr("Dá para limpar quando a análise terminar.", "You can clean once the scan finishes.",
                              "Podrás limpiar cuando termine el análisis.")
                         : Removal.hint)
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
            .accessibilityLabel(Text(item.name))

            summary
                .togglesOnClick { model.setSelected(item, !model.isSelected(item)) }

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
