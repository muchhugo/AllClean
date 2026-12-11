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
        .searchable(text: $search, placement: .toolbar, prompt: tr("Buscar", "Search"))
        .navigationTitle(category.title)
        .confirmationDialog(
            tr("Mover \(chosen.count) itens (\(Fmt.bytes(chosenSize))) para a Lixeira?",
               "Move \(chosen.count) items (\(Fmt.bytes(chosenSize))) to the Trash?"),
            isPresented: $confirming,
            titleVisibility: .visible
        ) {
            Button(tr("Mover para a Lixeira", "Move to Trash"), role: .destructive) {
                model.moveToTrash(chosen)
            }
            Button(tr("Cancelar", "Cancel"), role: .cancel) {}
        } message: {
            Text(tr("Você pode recuperar tudo na Lixeira enquanto não esvaziar.",
                    "You can get everything back from the Trash until you empty it."))
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 4) {
                Text(category.title)
                    .font(.system(size: 26, weight: .bold))
                Text(category.subtitle)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            if !visible.isEmpty {
                let allOn = visible.allSatisfy { model.isSelected($0) }
                Button(allOn ? tr("Desmarcar todos", "Deselect all") : tr("Marcar todos", "Select all")) {
                    for item in visible { model.setSelected(item, !allOn) }
                }
                .secondaryButton()
            }
        }
        .padding(.horizontal, 28)
        .padding(.top, 22)
        .padding(.bottom, 12)
    }

    private var chips: some View {
        HStack(spacing: 8) {
            chip(.all, tr("Todos · \(all.count)", "All · \(all.count)"))
            if all.contains(where: { $0.tagKind == .old }) {
                chip(.unused, tr("Sem uso há tempo", "Unused for a while"))
            }
            if all.contains(where: { $0.tagKind == .gone }) {
                chip(.removed, tr("De apps removidos", "From removed apps"))
            }
        }
        .padding(.horizontal, 28)
        .padding(.bottom, 8)
    }

    @ViewBuilder
    private func chip(_ value: Filter, _ title: String) -> some View {
        if filter == value {
            Button(title) { filter = value }
                .primaryButton()
                .controlSize(.small)
        } else {
            Button(title) { filter = value }
                .secondaryButton()
                .controlSize(.small)
        }
    }

    private var emptyState: some View {
        VStack(spacing: 10) {
            Spacer()
            if model.isScanning {
                ProgressView()
                Text(tr("Procurando…", "Looking…")).foregroundStyle(.secondary)
            } else {
                Image(systemName: "checkmark.seal")
                    .font(.system(size: 40))
                    .foregroundStyle(Color.brandDeep)
                Text(tr("Nada aqui. Tudo limpo.", "Nothing here. All clean."))
                    .font(.headline)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder
    private var actionBar: some View {
        if !all.isEmpty {
            HStack(spacing: 16) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(tr("\(chosen.count) selecionados · \(Fmt.bytes(chosenSize))",
                            "\(chosen.count) selected · \(Fmt.bytes(chosenSize))"))
                        .font(.headline)
                        .monospacedDigit()
                    Text(tr("Tudo vai para a Lixeira. Dá para desfazer.",
                            "Everything goes to the Trash. You can undo it."))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    confirming = true
                } label: {
                    Text(tr("Mover para a Lixeira", "Move to Trash")).padding(.horizontal, 8)
                }
                .primaryButton()
                .controlSize(.large)
                .disabled(chosen.isEmpty)
            }
            .padding(.leading, 22)
            .padding(.trailing, 10)
            .padding(.vertical, 10)
            .glassCapsule()
            .padding(.horizontal, 22)
            .padding(.bottom, 18)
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
                .frame(width: 30, height: 30)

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
                .padding(.horizontal, 8)
                .padding(.vertical, 3)
                .foregroundStyle(item.tagKind.color)
                .background(item.tagKind.color.opacity(0.14), in: Capsule())

            Text(Fmt.bytes(item.size))
                .font(.body.weight(.semibold))
                .monospacedDigit()
                .frame(width: 86, alignment: .trailing)

            Button {
                model.protect(item)
            } label: {
                Image(systemName: "checkmark.shield")
            }
            .buttonStyle(.borderless)
            .help(tr("Nunca apagar", "Never delete"))
            .accessibilityLabel(Text(tr("Nunca apagar \(item.name)", "Never delete \(item.name)")))
        }
        .padding(.vertical, 4)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder")) { model.revealInFinder(item) }
            Button(tr("Nunca apagar", "Never delete")) { model.protect(item) }
        }
    }
}
