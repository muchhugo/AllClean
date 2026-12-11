// Draws the AllClean app icon (1024 px PNG): the brush on a blue tile, from the logo's SVG.
// build-app.sh runs it together with Sources/AllClean/Brand/BrushPath.swift.
// Usage: swift build/icon-script.swift out.png
import AppKit

func makeIcon(to output: String) -> Bool {
    let size = 1024
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    guard let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                              space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
        return false
    }
    // Draw with y pointing down, like the SVG.
    ctx.translateBy(x: 0, y: CGFloat(size))
    ctx.scaleBy(x: 1, y: -1)

    // Apple's icon grid: the tile is about 824 px wide on a 1024 px canvas.
    let side = CGFloat(size) * 0.805 / (228.0 / 256.0)
    let rect = CGRect(x: (CGFloat(size) - side) / 2, y: (CGFloat(size) - side) / 2, width: side, height: side)

    func color(_ hex: UInt32) -> CGColor {
        CGColor(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }

    let tile = BrushPath.tile(in: rect)
    let box = tile.boundingBox
    ctx.saveGState()
    ctx.addPath(tile)
    ctx.clip()
    let gradient = CGGradient(colorsSpace: space, colors: [color(0x3476F4), color(0x153EBB)] as CFArray,
                              locations: [0, 1])!
    ctx.drawLinearGradient(gradient, start: CGPoint(x: box.minX, y: box.minY),
                           end: CGPoint(x: box.minX + box.width * 0.84, y: box.maxY), options: [])
    ctx.restoreGState()

    ctx.addPath(BrushPath.handle(in: rect))
    ctx.setFillColor(color(0xF5F8FF))
    ctx.fillPath()
    ctx.addPath(BrushPath.bristles(in: rect))
    ctx.setFillColor(color(0xBBD8FF))
    ctx.fillPath()

    guard let image = ctx.makeImage() else { return false }
    let rep = NSBitmapImageRep(cgImage: image)
    guard let png = rep.representation(using: .png, properties: [:]) else { return false }
    do {
        try png.write(to: URL(fileURLWithPath: output))
    } catch {
        return false
    }
    return true
}

let output = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon.png"
if makeIcon(to: output) {
    print("icon written to \(output)")
} else {
    print("icon failed")
    exit(1)
}
