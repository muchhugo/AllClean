import SwiftUI

/// Black like the notch itself, so the strip reads as part of the hardware.
/// Always drawn in dark mode for the same reason.
struct NotchView: View {
    @ObservedObject var state: NotchState
    @EnvironmentObject private var model: AppModel

    /// What cleaning takes, as the Dock badge and the menu bar show it. The review groups are
    /// the person's own files; the open strip shows them apart.
    private var total: Int64 { model.total }

    private var radius: CGFloat { state.expanded ? Radius.floating : Radius.control }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                BrandGlyph(color: .brandOnBlack)
                    .frame(width: 16, height: 16)
                Spacer(minLength: state.notchSize.width)
                Text(model.neverScanned || (model.isScanning && model.items.isEmpty) ? "…" : Fmt.short(total))
                    .font(.system(size: 12, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(.white)
                    .lineLimit(1)
            }
            .padding(.horizontal, Space.m)
            .frame(height: state.notchSize.height)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(tr("AllClean, \(Fmt.bytes(total)) para limpar",
                                   "AllClean, \(Fmt.bytes(total)) to clean up",
                                   "AllClean, \(Fmt.bytes(total)) para limpiar"))

            if state.expanded {
                VStack(alignment: .leading, spacing: Space.l) {
                    QuickSummary()
                    QuickActions()
                }
                .padding(.horizontal, Space.xl)
                .padding(.top, Space.m)
                .padding(.bottom, Space.l)
                .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(UnevenRoundedRectangle(bottomLeadingRadius: radius, bottomTrailingRadius: radius,
                                           style: .continuous)
            .fill(Color.black))
        .environment(\.colorScheme, .dark)
        .animation(.easeOut(duration: 0.18), value: state.expanded)
    }
}
