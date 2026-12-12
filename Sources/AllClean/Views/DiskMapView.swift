import SwiftUI

/// Where the space goes, as tiles sized by what they hold. Click a folder to go in,
/// use the path above to come back, and pick items in the side list to clean them.
struct DiskMapView: View {
    @ObservedObject private var map = DiskMapModel.shared
    @State private var hovered: String?
    @State private var confirming = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: Tool.diskMap.symbol, title: Tool.diskMap.title,
                       detail: tr("Veja o que ocupa mais espaço. Clique numa pasta para entrar nela.",
                                  "See what takes the most space. Click a folder to go into it.",
                                  "Mira qué ocupa más espacio. Haz clic en una carpeta para entrar.")) {
                HStack(spacing: Space.m) {
                    DiskPicker(choice: $map.place)
                    Spacer(minLength: 0)
                    Button {
                        map.load()
                    } label: {
                        Label(map.phase == .loaded ? tr("Mapear de novo", "Map again", "Mapear de nuevo")
                                                   : tr("Mapear", "Map", "Mapear"),
                              systemImage: "square.split.2x2")
                    }
                    .primaryButton()
                    .disabled(map.phase == .loading || map.removing)
                }
            }
            Divider()
            if map.phase == .loading || map.root == nil {
                ToolState(phase: map.phase, progress: map.progressText,
                          idleText: tr("Escolha um lugar e clique em Mapear. Medir tudo pode levar um minutinho.",
                                       "Pick a place and click Map. Measuring everything can take a minute.",
                                       "Elige un lugar y haz clic en Mapear. Medirlo todo puede tardar un minuto."),
                          emptyText: tr("Não deu para mapear esse lugar.", "That place couldn't be mapped.",
                                        "No se pudo mapear ese lugar."),
                          retry: map.load, cancel: map.cancel)
            } else if let current = map.current {
                content(current)
            }
        }
        .overlay(alignment: .bottom) {
            if !map.selection.isEmpty {
                SelectionBar(summary: selectionSummary, actionTitle: Removal.barButton,
                             destructive: Removal.isPermanent, busy: map.removing, disabled: false) {
                    confirming = true
                }
            }
        }
        .navigationTitle(Tool.diskMap.title)
        .confirmationDialog(Removal.confirmTitle(count: map.selection.count, noun: .items),
                            isPresented: $confirming, titleVisibility: .visible) {
            Button(Removal.confirmButton(size: map.selectedSize), role: Removal.confirmRole) {
                map.removeSelected()
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(Removal.confirmMessage)
        }
    }

    private func content(_ current: Engine.DiskNode) -> some View {
        VStack(alignment: .leading, spacing: Space.m) {
            DiskMapBreadcrumb(nodes: map.breadcrumb, skippedFolders: map.skippedFolders,
                              goUp: map.goUp, show: map.showLevel)
            HStack(alignment: .top, spacing: Space.l) {
                VStack(alignment: .leading, spacing: Space.s) {
                    if current.children.isEmpty {
                        StatusView(kind: .empty, title: tr("Nada mais para mostrar aqui.", "Nothing more to show here.",
                                                           "Nada más que mostrar aquí."))
                            .panel()
                    } else {
                        TreemapView(node: current, hovered: $hovered) { node in
                            map.open(node)
                            hovered = nil
                        }
                    }
                    HoverLine(node: hoveredNode(in: current), folder: current)
                }
                .frame(minWidth: 240, maxWidth: .infinity, maxHeight: .infinity)
                // Both sides give way down to 240 points, so the page fits next to the widest
                // sidebar at the window's smallest size instead of pushing the sidebar.
                DiskItemList(folder: current, hovered: $hovered)
                    .frame(minWidth: 240, maxWidth: 320)
                    .frame(maxHeight: .infinity)
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.top, Space.l)
        .padding(.bottom, map.selection.isEmpty ? Space.xl : 88)
    }

    private func hoveredNode(in folder: Engine.DiskNode) -> Engine.DiskNode? {
        guard let hovered else { return nil }
        return folder.children.first { $0.id == hovered }
    }

    private var selectionSummary: String {
        let size = Fmt.bytes(map.selectedSize)
        let count = map.selection.count
        return count == 1
            ? tr("1 selecionado · \(size)", "1 selected · \(size)", "1 seleccionado · \(size)")
            : tr("\(count) selecionados · \(size)", "\(count) selected · \(size)", "\(count) seleccionados · \(size)")
    }
}

/// The path from the root to the folder being looked at, each step a button back.
private struct DiskMapBreadcrumb: View {
    let nodes: [Engine.DiskNode]
    let skippedFolders: Int64
    let goUp: () -> Void
    let show: (Int) -> Void

    var body: some View {
        HStack(spacing: Space.s) {
            Button(action: goUp) {
                Image(systemName: "chevron.left")
            }
            .buttonStyle(.bordered)
            .disabled(nodes.count <= 1)
            .keyboardShortcut(.upArrow, modifiers: .command)
            .help(tr("Voltar (⌘↑)", "Back (⌘↑)", "Atrás (⌘↑)"))
            .accessibilityLabel(Text(tr("Voltar", "Back", "Atrás")))
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: Space.xs) {
                    ForEach(Array(nodes.enumerated()), id: \.offset) { depth, node in
                        if depth > 0 {
                            Image(systemName: "chevron.right")
                                .font(.caption)
                                .foregroundStyle(.tertiary)
                                .accessibilityHidden(true)
                        }
                        Button {
                            show(depth)
                        } label: {
                            Text(depth == 0 ? rootTitle(node) : node.name)
                                .font(.callout.weight(depth == nodes.count - 1 ? .semibold : .regular))
                                .lineLimit(1)
                        }
                        .buttonStyle(.plain)
                        .foregroundStyle(depth == nodes.count - 1 ? Color.primary : Color.secondary)
                    }
                }
            }
            Spacer(minLength: Space.s)
            if let last = nodes.last {
                Text(Fmt.bytes(last.size))
                    .font(.callout.weight(.semibold))
                    .monospacedDigit()
            }
            if skippedFolders > 0 {
                Image(systemName: "exclamationmark.circle")
                    .foregroundStyle(.secondary)
                    .help(tr("\(skippedFolders) pastas não puderam ser lidas e ficaram de fora.",
                             "\(skippedFolders) folders couldn't be read and were left out.",
                             "\(skippedFolders) carpetas no se pudieron leer y quedaron fuera."))
            }
        }
    }

    private func rootTitle(_ node: Engine.DiskNode) -> String {
        node.path == FileManager.default.homeDirectoryForCurrentUser.path
            ? tr("Pasta pessoal", "Home folder", "Carpeta personal")
            : node.name
    }
}

/// One line under the map about the tile under the pointer, or the folder itself.
private struct HoverLine: View {
    let node: Engine.DiskNode?
    let folder: Engine.DiskNode

    var body: some View {
        HStack(spacing: Space.s) {
            if let node {
                Text(node.name)
                    .font(.callout.weight(.medium))
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text(details(node))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            } else {
                Text(tr("Passe o mouse num bloco para ver o que é.", "Hover over a block to see what it is.",
                        "Pasa el ratón por un bloque para ver qué es."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
        }
        .frame(height: 20)
    }

    private func details(_ node: Engine.DiskNode) -> String {
        let share = folder.size > 0 ? Double(node.size) / Double(folder.size) : 0
        var parts = [Fmt.bytes(node.size), ShareText.percent(share)]
        if let count = node.otherCount {
            parts.append(tr("\(count) itens pequenos", "\(count) small items", "\(count) elementos pequeños"))
        } else if node.canOpen {
            parts.append(tr("clique para abrir", "click to open", "haz clic para abrir"))
        }
        if node.protected {
            parts.append(tr("protegido", "protected", "protegido"))
        }
        return parts.joined(separator: " · ")
    }
}

/// The folder's items, largest first, with a box to pick each one for cleaning.
private struct DiskItemList: View {
    let folder: Engine.DiskNode
    @Binding var hovered: String?
    @ObservedObject private var map = DiskMapModel.shared
    @EnvironmentObject private var model: AppModel

    var body: some View {
        List(folder.children) { node in
            DiskItemRow(node: node, scale: folder.children.first?.size ?? 0,
                        isSelected: map.isSelected(node), isHovered: hovered == node.id,
                        toggle: { map.toggle(node) },
                        open: { map.open(node) },
                        reveal: { model.revealInFinder(URL(fileURLWithPath: node.path)) })
                .onHover { inside in
                    if inside {
                        hovered = node.id
                    } else if hovered == node.id {
                        hovered = nil
                    }
                }
        }
        .listStyle(.inset)
        .panel()
    }
}

private struct DiskItemRow: View {
    let node: Engine.DiskNode
    let scale: Int64
    let isSelected: Bool
    let isHovered: Bool
    let toggle: () -> Void
    let open: () -> Void
    let reveal: () -> Void

    var body: some View {
        HStack(spacing: Space.s) {
            Toggle("", isOn: Binding(get: { isSelected }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!node.isRemovable)
                .accessibilityLabel(Text(node.name))
            if node.isOther {
                Image(systemName: "ellipsis.circle")
                    .font(.system(size: 18))
                    .foregroundStyle(.secondary)
                    .frame(width: 22, height: 22)
            } else {
                FileIcon(path: node.path, size: 22)
            }
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: Space.xs) {
                    Text(node.name)
                        .font(.callout.weight(.medium))
                        .lineLimit(1)
                        .truncationMode(.middle)
                    if node.protected {
                        Image(systemName: "lock.fill")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .help(tr("Protegido, não sai daqui", "Protected, it stays", "Protegido, se queda"))
                    }
                }
                ShareBar(value: node.size, scale: scale)
            }
            Text(Fmt.bytes(node.size))
                .font(.callout)
                .monospacedDigit()
                .frame(width: 68, alignment: .trailing)
            Button(action: open) {
                Image(systemName: "chevron.right")
            }
            .buttonStyle(.borderless)
            .opacity(node.canOpen ? 1 : 0)
            .disabled(!node.canOpen)
            .help(tr("Abrir", "Open", "Abrir"))
            .accessibilityLabel(Text(tr("Abrir \(node.name)", "Open \(node.name)", "Abrir \(node.name)")))
        }
        .padding(.vertical, 2)
        .listRowBackground(isHovered ? Color.brand.opacity(0.08) : Color.clear)
        .contextMenu {
            if node.canOpen {
                Button(tr("Abrir", "Open", "Abrir"), action: open)
            }
            if !node.isOther {
                Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder"), action: reveal)
            }
        }
    }
}
