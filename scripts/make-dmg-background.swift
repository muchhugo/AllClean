// Draws the background of the AllClean disk image window (640 x 420 points), in the app's
// colors: pale blue surface, the brush, a short line telling what to do and an arrow
// from the app to Applications. build-app.sh runs it together with BrushPath.swift.
// Usage: swift build/dmg-script.swift out.png out@2x.png
import AppKit

let width: CGFloat = 640
let height: CGFloat = 420
/// Icon centers, in points from the top left. Must match packaging/macos/dmg-settings.py.
let appCenter = CGPoint(x: 170, y: 215)
let applicationsCenter = CGPoint(x: 470, y: 215)

func rgb(_ hex: UInt32, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255, alpha: alpha)
}

func drawText(_ text: String, size: CGFloat, weight: NSFont.Weight, color: NSColor, centerX: CGFloat, top: CGFloat) {
    let attributes: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: size, weight: weight),
        .foregroundColor: color,
    ]
    let string = NSAttributedString(string: text, attributes: attributes)
    let bounds = string.size()
    string.draw(at: CGPoint(x: centerX - bounds.width / 2, y: top))
}

func render(scale: CGFloat, to path: String) -> Bool {
    let pixelsWide = Int(width * scale)
    let pixelsHigh = Int(height * scale)
    guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixelsWide, pixelsHigh: pixelsHigh,
                                     bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                     colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
          let context = NSGraphicsContext(bitmapImageRep: rep) else { return false }
    rep.size = NSSize(width: width, height: height)

    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context.cgContext, flipped: true)
    let cg = context.cgContext
    cg.scaleBy(x: scale, y: scale)
    // y pointing down, like the Finder's icon positions.
    cg.translateBy(x: 0, y: height)
    cg.scaleBy(x: 1, y: -1)

    rgb(0xF5F8FF).setFill()
    CGRect(x: 0, y: 0, width: width, height: height).fill()

    // Brand mark, top left.
    let tile = CGRect(x: 24, y: 20, width: 28, height: 28)
    cg.saveGState()
    cg.addPath(BrushPath.tile(in: tile))
    cg.clip()
    let gradient = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB),
                              colors: [rgb(0x3476F4).cgColor, rgb(0x153EBB).cgColor] as CFArray,
                              locations: [0, 1])!
    cg.drawLinearGradient(gradient, start: tile.origin, end: CGPoint(x: tile.maxX, y: tile.maxY), options: [])
    cg.restoreGState()
    cg.addPath(BrushPath.handle(in: tile))
    cg.setFillColor(rgb(0xF5F8FF).cgColor)
    cg.fillPath()
    cg.addPath(BrushPath.bristles(in: tile))
    cg.setFillColor(rgb(0xBBD8FF).cgColor)
    cg.fillPath()

    let wordmark = NSAttributedString(string: "AllClean", attributes: [
        .font: NSFont.systemFont(ofSize: 15, weight: .semibold),
        .foregroundColor: rgb(0x0F1F44),
    ])
    wordmark.draw(at: CGPoint(x: 60, y: 25))

    // English first; the second line covers the app's other two languages.
    drawText("Drag AllClean to Applications", size: 18, weight: .semibold, color: rgb(0x0F1F44),
             centerX: width / 2, top: 74)
    drawText("Arraste para Aplicativos · Arrastra a Aplicaciones", size: 13, weight: .regular,
             color: rgb(0x5B6478), centerX: width / 2, top: 102)

    // Arrow between the two icons.
    let startX = appCenter.x + 78
    let endX = applicationsCenter.x - 78
    let y = appCenter.y
    cg.setStrokeColor(rgb(0x2463EB).cgColor)
    cg.setLineWidth(3)
    cg.setLineCap(.round)
    cg.setLineJoin(.round)
    cg.move(to: CGPoint(x: startX, y: y))
    cg.addLine(to: CGPoint(x: endX, y: y))
    cg.move(to: CGPoint(x: endX - 10, y: y - 10))
    cg.addLine(to: CGPoint(x: endX, y: y))
    cg.addLine(to: CGPoint(x: endX - 10, y: y + 10))
    cg.strokePath()

    // Kept well above the bottom edge: the Finder's title bar takes some of the window's height.
    drawText("Open source · MIT", size: 11, weight: .regular, color: rgb(0x5B6478),
             centerX: width / 2, top: 372)

    NSGraphicsContext.restoreGraphicsState()
    guard let png = rep.representation(using: .png, properties: [:]) else { return false }
    return (try? png.write(to: URL(fileURLWithPath: path))) != nil
}

let args = CommandLine.arguments
guard args.count == 3, render(scale: 1, to: args[1]), render(scale: 2, to: args[2]) else {
    FileHandle.standardError.write(Data("could not draw the disk image background\n".utf8))
    exit(1)
}
