import AppKit
import SwiftUI

/// Design tokens. Every view takes colors, spacing and corner sizes from here.
extension Color {
    /// Main accent. A lighter blue in dark mode keeps text on it readable.
    static let brand = Color(light: 0x2463EB, dark: 0x4C82F5)
    static let brandDeep = Color(light: 0x153EBB, dark: 0x2463EB)
    static let brandLight = Color(light: 0xBBD8FF, dark: 0x2A3F6B)
    static let brandIce = Color(light: 0xF5F8FF, dark: 0x16203A)
    /// The light blue of the logo, for marks drawn on black (the notch).
    static let brandOnBlack = Color(nsColor: NSColor(hex: 0xBBD8FF))

    init(light: UInt32, dark: UInt32) {
        self.init(nsColor: NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            return NSColor(hex: isDark ? dark : light)
        })
    }
}

extension NSColor {
    convenience init(hex: UInt32) {
        self.init(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255,
                  green: CGFloat((hex >> 8) & 0xFF) / 255,
                  blue: CGFloat(hex & 0xFF) / 255,
                  alpha: 1)
    }
}

enum Space {
    static let xs: CGFloat = 4
    static let s: CGFloat = 8
    static let m: CGFloat = 12
    static let l: CGFloat = 16
    static let xl: CGFloat = 24
    static let xxl: CGFloat = 32
}

enum Radius {
    static let control: CGFloat = 8
    static let panel: CGFloat = 12
    static let floating: CGFloat = 20
}

/// The brush from the logo, for use in the interface.
struct BrushShape: Shape {
    enum Part { case handle, bristles }
    let part: Part

    func path(in rect: CGRect) -> Path {
        switch part {
        case .handle: return Path(BrushPath.handle(in: rect))
        case .bristles: return Path(BrushPath.bristles(in: rect))
        }
    }
}

/// The app icon drawn live: brush on the blue tile.
struct BrandTile: View {
    var size: CGFloat = 64

    var body: some View {
        ZStack {
            Path(BrushPath.tile(in: CGRect(x: 0, y: 0, width: size, height: size)))
                .fill(LinearGradient(colors: [Color(nsColor: NSColor(hex: 0x3476F4)),
                                              Color(nsColor: NSColor(hex: 0x153EBB))],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
            BrushShape(part: .handle).fill(Color(nsColor: NSColor(hex: 0xF5F8FF)))
            BrushShape(part: .bristles).fill(Color(nsColor: NSColor(hex: 0xBBD8FF)))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// The brush alone, one color. Used in the menu bar and the notch.
struct BrandGlyph: View {
    var color: Color = .primary

    var body: some View {
        ZStack {
            BrushShape(part: .handle)
            BrushShape(part: .bristles)
        }
        .foregroundStyle(color)
        .accessibilityHidden(true)
    }
}

enum BrandImage {
    /// Template image for the menu bar, so macOS colors it like the other icons.
    static let menuBar: NSImage = {
        let size = NSSize(width: 18, height: 18)
        let image = NSImage(size: size, flipped: true) { rect in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            ctx.addPath(BrushPath.handle(in: rect))
            ctx.addPath(BrushPath.bristles(in: rect))
            ctx.setFillColor(NSColor.black.cgColor)
            ctx.fillPath()
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = "AllClean"
        return image
    }()
}

/// Liquid Glass only where it has a job: controls that float over content.
/// Older systems get a plain material.
extension View {
    @ViewBuilder
    func floatingSurface() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.glassEffect(.regular, in: .rect(cornerRadius: Radius.floating))
        } else {
            self.background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.floating, style: .continuous))
        }
        #else
        self.background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.floating, style: .continuous))
        #endif
    }

    /// The one brand surface on a page: a pale blue panel for the main summary.
    func brandPanel() -> some View {
        self.background(Color.brandIce, in: RoundedRectangle(cornerRadius: Radius.floating, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.floating, style: .continuous)
                .strokeBorder(Color.brandLight.opacity(0.6)))
    }

    /// A quiet panel for grouped content inside a page.
    func panel() -> some View {
        self.background(Color(nsColor: .controlBackgroundColor),
                        in: RoundedRectangle(cornerRadius: Radius.panel, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.panel, style: .continuous)
                .strokeBorder(Color(nsColor: .separatorColor)))
    }

    @ViewBuilder
    func primaryButton() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.buttonStyle(.glassProminent).tint(.brand)
        } else {
            self.buttonStyle(.borderedProminent).tint(.brand)
        }
        #else
        self.buttonStyle(.borderedProminent).tint(.brand)
        #endif
    }

    func secondaryButton() -> some View {
        self.buttonStyle(.bordered)
    }
}

/// A horizontal bar whose length is a share of `scale`. Same scale across a list, so bars compare.
struct ShareBar: View {
    let value: Int64
    let scale: Int64
    var tint: Color = .brand

    var body: some View {
        GeometryReader { geo in
            let fraction = scale > 0 ? min(1, CGFloat(value) / CGFloat(scale)) : 0
            ZStack(alignment: .leading) {
                Capsule().fill(Color.primary.opacity(0.08))
                Capsule().fill(tint).frame(width: value > 0 ? max(4, geo.size.width * fraction) : 0)
            }
        }
        .frame(height: 6)
        .accessibilityHidden(true)
    }
}

/// Empty, loading and error states: the brush in a pale blue, one line, and at most one action.
/// The same shape everywhere, so a page with nothing to show still looks like AllClean.
struct StatusView: View {
    enum Kind { case empty, loading, failed }

    let kind: Kind
    let title: String
    var detail: String? = nil
    var action: (label: String, perform: () -> Void)? = nil

    var body: some View {
        VStack(spacing: Space.m) {
            switch kind {
            case .loading:
                ProgressView().controlSize(.regular)
            case .failed:
                Image(systemName: "exclamationmark.triangle")
                    .font(.system(size: 28))
                    .foregroundStyle(.orange)
                    .accessibilityHidden(true)
            case .empty:
                BrandGlyph(color: .brandLight)
                    .frame(width: 44, height: 44)
            }
            Text(title)
                .font(.body.weight(.medium))
                .multilineTextAlignment(.center)
            if let detail {
                Text(detail)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .lineLimit(2)
                    .truncationMode(.middle)
                    .frame(maxWidth: 480)
            }
            if let action {
                Button(action.label, action: action.perform)
                    .secondaryButton()
            }
        }
        .padding(Space.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
    }
}
