import SwiftUI

/// Files with exactly the same contents, grouped, the groups that waste the most first.
/// Nothing is picked for you: "Select only the copies" picks every copy but the suggested
/// original of each group, and any copy can be kept instead from its context menu.
struct DuplicatesView: View {
    @ObservedObject private var finder = DuplicatesModel.shared
    @State private var confirming = false

    private static let sizes: [Int64] = [1_000_000, 10_000_000, 100_000_000, 1_000_000_000]

    private var showsResults: Bool { finder.phase == .loaded && !finder.groups.isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: ReviewGroup.duplicates.symbol, title: ReviewGroup.duplicates.title,
                       detail: tr("Arquivos iguais em mais de um lugar. Nada vem marcado: você escolhe o que sai.",
                                  "Identical files in more than one place. Nothing is picked for you: you choose what goes.",
                                  "Archivos iguales en más de un lugar. Nada viene marcado: tú eliges qué se va.")) {
                VStack(alignment: .leading, spacing: Space.m) {
                    searchControls
                    if showsResults {
                        summaryControls
                    }
                }
            }
            Divider()
            if !showsResults || finder.phase == .loading {
                ToolState(phase: finder.phase, progress: finder.progressText,
                          idleText: tr("Escolha onde procurar e o tamanho mínimo, depois busque. Comparar arquivos pode levar alguns minutos.",
                                       "Pick where to look and the minimum size, then search. Comparing files can take a few minutes.",
                                       "Elige dónde buscar y el tamaño mínimo, luego busca. Comparar archivos puede tardar unos minutos."),
                          emptyText: tr("Nenhum arquivo repetido desse tamanho.", "No repeated files that large.",
                                        "Ningún archivo repetido de ese tamaño."),
                          retry: finder.load, cancel: finder.cancel)
            } else {
                List {
                    ForEach(finder.groups) { group in
                        Section {
                            ForEach(group.files) { file in
                                DuplicateRow(file: file,
                                             isOn: finder.isSelected(file),
                                             canToggle: finder.canSelect(file, in: group),
                                             toggle: { finder.toggle(file, in: group) },
                                             keepOnly: { finder.keepOnly(file, in: group) })
                            }
                        } header: {
                            GroupHeader(group: group) { finder.selectCopies(in: group) }
                        }
                    }
                    if finder.truncated {
                        Text(tr("Mostrando os \(finder.groups.count) grupos que mais ocupam.",
                                "Showing the \(finder.groups.count) groups that take the most space.",
                                "Mostrando los \(finder.groups.count) grupos que más ocupan."))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                .listStyle(.inset)
                .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 76) }
            }
        }
        .overlay(alignment: .bottom) {
            if showsResults {
                SelectionBar(summary: selectionSummary, actionTitle: Removal.barButton,
                             destructive: Removal.isPermanent, busy: finder.removing,
                             disabled: finder.selected.isEmpty) {
                    confirming = true
                }
            }
        }
        .navigationTitle(ReviewGroup.duplicates.title)
        .confirmationDialog(Removal.confirmTitle(count: finder.selected.count, noun: .copies),
                            isPresented: $confirming, titleVisibility: .visible) {
            Button(Removal.confirmButton(size: finder.selectedSize), role: Removal.confirmRole) {
                finder.removeSelected()
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(Removal.confirmMessage + " " + tr("Uma cópia de cada grupo sempre fica.", "One copy of each group always stays.",
                                                   "Una copia de cada grupo siempre se queda."))
        }
    }

    private var searchControls: some View {
        HStack(spacing: Space.m) {
            DiskPicker(choice: $finder.place)
            Picker(tr("Tamanho mínimo", "Minimum size", "Tamaño mínimo"), selection: $finder.minSize) {
                ForEach(Self.sizes, id: \.self) { size in
                    Text(tr("A partir de \(Fmt.bytes(size))", "At least \(Fmt.bytes(size))",
                            "Desde \(Fmt.bytes(size))")).tag(size)
                }
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
            Spacer(minLength: 0)
            Button {
                finder.load()
            } label: {
                Label(finder.phase == .loaded ? tr("Buscar de novo", "Search again", "Buscar de nuevo")
                                              : tr("Buscar", "Search", "Buscar"),
                      systemImage: "magnifyingglass")
            }
            .primaryButton()
            .disabled(finder.phase == .loading || finder.removing)
        }
    }

    private var summaryControls: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            HStack(spacing: Space.m) {
                Text(tr("\(Fmt.bytes(finder.wastedBytes)) em cópias extras",
                        "\(Fmt.bytes(finder.wastedBytes)) in extra copies",
                        "\(Fmt.bytes(finder.wastedBytes)) en copias extra"))
                    .font(.callout.weight(.medium))
                    .monospacedDigit()
                Spacer(minLength: 0)
                // Always shown, so the buttons don't move when the first copy is picked.
                Button(tr("Limpar seleção", "Clear selection", "Borrar selección")) { finder.clearSelection() }
                    .secondaryButton()
                    .disabled(finder.selected.isEmpty || finder.removing)
                Button(tr("Selecionar só as cópias", "Select only the copies", "Seleccionar solo las copias")) {
                    finder.selectAllCopies()
                }
                .secondaryButton()
                .disabled(finder.removing)
                .help(DuplicateWords.keepRule)
            }
            Text(DuplicateWords.keepRule)
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(2)
            if finder.clonedBytes > 0 {
                Text(tr("Mais \(Fmt.bytes(finder.clonedBytes)) em clones do APFS, como os do Duplicar do Finder, ficam de fora: dividem o espaço com o original, então apagar não libera quase nada.",
                        "Another \(Fmt.bytes(finder.clonedBytes)) in APFS clones, like those Finder’s Duplicate makes, is left out: they share space with the original, so removing them frees next to nothing.",
                        "Otros \(Fmt.bytes(finder.clonedBytes)) en clones de APFS, como los de Duplicar del Finder, quedan fuera: comparten espacio con el original, así que borrarlos casi no libera nada."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var selectionSummary: String {
        let size = Fmt.bytes(finder.selectedSize)
        let count = finder.selected.count
        return count == 1
            ? tr("1 cópia · \(size)", "1 copy · \(size)", "1 copia · \(size)")
            : tr("\(count) cópias · \(size)", "\(count) copies · \(size)", "\(count) copias · \(size)")
    }
}

/// A group's name, how many copies it has and what the extra ones take.
private struct GroupHeader: View {
    let group: Engine.DuplicateGroup
    let selectCopies: () -> Void

    var body: some View {
        HStack(spacing: Space.s) {
            if let first = group.files.first {
                FileIcon(path: first.path, size: 18)
                Text(first.name)
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Text(tr("\(group.files.count) cópias de \(Fmt.bytes(group.size))",
                    "\(group.files.count) copies of \(Fmt.bytes(group.size))",
                    "\(group.files.count) copias de \(Fmt.bytes(group.size))"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
            Spacer(minLength: Space.s)
            Text(tr("\(Fmt.bytes(group.wasted)) sobrando", "\(Fmt.bytes(group.wasted)) extra",
                    "\(Fmt.bytes(group.wasted)) de sobra"))
                .font(.caption.weight(.medium))
                .monospacedDigit()
            Button(tr("Só as cópias", "Only the copies", "Solo las copias"), action: selectCopies)
                .buttonStyle(.borderless)
                .font(.caption)
                .help(DuplicateWords.keepRule)
        }
        .padding(.vertical, 2)
    }
}

private struct DuplicateRow: View {
    let file: Engine.DuplicateFile
    let isOn: Bool
    let canToggle: Bool
    let toggle: () -> Void
    let keepOnly: () -> Void
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: Binding(get: { isOn }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!canToggle)
                .help(canToggle ? "" : hint)
                .accessibilityLabel(Text(Fmt.tildePath(file.path)))
            summary
                .togglesOnClick(toggle)
            Button {
                model.revealInFinder(URL(fileURLWithPath: file.path))
            } label: {
                Image(systemName: "magnifyingglass")
            }
            .buttonStyle(.borderless)
            .help(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder"))
            .accessibilityLabel(Text(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")))
        }
        .padding(.vertical, 2)
        .contextMenu {
            Button(tr("Manter só esta", "Keep only this one", "Conservar solo esta"), action: keepOnly)
            Divider()
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: file.path))
            }
        }
    }

    /// The path, the date and the marks: a click anywhere here ticks the box too.
    private var summary: some View {
        HStack(spacing: Space.m) {
            VStack(alignment: .leading, spacing: 2) {
                Text(Fmt.tildePath(file.path))
                    .font(.callout.monospaced())
                    .lineLimit(1)
                    .truncationMode(.middle)
                if let day = ToolDate.short(file.modified) {
                    Text(tr("Alterado em \(day)", "Changed on \(day)", "Modificado el \(day)"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: Space.s)
            if file.keep {
                StateBadge(text: tr("Original sugerida", "Suggested original", "Original sugerido"), tint: .green)
                    .help(DuplicateWords.keepRule)
            }
            if file.protected {
                Image(systemName: "lock.fill")
                    .foregroundStyle(.secondary)
                    .help(tr("Na lista Nunca apagar", "On the Never delete list", "En la lista Nunca borrar"))
                    .accessibilityLabel(Text(tr("Protegido", "Protected", "Protegido")))
            }
        }
    }

    private var hint: String {
        file.protected
            ? tr("Na lista Nunca apagar", "On the Never delete list", "En la lista Nunca borrar")
            : tr("Uma cópia de cada grupo sempre fica.", "One copy of each group always stays.",
                 "Una copia de cada grupo siempre se queda.")
    }
}

/// Words shared by the page and its rows.
private enum DuplicateWords {
    /// Which copy stays when only the copies are picked, in the order the engine decides it.
    static var keepRule: String {
        tr("Em cada grupo fica a original sugerida: a que está fora de Downloads e, entre essas, a mais antiga. Para manter outra, clique nela com o botão direito.",
           "Each group keeps its suggested original: the copy outside Downloads and, among those, the oldest. To keep another one, right-click it.",
           "En cada grupo se queda el original sugerido: el que está fuera de Descargas y, entre esos, el más antiguo. Para conservar otra copia, haz clic derecho en ella.")
    }
}
