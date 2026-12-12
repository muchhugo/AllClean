import SwiftUI

/// The Trash of the home folder and of each other disk, with their sizes.
/// Emptying one deletes what is in it for good, so it asks first in plain words.
struct TrashesView: View {
    @ObservedObject private var trashes = TrashesModel.shared
    @State private var confirming = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: Tool.trashes.symbol, title: Tool.trashes.title,
                       detail: tr("Cada disco tem a sua lixeira. Esvaziar apaga o que está nela para sempre.",
                                  "Each disk has its own Trash. Emptying one deletes what's in it for good.",
                                  "Cada disco tiene su papelera. Vaciarla borra lo que contiene para siempre.")) {
                HStack(spacing: Space.m) {
                    if trashes.phase == .loaded {
                        Text(totalText)
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .monospacedDigit()
                    }
                    Spacer(minLength: 0)
                    Button(tr("Atualizar", "Refresh", "Actualizar")) { trashes.load() }
                        .secondaryButton()
                        .disabled(trashes.phase == .loading || trashes.emptying)
                }
            }
            Divider()
            if showsBins {
                if trashes.needsFullDiskAccess {
                    FullDiskAccessNotice(text: tr("Sem Acesso Total ao Disco, o AllClean não consegue ler algumas lixeiras.",
                                                  "Without Full Disk Access, AllClean can't read some Trash bins.",
                                                  "Sin acceso total al disco, AllClean no puede leer algunas papeleras."))
                        .padding(.horizontal, Space.xl)
                        .padding(.vertical, Space.m)
                }
                List(trashes.bins) { bin in
                    TrashBinRow(bin: bin, isOn: trashes.selected.contains(bin.id),
                                canToggle: trashes.canSelect(bin), failure: trashes.failures[bin.id]) {
                        trashes.toggle(bin)
                    }
                }
                .listStyle(.inset)
                .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 76) }
            } else {
                // The page reads the bins as soon as it opens, so "not read yet" shows as loading.
                ToolState(phase: trashes.phase == .idle ? .loading : trashes.phase, progress: "",
                          idleText: tr("Lendo as lixeiras…", "Reading the Trash bins…", "Leyendo las papeleras…"),
                          emptyText: tr("Nenhuma lixeira encontrada.", "No Trash bins found.",
                                        "No se encontró ninguna papelera."),
                          retry: { trashes.load() })
            }
        }
        // Fills the detail column in every state, like the other tool pages, so the split view
        // never has to resize its columns around this page.
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .overlay(alignment: .bottom) {
            if showsBins {
                SelectionBar(summary: selectionSummary, actionTitle: tr("Esvaziar…", "Empty…", "Vaciar…"),
                             destructive: true, busy: trashes.emptying, disabled: trashes.selected.isEmpty) {
                    confirming = true
                }
            }
        }
        .navigationTitle(Tool.trashes.title)
        .task { if trashes.phase == .idle { trashes.load() } }
        .confirmationDialog(confirmTitle, isPresented: $confirming, titleVisibility: .visible) {
            Button(tr("Apagar \(Fmt.bytes(trashes.selectedSize)) para sempre",
                      "Delete \(Fmt.bytes(trashes.selectedSize)) for good",
                      "Borrar \(Fmt.bytes(trashes.selectedSize)) para siempre"),
                   role: .destructive) {
                trashes.emptySelected()
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(confirmMessage)
        }
    }

    private var showsBins: Bool { trashes.phase == .loaded && !trashes.bins.isEmpty }

    private var confirmMessage: String {
        trashes.selected.count == 1
            ? tr("Tudo o que está nela some de vez. Não dá para desfazer nem restaurar pelo Finder.",
                 "Everything in it is gone for good. It can't be undone or restored from the Finder.",
                 "Todo lo que contiene desaparece para siempre. No se puede deshacer ni restaurar desde el Finder.")
            : tr("Tudo o que está nelas some de vez. Não dá para desfazer nem restaurar pelo Finder.",
                 "Everything in them is gone for good. It can't be undone or restored from the Finder.",
                 "Todo lo que contienen desaparece para siempre. No se puede deshacer ni restaurar desde el Finder.")
    }

    private var confirmTitle: String {
        let count = trashes.selected.count
        return count == 1
            ? tr("Esvaziar 1 lixeira para sempre?", "Empty 1 Trash for good?", "¿Vaciar 1 papelera para siempre?")
            : tr("Esvaziar \(count) lixeiras para sempre?", "Empty \(count) Trash bins for good?",
                 "¿Vaciar \(count) papeleras para siempre?")
    }

    private var totalText: String {
        let total = Fmt.bytes(trashes.bins.reduce(Int64(0)) { $0 + $1.size })
        return tr("\(total) nas lixeiras", "\(total) in the Trash bins", "\(total) en las papeleras")
    }

    private var selectionSummary: String {
        let size = Fmt.bytes(trashes.selectedSize)
        let count = trashes.selected.count
        return count == 1
            ? tr("1 lixeira · \(size)", "1 Trash · \(size)", "1 papelera · \(size)")
            : tr("\(count) lixeiras · \(size)", "\(count) Trash bins · \(size)", "\(count) papeleras · \(size)")
    }
}

private struct TrashBinRow: View {
    let bin: Engine.TrashBin
    let isOn: Bool
    let canToggle: Bool
    let failure: String?
    let toggle: () -> Void
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: Binding(get: { isOn }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!canToggle && !isOn)
                .accessibilityLabel(Text(bin.name))
            summary
                .togglesOnClick(toggle)
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                model.revealInFinder(URL(fileURLWithPath: bin.path))
            }
        }
    }

    /// The icon, the words and the size: a click anywhere here ticks the box too.
    private var summary: some View {
        HStack(spacing: Space.m) {
            Image(systemName: bin.kind == "home" ? "trash" : "externaldrive")
                .font(.system(size: 20))
                .foregroundStyle(Color.brand)
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(bin.name).font(.body.weight(.medium)).lineLimit(1)
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                if let failure {
                    Text(failure)
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .lineLimit(2)
                }
            }
            Spacer(minLength: Space.s)
            if bin.needsFullDiskAccess {
                Image(systemName: "lock")
                    .foregroundStyle(.secondary)
                    .help(tr("Precisa de Acesso Total ao Disco", "Needs Full Disk Access", "Necesita acceso total al disco"))
                    .accessibilityLabel(Text(tr("Sem acesso", "No access", "Sin acceso")))
            } else {
                Text(Fmt.bytes(bin.size))
                    .font(.body.weight(.semibold))
                    .monospacedDigit()
            }
        }
    }

    private var detail: String {
        let items = bin.items == 1 ? tr("1 item", "1 item", "1 elemento")
                                   : tr("\(bin.items) itens", "\(bin.items) items", "\(bin.items) elementos")
        if bin.needsFullDiskAccess {
            return Fmt.tildePath(bin.path)
        }
        return bin.items == 0 ? tr("Vazia", "Empty", "Vacía") + " · " + Fmt.tildePath(bin.path)
                              : items + " · " + Fmt.tildePath(bin.path)
    }
}
