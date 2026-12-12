import SwiftUI

/// A short entrance when the main window opens: the brand tile settles in the middle, then the
/// cover fades and the app is already there underneath. The app is never hidden, so a slow
/// first frame can't leave an empty window. With Reduce Motion on, there is no cover at all.
struct EntranceCover: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var tileIn = false
    @State private var gone = false

    func body(content: Content) -> some View {
        content.overlay {
            if !gone && !reduceMotion {
                cover
                    .transition(.opacity)
                    .task { await play() }
            }
        }
    }

    private var cover: some View {
        ZStack {
            Color(nsColor: .windowBackgroundColor)
            VStack(spacing: Space.m) {
                BrandTile(size: 88)
                    .shadow(color: Color.brand.opacity(0.25), radius: 18, y: 8)
                Text("AllClean")
                    .font(.title2.weight(.semibold))
            }
            .scaleEffect(tileIn ? 1 : 0.86)
            .opacity(tileIn ? 1 : 0)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func play() async {
        withAnimation(.spring(response: 0.45, dampingFraction: 0.8)) { tileIn = true }
        try? await Task.sleep(for: .milliseconds(650))
        withAnimation(.easeOut(duration: 0.35)) { gone = true }
    }
}
