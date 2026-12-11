// Draws the AllClean app icon (1024 px PNG): a mint squircle with a sparkle.
// Usage: swift scripts/make-icon.swift out.png
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon.png"
let size = 1024
guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
                                 bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                 colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
      let ctx = NSGraphicsContext(bitmapImageRep: rep) else { exit(1) }

NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = ctx

let inset: CGFloat = 100
let rect = NSRect(x: inset, y: inset, width: CGFloat(size) - inset * 2, height: CGFloat(size) - inset * 2)
let shape = NSBezierPath(roundedRect: rect, xRadius: 185, yRadius: 185)
let gradient = NSGradient(colors: [
    NSColor(red: 0.30, green: 0.88, blue: 0.70, alpha: 1),
    NSColor(red: 0.11, green: 0.66, blue: 0.50, alpha: 1),
])
gradient?.draw(in: shape, angle: -90)

// Soft highlight on the top edge, like glass.
let highlight = NSBezierPath(roundedRect: rect.insetBy(dx: 6, dy: 6), xRadius: 180, yRadius: 180)
NSColor(white: 1, alpha: 0.35).setStroke()
highlight.lineWidth = 6
highlight.stroke()

if let symbol = NSImage(systemSymbolName: "sparkles", accessibilityDescription: nil)?
    .withSymbolConfiguration(.init(pointSize: 470, weight: .semibold)) {
    let tinted = NSImage(size: symbol.size, flipped: false) { r in
        symbol.draw(in: r)
        NSColor(red: 0.02, green: 0.15, blue: 0.11, alpha: 0.92).set()
        r.fill(using: .sourceAtop)
        return true
    }
    let s = tinted.size
    let target = NSRect(x: (CGFloat(size) - s.width) / 2, y: (CGFloat(size) - s.height) / 2,
                        width: s.width, height: s.height)
    tinted.draw(in: target)
}

NSGraphicsContext.restoreGraphicsState()

guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
try png.write(to: URL(fileURLWithPath: out))
print("icon written to \(out)")
