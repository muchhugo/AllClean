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
            chips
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
        .searchable(text: $search, placement: .toolbar, prompt: tr("Buscar", "Search", "Buscar"))
        .navigationTitle(category.title)
        .confirmationDialog(
            tr("Mover \(chosen.count) itens à Lixeira?", "Move \(chosen.count) items to the Trash?",
               "¿Mover \(chosen.count) elementos a la Papelera?"),
            isPresented: $confirming,
            titleVisibility: .visible
        ) {
            Button(tr("Mover \(Fmt.bytes(chosenSize)) à Lixeira", "Move \(Fmt.bytes(chosenSize)) to the Trash",
                      "Mover \(Fmt.bytes(chosenSize)) a la Papelera"),
                   role: .destructive) {
                model.moveToTrash(chosen)
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(tr("Os itens selecionados serão movidos à Lixeira. Você pode restaurá-los pelo Finder. O espaço em disco será liberado quando a Lixeira for esvaziada.",
                    "The selected items will be moved to the Trash. You can restore them from the Finder. The disk space is freed when the Trash is emptied.",
                    "Los elementos seleccionados se moverán a la Papelera. Puedes restaurarlos desde el Finder. El espacio en disco se libera cuando se vacía la Papelera."))
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 4) {
                Label {
                    Text(category.title)
                } icon: {
                    Image(systemName: category.symbol).foregroundStyle(Color.brand)
                }
                .font(.title2.weight(.semibold))
                Text(category.subtitle)
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            if !visible.isEmpty {
                let allOn = visible.allSatisfy { model.isSelected($0) }
                Button(allOn ? tr("Desmarcar todos", "Deselect all", "Desmarcar todo")
                             : tr("Marcar todos", "Select all", "Marcar todo")) {
                    for item in visible { model.setSelected(item, !allOn) }
                }
                .secondaryButton()
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.top, Space.xl)
        .padding(.bottom, Space.m)
    }

    private var chips: some View {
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
        .padding(.horizontal, Space.xl)
        .padding(.bottom, Space.s)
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
            HStack(spacing: 16) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: Space.xs) {
                        Text(Fmt.bytes(chosenSize))
                            .foregroundStyle(chosen.isEmpty ? Color.secondary : Color.brand)
                        Text(tr("· \(chosen.count) selecionados", "· \(chosen.count) selected",
                                "· \(chosen.count) seleccionados"))
                    }
                    .font(.headline)
                    .monospacedDigit()
                    Text(tr("Vai para a Lixeira. Dá para restaurar pelo Finder.",
                            "Goes to the Trash. You can restore it from the Finder.",
                            "Va a la Papelera. Puedes restaurarlo desde el Finder."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    confirming = true
                } label: {
                    Text(tr("Mover à Lixeira…", "Move to Trash…", "Mover a la Papelera…"))
                        .padding(.horizontal, Space.xs)
                }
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
}

struct ItemRow: View {
    let item: FoundItem
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 12) {
            Toggle("", isOn: Binding(
                get: { model.isSelected(item) },
                set: { model.setSelected(item, $0) }
            ))
            .toggleStyle(.checkbox)
            .labelsHidden()
            .accessibilityLabel(Text(item.name))

            Image(nsImage: NSWorkspace.shared.icon(forFile: item.url.path))
                .resizable()
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)

            VStack(alignment: .leading, spacing: 2) {
                Text(item.name)
                    .font(.body.weight(.medium))
                    .lineLimit(1)
                Text(item.displayPath)
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }

            Spacer(minLength: 8)

            Text(item.tag)
                .font(.caption)
                .foregroundStyle(item.tagKind.color)

            Text(Fmt.bytes(item.size))
                .font(.body.weight(.semibold))
                .monospacedDigit()
                .frame(width: 86, alignment: .trailing)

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
}
