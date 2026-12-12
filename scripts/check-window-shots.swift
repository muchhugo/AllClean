// Reads pictures of the main window that the smoke test saved, one per page, and fails when
// the sidebar or the top of the page drew nothing. Once, opening a tool page left both empty
// while the rest of the window kept working, and no log line told.
// Usage: swift check-window-shots.swift page1.png page2.png ...
import AppKit

/// Share of pixels in a region that stand out from the region's usual color: text, icons
/// and controls give a few percent, an empty panel almost none.
func ink(_ rep: NSBitmapImageRep, x: Int, y: Int, width: Int, height: Int) -> Double {
    var lums: [Int] = []
    lums.reserveCapacity(width * height / 4)
    var py = y
    while py < min(y + height, rep.pixelsHigh) {
        var px = x
        while px < min(x + width, rep.pixelsWide) {
            if let c = rep.colorAt(x: px, y: py)?.usingColorSpace(.sRGB) {
                lums.append(Int((0.2126 * c.redComponent + 0.7152 * c.greenComponent + 0.0722 * c.blueComponent) * 255))
            }
            px += 2
        }
        py += 2
    }
    guard !lums.isEmpty else { return 0 }
    let median = lums.sorted()[lums.count / 2]
    let standing = lums.filter { abs($0 - median) > 40 }.count
    return Double(standing) / Double(lums.count) * 100
}

var failed = false
for path in CommandLine.arguments.dropFirst() {
    let name = (path as NSString).lastPathComponent
    guard let rep = NSImageRep(contentsOfFile: path) as? NSBitmapImageRep else {
        print("\(name): could not read the picture")
        failed = true
        continue
    }
    // Pictures are in pixels; the layout below is in points.
    let scale = Double(rep.pixelsWide) / max(rep.size.width, 1)
    func px(_ points: Double) -> Int { Int(points * scale) }
    // A sheet (an app's own screen, the tour) has no sidebar: it only has to show something.
    if name.contains("Detail") || name.contains("onboarding") {
        let whole = ink(rep, x: 0, y: 0, width: rep.pixelsWide, height: rep.pixelsHigh)
        let verdict = whole < 0.5 ? "EMPTY" : "ok"
        print(String(format: "%@: sheet %.2f%% %@", name, whole, verdict))
        if verdict != "ok" { failed = true }
        continue
    }
    let sidebar = ink(rep, x: px(12), y: px(56), width: px(196), height: rep.pixelsHigh - px(120))
    let header = ink(rep, x: px(250), y: px(56), width: px(420), height: px(120))
    // The overview centers its content, so only the other pages have a title at the top.
    let needsHeader = !name.contains("overview")
    let verdict = sidebar < 0.5 || (needsHeader && header < 0.2) ? "EMPTY" : "ok"
    print(String(format: "%@: sidebar %.2f%%, top of page %.2f%% %@", name, sidebar, header, verdict))
    if verdict != "ok" { failed = true }
}
if failed { print("A page drew an empty sidebar or header, see the pictures in build/smoke/pages") }
exit(failed ? 1 : 0)
