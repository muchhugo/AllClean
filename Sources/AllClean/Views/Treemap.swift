import SwiftUI

/// Squarified treemap layout (Bruls, Huizing and van Wijk): splits a rectangle into one tile
/// per value, each tile's area in proportion to its value, keeping tiles close to squares.
enum TreemapLayout {
    /// One rectangle per value, in the same order. Values should be sorted, largest first;
    /// zero or negative values get an empty rectangle.
    static func rects(for values: [Double], in bounds: CGRect) -> [CGRect] {
        var result = [CGRect](repeating: .zero, count: values.count)
        let indices = values.indices.filter { values[$0] > 0 }
        let total = indices.reduce(0.0) { $0 + values[$1] }
        guard total > 0, bounds.width > 0, bounds.height > 0 else { return result }

        let scale = Double(bounds.width * bounds.height) / total
        var areas = [Double](repeating: 0, count: values.count)
        for index in indices { areas[index] = values[index] * scale }

        var remaining = bounds
        var row: [Int] = []
        var position = 0
        while position < indices.count {
            let index = indices[position]
            let side = Double(min(remaining.width, remaining.height))
            let candidate = row + [index]
            if row.isEmpty || worstRatio(row.map { areas[$0] }, side: side)
                >= worstRatio(candidate.map { areas[$0] }, side: side) {
                row = candidate
                position += 1
            } else {
                remaining = place(row, areas: areas, in: remaining, into: &result)
                row = []
            }
        }
        if !row.isEmpty {
            _ = place(row, areas: areas, in: remaining, into: &result)
        }
        return result
    }

    /// The worst width-to-height ratio in a row laid along a side of this length.
    private static func worstRatio(_ row: [Double], side: Double) -> Double {
        let sum = row.reduce(0, +)
        guard sum > 0, side > 0, let largest = row.max(), let smallest = row.min(), smallest > 0 else {
            return .infinity
        }
        let sideSquared = side * side
        let sumSquared = sum * sum
        return max(sideSquared * largest / sumSquared, sumSquared / (sideSquared * smallest))
    }

    /// Lays a row along the shorter side of `rect` and returns what is left of it.
    private static func place(_ row: [Int], areas: [Double], in rect: CGRect,
                              into result: inout [CGRect]) -> CGRect {
        let sum = CGFloat(row.reduce(0.0) { $0 + areas[$1] })
        if rect.width >= rect.height {
            let width = rect.height > 0 ? min(rect.width, sum / rect.height) : 0
            var y = rect.minY
            for index in row {
                let height = width > 0 ? CGFloat(areas[index]) / width : 0
                result[index] = CGRect(x: rect.minX, y: y, width: width, height: height)
                y += height
            }
            return CGRect(x: rect.minX + width, y: rect.minY, width: max(0, rect.width - width), height: rect.height)
        } else {
            let height = rect.width > 0 ? min(rect.height, sum / rect.width) : 0
            var x = rect.minX
            for index in row {
                let width = height > 0 ? CGFloat(areas[index]) / height : 0
                result[index] = CGRect(x: x, y: rect.minY, width: width, height: height)
                x += width
            }
            return CGRect(x: rect.minX, y: rect.minY + height, width: rect.width, height: max(0, rect.height - height))
        }
    }
}

/// A share of a folder as a short percentage, like "12%" or "<1%".
enum ShareText {
    static func percent(_ share: Double) -> String {
        let value = Int((share * 100).rounded())
        return value < 1 ? "<1%" : "\(value)%"
    }
}

/// The colors of the tiles. Darker hues, so white labels stay readable in light and dark mode.
enum TreemapPalette {
    private static let colors: [Color] = [.brand, .teal, .indigo, .orange, .pink, .purple, .green, .cyan]

    static func color(for node: Engine.DiskNode, at index: Int) -> Color {
        if node.isOther { return Color.gray }
        return colors[index % colors.count]
    }
}

/// The folder's children as tiles. Hovering a tile names it; clicking a folder opens it.
struct TreemapView: View {
    let node: Engine.DiskNode
    @Binding var hovered: String?
    let open: (Engine.DiskNode) -> Void

    private struct Tile: Identifiable {
        let node: Engine.DiskNode
        let rect: CGRect
        let index: Int
        var id: String { node.id }
    }

    var body: some View {
        GeometryReader { geo in
            let tiles = layout(in: CGRect(origin: .zero, size: geo.size))
            ZStack(alignment: .topLeading) {
                ForEach(tiles) { tile in
                    TreemapTile(node: tile.node,
                                color: TreemapPalette.color(for: tile.node, at: tile.index),
                                share: share(of: tile.node),
                                isHovered: hovered == tile.id)
                        .frame(width: tile.rect.width, height: tile.rect.height)
                        .offset(x: tile.rect.minX, y: tile.rect.minY)
                        .onHover { inside in
                            if inside {
                                hovered = tile.id
                            } else if hovered == tile.id {
                                hovered = nil
                            }
                        }
                        .onTapGesture { open(tile.node) }
                        .accessibilityAction { open(tile.node) }
                }
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
        }
        .clipShape(RoundedRectangle(cornerRadius: Radius.panel, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(tr("Mapa de \(node.name)", "Map of \(node.name)", "Mapa de \(node.name)")))
    }

    private func layout(in bounds: CGRect) -> [Tile] {
        let children = node.children.filter { $0.size > 0 }
        let rects = TreemapLayout.rects(for: children.map { Double($0.size) }, in: bounds)
        return children.indices.compactMap { index -> Tile? in
            let rect = rects[index]
            guard rect.width >= 1, rect.height >= 1 else { return nil }
            return Tile(node: children[index], rect: rect, index: index)
        }
    }

    private func share(of child: Engine.DiskNode) -> Double {
        node.size > 0 ? Double(child.size) / Double(node.size) : 0
    }
}

/// One tile: its color, a label when it fits, and a sketch of what is inside a folder.
private struct TreemapTile: View {
    let node: Engine.DiskNode
    let color: Color
    let share: Double
    let isHovered: Bool

    var body: some View {
        GeometryReader { geo in
            let size = geo.size
            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(color.opacity(fillOpacity))
                if node.canOpen && size.width > 60 && size.height > 44 {
                    insideSketch(in: CGRect(x: 4, y: 22, width: size.width - 8, height: size.height - 26))
                }
                if size.width > 64 && size.height > 30 {
                    label
                        .padding(.horizontal, 6)
                        .padding(.top, 4)
                        .frame(width: size.width, alignment: .leading)
                }
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .strokeBorder(Color.white.opacity(isHovered ? 0.9 : 0), lineWidth: 2)
            }
            .padding(1)
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "\(node.name), \(Fmt.bytes(node.size)), \(ShareText.percent(share))"))
        .accessibilityAddTraits(node.canOpen ? .isButton : [])
    }

    private var fillOpacity: Double {
        if node.isOther { return 0.35 }
        let base = node.isDir ? 0.82 : 0.6
        return isHovered ? min(1, base + 0.15) : base
    }

    private var label: some View {
        HStack(spacing: 4) {
            if node.protected {
                Image(systemName: "lock.fill").font(.system(size: 9))
            }
            Text(node.name)
                .font(.caption.weight(.semibold))
                .lineLimit(1)
                .truncationMode(.middle)
            Text(Fmt.bytes(node.size))
                .font(.caption2)
                .monospacedDigit()
                .opacity(0.85)
                .lineLimit(1)
                .layoutPriority(1)
        }
        .foregroundStyle(.white)
        .shadow(color: .black.opacity(0.35), radius: 1, y: 0.5)
    }

    /// The folder's own children drawn faintly, so big folders show what fills them.
    private func insideSketch(in rect: CGRect) -> some View {
        let children = node.children.filter { $0.size > 0 }
        let rects = TreemapLayout.rects(for: children.map { Double($0.size) }, in: rect)
        return Canvas { context, _ in
            for inner in rects where inner.width >= 3 && inner.height >= 3 {
                let path = Path(roundedRect: inner.insetBy(dx: 1, dy: 1), cornerRadius: 2)
                context.fill(path, with: .color(Color.white.opacity(0.14)))
                context.stroke(path, with: .color(Color.white.opacity(0.22)), lineWidth: 0.5)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
