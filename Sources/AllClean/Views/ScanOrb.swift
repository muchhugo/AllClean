import SwiftUI

/// The round brush mark at the heart of the overview. At rest it glows softly; while a scan
/// runs, the brush sweeps, a bright arc goes around it, the glow breathes and the six kinds of
/// things AllClean looks at circle around it, each one lighting up as the arc passes. While
/// items go to the Trash, only the brush sweeps.
struct ScanOrb: View {
    var scanning: Bool
    var cleaning = false
    var size: CGFloat = 156
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var working: Bool { scanning || cleaning }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 60, paused: !working || reduceMotion)) { timeline in
            let time = working && !reduceMotion ? timeline.date.timeIntervalSinceReferenceDate : 0
            // One sweep every 1.6 s, one slow turn of the ring of icons every 24 s.
            let sweep = (time / 1.6).truncatingRemainder(dividingBy: 1) * 360
            let drift = (time / 24).truncatingRemainder(dividingBy: 1) * 360
            let breath = working ? (sin(time * 2.4) + 1) / 2 : 0.4
            ZStack {
                glow(breath: breath)
                if scanning {
                    orbit(sweep: sweep, drift: drift)
                }
                ring(sweep: sweep)
                disc(time: time)
            }
        }
        .frame(width: size * 2.1, height: size * 2.1)
        .accessibilityElement()
        .accessibilityLabel(Text(scanning ? tr("Analisando", "Scanning", "Analizando")
                                 : cleaning ? tr("Limpando", "Cleaning", "Limpiando") : "AllClean"))
    }

    private func glow(breath: Double) -> some View {
        Circle()
            .fill(RadialGradient(colors: [Color.brand.opacity(0.30 + 0.12 * breath), Color.brand.opacity(0)],
                                 center: .center, startRadius: size * 0.3, endRadius: size * 1.0))
            .frame(width: size * 2, height: size * 2)
            .scaleEffect(0.94 + 0.08 * breath)
    }

    private func ring(sweep: Double) -> some View {
        let diameter = size + 30
        return ZStack {
            Circle()
                .stroke(Color.brand.opacity(0.14), lineWidth: 5)
            if scanning {
                Circle()
                    .trim(from: 0, to: 0.3)
                    .stroke(AngularGradient(colors: [Color.brand.opacity(0), Color.brand],
                                            center: .center,
                                            startAngle: .degrees(0), endAngle: .degrees(108)),
                            style: StrokeStyle(lineWidth: 5, lineCap: .round))
                    .rotationEffect(.degrees(sweep - 90))
            }
        }
        .frame(width: diameter, height: diameter)
    }

    private func disc(time: Double) -> some View {
        ZStack {
            Circle()
                .fill(LinearGradient(colors: [Color(nsColor: NSColor(hex: Tokens.Colors.iconGradientStart)),
                                              Color(nsColor: NSColor(hex: Tokens.Colors.iconGradientEnd))],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
                .shadow(color: Color(nsColor: NSColor(hex: Tokens.Colors.iconGradientEnd)).opacity(0.35),
                        radius: 22, y: 12)
            // A soft highlight on the upper half, like light falling on the tile of the icon.
            Circle()
                .fill(LinearGradient(colors: [Color.white.opacity(0.22), Color.white.opacity(0)],
                                     startPoint: .top, endPoint: .center))
                .padding(3)
            Broom(time: time, active: working && !reduceMotion)
                .frame(width: size * 0.56, height: size * 0.56)
        }
        .frame(width: size, height: size)
    }

    /// The categories on a circle around the orb. The arc's position decides which one is lit.
    private func orbit(sweep: Double, drift: Double) -> some View {
        let categories = CleanCategory.spaceCategories
        let radius = size * 0.5 + 58
        return ZStack {
            ForEach(Array(categories.enumerated()), id: \.element) { index, category in
                let angle = Double(index) / Double(categories.count) * 360 + drift
                // How far the bright end of the arc (108° past `sweep`) has gone past this icon:
                // the icon lights up as the end reaches it and fades over the next 80°.
                let past = ((sweep + 108 - angle).truncatingRemainder(dividingBy: 360) + 360)
                    .truncatingRemainder(dividingBy: 360)
                let lit = past < 80 ? 1 - past / 80 : 0
                Image(systemName: category.symbol)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(lit > 0.05 ? Color.white : category.tint)
                    .frame(width: 30, height: 30)
                    .background(Circle().fill(category.tint.opacity(0.14 + 0.86 * lit)))
                    .scaleEffect(1 + 0.18 * lit)
                    .offset(x: radius * cos((angle - 90) * .pi / 180),
                            y: radius * sin((angle - 90) * .pi / 180))
            }
        }
        .accessibilityHidden(true)
    }
}

extension CleanCategory {
    /// One system color per kind of item, so the chart, the cards and the scan animation
    /// match. System colors adjust to light and dark on their own.
    var tint: Color {
        switch self {
        case .system: return .brand
        case .browsers: return .cyan
        case .ai: return .purple
        case .orphans: return .orange
        case .developer: return .teal
        case .oldFiles: return .pink
        case .privacy: return .gray
        }
    }
}
