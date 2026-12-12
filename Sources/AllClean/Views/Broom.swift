import SwiftUI

/// The brush from the logo, sweeping: it swings from its handle while a few specks of dust
/// drift away from the bristles. `time` drives it, so it can share a parent's timeline.
struct Broom: View {
    var time: Double
    var active: Bool

    /// Where the hand would hold the handle, in the logo's 256-point square.
    private static let grip = UnitPoint(x: 0.66, y: 0.21)
    private static let specks = 5

    var body: some View {
        GeometryReader { geo in
            let side = min(geo.size.width, geo.size.height)
            ZStack {
                if active {
                    dust(side: side)
                }
                ZStack {
                    BrushShape(part: .handle).fill(Color(nsColor: NSColor(hex: Tokens.Colors.brandIceLight)))
                    BrushShape(part: .bristles).fill(Color(nsColor: NSColor(hex: Tokens.Colors.brandLightLight)))
                }
                .rotationEffect(.degrees(active ? sin(time * 4.4) * 13 : 0), anchor: Self.grip)
            }
            .frame(width: side, height: side)
        }
        .accessibilityHidden(true)
    }

    /// Specks that leave the bristles toward the side the brush pushes, fading as they go.
    private func dust(side: CGFloat) -> some View {
        ZStack {
            ForEach(0..<Self.specks, id: \.self) { index in
                let phase = (time * 0.85 + Double(index) / Double(Self.specks))
                    .truncatingRemainder(dividingBy: 1)
                let spread = Double(index % 3) - 1
                Circle()
                    .fill(Color(nsColor: NSColor(hex: Tokens.Colors.brandLightLight)))
                    .frame(width: side * 0.045 * (1 - phase * 0.5), height: side * 0.045 * (1 - phase * 0.5))
                    .opacity((1 - phase) * 0.85)
                    .position(x: side * (0.34 - 0.30 * phase),
                              y: side * (0.80 + 0.06 * spread * phase - 0.10 * phase * (1 - phase)))
            }
        }
        .frame(width: side, height: side)
    }
}

/// A small sweeping broom with its own clock, for places that show work going on.
struct SweepingBroom: View {
    var size: CGFloat = 18
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: reduceMotion)) { timeline in
            Broom(time: timeline.date.timeIntervalSinceReferenceDate, active: !reduceMotion)
        }
        .frame(width: size, height: size)
    }
}
