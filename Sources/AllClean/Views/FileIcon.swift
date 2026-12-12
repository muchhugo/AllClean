import AppKit
import SwiftUI

/// A file's Finder icon, read off the main thread and kept for the next time.
///
/// `NSWorkspace.icon(forFile:)` can take a while the first time it meets an
/// app or a file type, and a list asks for dozens of them at once, so reading
/// them in `body` froze the window for a second or two.
struct FileIcon: View {
    let path: String
    var size: CGFloat = 32

    @State private var image: NSImage?

    var body: some View {
        Group {
            if let image {
                Image(nsImage: image).resizable()
            } else {
                RoundedRectangle(cornerRadius: size * 0.22, style: .continuous)
                    .fill(.quaternary)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
        .task(id: path) {
            image = await IconCache.shared.icon(for: path)
        }
    }
}

/// Icons by path, shared by every list.
final class IconCache: @unchecked Sendable {
    static let shared = IconCache()

    private let cache: NSCache<NSString, NSImage> = {
        let cache = NSCache<NSString, NSImage>()
        cache.countLimit = 600
        return cache
    }()

    private init() {}

    func icon(for path: String) async -> NSImage {
        if let hit = cache.object(forKey: path as NSString) { return hit }
        let box = await Task.detached(priority: .utility) {
            IconBox(NSWorkspace.shared.icon(forFile: path))
        }.value
        cache.setObject(box.image, forKey: path as NSString)
        return box.image
    }
}

/// Carries an image back from the background task; nothing changes it after.
private struct IconBox: @unchecked Sendable {
    let image: NSImage
    init(_ image: NSImage) { self.image = image }
}
