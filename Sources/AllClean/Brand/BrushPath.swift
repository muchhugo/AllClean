import CoreGraphics

/// The AllClean mark: a brush, drawn from the logo's SVG (256 x 256, y pointing down).
/// Shared by the app and scripts/make-icon.swift, so the icon and the interface match.
enum BrushPath {
    static let canvas: CGFloat = 256

    private static func transform(for rect: CGRect) -> CGAffineTransform {
        let scale = min(rect.width, rect.height) / canvas
        return CGAffineTransform(translationX: rect.midX - canvas * scale / 2, y: rect.midY - canvas * scale / 2)
            .scaledBy(x: scale, y: scale)
    }

    static func handle(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(for: rect)
        p.move(to: CGPoint(x: 105.06, y: 96.38), transform: t)
        p.addLine(to: CGPoint(x: 115.26, y: 100.50), transform: t)
        p.addCurve(to: CGPoint(x: 129.58, y: 94.42), control1: CGPoint(x: 121.75, y: 103.12), control2: CGPoint(x: 126.96, y: 100.91), transform: t)
        p.addLine(to: CGPoint(x: 142.69, y: 61.97), transform: t)
        p.addCurve(to: CGPoint(x: 167.80, y: 50.54), control1: CGPoint(x: 147.19, y: 50.84), control2: CGPoint(x: 157.60, y: 46.42), transform: t)
        p.addCurve(to: CGPoint(x: 177.93, y: 76.20), control1: CGPoint(x: 178.00, y: 54.66), control2: CGPoint(x: 182.42, y: 65.08), transform: t)
        p.addLine(to: CGPoint(x: 164.81, y: 108.65), transform: t)
        p.addCurve(to: CGPoint(x: 170.89, y: 122.97), control1: CGPoint(x: 162.19, y: 115.15), control2: CGPoint(x: 164.40, y: 120.35), transform: t)
        p.addLine(to: CGPoint(x: 176.46, y: 125.22), transform: t)
        p.addCurve(to: CGPoint(x: 189.34, y: 157.39), control1: CGPoint(x: 190.36, y: 130.84), control2: CGPoint(x: 194.96, y: 143.48), transform: t)
        p.addLine(to: CGPoint(x: 185.60, y: 166.66), transform: t)
        p.addLine(to: CGPoint(x: 67.84, y: 119.09), transform: t)
        p.addLine(to: CGPoint(x: 71.59, y: 109.82), transform: t)
        p.addCurve(to: CGPoint(x: 105.06, y: 96.38), control1: CGPoint(x: 77.21, y: 95.91), control2: CGPoint(x: 91.15, y: 90.76), transform: t)
        p.closeSubpath()
        return p
    }

    static func bristles(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(for: rect)
        p.move(to: CGPoint(x: 68.22, y: 118.16), transform: t)
        p.addLine(to: CGPoint(x: 185.97, y: 165.74), transform: t)
        p.addCurve(to: CGPoint(x: 158.92, y: 203.34), control1: CGPoint(x: 177.75, y: 180.75), control2: CGPoint(x: 167.67, y: 195.01), transform: t)
        p.addCurve(to: CGPoint(x: 141.26, y: 206.99), control1: CGPoint(x: 153.51, y: 208.71), control2: CGPoint(x: 147.75, y: 209.61), transform: t)
        p.addLine(to: CGPoint(x: 129.21, y: 202.12), transform: t)
        p.addCurve(to: CGPoint(x: 124.98, y: 188.55), control1: CGPoint(x: 122.72, y: 199.50), control2: CGPoint(x: 121.43, y: 194.67), transform: t)
        p.addLine(to: CGPoint(x: 131.33, y: 178.17), transform: t)
        p.addCurve(to: CGPoint(x: 129.32, y: 169.81), control1: CGPoint(x: 133.76, y: 174.84), control2: CGPoint(x: 133.03, y: 171.31), transform: t)
        p.addCurve(to: CGPoint(x: 119.28, y: 173.31), control1: CGPoint(x: 125.61, y: 168.31), control2: CGPoint(x: 121.71, y: 169.97), transform: t)
        p.addLine(to: CGPoint(x: 110.88, y: 186.09), transform: t)
        p.addCurve(to: CGPoint(x: 95.63, y: 191.79), control1: CGPoint(x: 107.33, y: 192.20), control2: CGPoint(x: 102.12, y: 194.41), transform: t)
        p.addLine(to: CGPoint(x: 83.58, y: 186.92), transform: t)
        p.addCurve(to: CGPoint(x: 79.36, y: 173.35), control1: CGPoint(x: 77.09, y: 184.30), control2: CGPoint(x: 75.81, y: 179.47), transform: t)
        p.addLine(to: CGPoint(x: 87.38, y: 161.50), transform: t)
        p.addCurve(to: CGPoint(x: 85.37, y: 153.13), control1: CGPoint(x: 89.81, y: 158.16), control2: CGPoint(x: 89.08, y: 154.63), transform: t)
        p.addCurve(to: CGPoint(x: 75.33, y: 156.63), control1: CGPoint(x: 81.66, y: 151.63), control2: CGPoint(x: 77.75, y: 153.29), transform: t)
        p.addLine(to: CGPoint(x: 65.25, y: 170.89), transform: t)
        p.addCurve(to: CGPoint(x: 49.45, y: 175.29), control1: CGPoint(x: 62.08, y: 176.08), control2: CGPoint(x: 55.94, y: 177.91), transform: t)
        p.addLine(to: CGPoint(x: 39.25, y: 171.17), transform: t)
        p.addCurve(to: CGPoint(x: 35.40, y: 156.67), control1: CGPoint(x: 32.76, y: 168.55), control2: CGPoint(x: 30.93, y: 162.41), transform: t)
        p.addCurve(to: CGPoint(x: 68.22, y: 118.16), control1: CGPoint(x: 49.01, y: 141.68), control2: CGPoint(x: 60.94, y: 128.16), transform: t)
        p.closeSubpath()
        return p
    }

    static func tile(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(for: rect)
        p.move(to: CGPoint(x: 85.00, y: 14.00), transform: t)
        p.addLine(to: CGPoint(x: 171.00, y: 14.00), transform: t)
        p.addCurve(to: CGPoint(x: 242.00, y: 85.00), control1: CGPoint(x: 218.00, y: 14.00), control2: CGPoint(x: 242.00, y: 38.00), transform: t)
        p.addLine(to: CGPoint(x: 242.00, y: 171.00), transform: t)
        p.addCurve(to: CGPoint(x: 171.00, y: 242.00), control1: CGPoint(x: 242.00, y: 218.00), control2: CGPoint(x: 218.00, y: 242.00), transform: t)
        p.addLine(to: CGPoint(x: 85.00, y: 242.00), transform: t)
        p.addCurve(to: CGPoint(x: 14.00, y: 171.00), control1: CGPoint(x: 38.00, y: 242.00), control2: CGPoint(x: 14.00, y: 218.00), transform: t)
        p.addLine(to: CGPoint(x: 14.00, y: 85.00), transform: t)
        p.addCurve(to: CGPoint(x: 85.00, y: 14.00), control1: CGPoint(x: 14.00, y: 38.00), control2: CGPoint(x: 38.00, y: 14.00), transform: t)
        p.closeSubpath()
        return p
    }
}
