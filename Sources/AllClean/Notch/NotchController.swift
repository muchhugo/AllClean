import AppKit
import SwiftUI

/// Shared state between the notch panel and its SwiftUI content.
@MainActor
final class NotchState: ObservableObject {
    @Published var expanded = false
    @Published var notchSize = CGSize(width: 200, height: 32)
}

/// Puts a small AllClean strip around the MacBook notch: the brush on the left, the total on the right.
/// Hovering opens a panel under the notch with the same quick actions as the menu bar.
@MainActor
final class NotchController {
    static let shared = NotchController()

    private static let wing: CGFloat = 64
    private static let expandedSize = CGSize(width: 360, height: 230)

    private var panel: NSPanel?
    private let state = NotchState()
    private var collapseWork: DispatchWorkItem?
    private var screenObserver: NSObjectProtocol?

    private init() {
        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { _ in
            Task { @MainActor in NotchController.shared.refresh() }
        }
    }

    static var mainScreenHasNotch: Bool { NSScreen.main.map(hasNotch) ?? false }
    static var anyScreenHasNotch: Bool { NSScreen.screens.contains(where: hasNotch) }

    private static func hasNotch(_ screen: NSScreen) -> Bool {
        screen.safeAreaInsets.top > 0 && screen.auxiliaryTopLeftArea != nil && screen.auxiliaryTopRightArea != nil
    }

    /// Shows or hides the strip to match the setting and the screens connected right now.
    func refresh() {
        guard SettingsStore.shared.showInNotch, let screen = NSScreen.screens.first(where: Self.hasNotch) else {
            panel?.orderOut(nil)
            panel = nil
            state.expanded = false
            return
        }
        let panel = self.panel ?? makePanel()
        self.panel = panel
        layout(on: screen, animated: false)
        panel.orderFrontRegardless()
    }

    private func makePanel() -> NSPanel {
        let panel = NSPanel(contentRect: .zero,
                            styleMask: [.borderless, .nonactivatingPanel],
                            backing: .buffered, defer: false)
        panel.isFloatingPanel = true
        panel.level = .statusBar
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.hasShadow = false
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        panel.isMovable = false
        panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary, .ignoresCycle]

        let content = NotchView(state: state)
            .environmentObject(AppModel.shared)
            .environmentObject(SettingsStore.shared)
            .modifier(LanguageChoice(settings: SettingsStore.shared))
        let hover = HoverView { [weak self] inside in self?.hoverChanged(inside) }
        let host = NSHostingView(rootView: content)
        // The panel's frame is set by hand below. Without this the hosting view also tries to
        // size the panel from the content, and the two can keep undoing each other.
        host.sizingOptions = []
        host.translatesAutoresizingMaskIntoConstraints = false
        hover.addSubview(host)
        NSLayoutConstraint.activate([
            host.leadingAnchor.constraint(equalTo: hover.leadingAnchor),
            host.trailingAnchor.constraint(equalTo: hover.trailingAnchor),
            host.topAnchor.constraint(equalTo: hover.topAnchor),
            host.bottomAnchor.constraint(equalTo: hover.bottomAnchor),
        ])
        panel.contentView = hover
        return panel
    }

    private func hoverChanged(_ inside: Bool) {
        collapseWork?.cancel()
        if inside {
            setExpanded(true)
        } else {
            // A short grace period so moving the pointer along the edge doesn't make it flicker.
            let work = DispatchWorkItem { [weak self] in self?.setExpanded(false) }
            collapseWork = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35, execute: work)
        }
    }

    private func setExpanded(_ expanded: Bool) {
        guard state.expanded != expanded, let screen = NSScreen.screens.first(where: Self.hasNotch) else { return }
        state.expanded = expanded
        layout(on: screen, animated: true)
    }

    private func layout(on screen: NSScreen, animated: Bool) {
        guard let panel, let left = screen.auxiliaryTopLeftArea, let right = screen.auxiliaryTopRightArea else { return }
        let notch = CGSize(width: max(0, right.minX - left.maxX), height: screen.safeAreaInsets.top)
        state.notchSize = notch
        let collapsedWidth = notch.width + Self.wing * 2
        let size = state.expanded
            ? CGSize(width: max(collapsedWidth, Self.expandedSize.width), height: notch.height + Self.expandedSize.height)
            : CGSize(width: collapsedWidth, height: notch.height)
        let centerX = screen.frame.minX + left.maxX + notch.width / 2
        let frame = CGRect(x: (centerX - size.width / 2).rounded(), y: screen.frame.maxY - size.height,
                           width: size.width, height: size.height)
        if animated {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.18
                panel.animator().setFrame(frame, display: true)
            }
        } else {
            panel.setFrame(frame, display: true)
        }
    }
}

/// Reports when the pointer enters or leaves, even though the panel never becomes key.
private final class HoverView: NSView {
    private let onChange: (Bool) -> Void

    init(onChange: @escaping (Bool) -> Void) {
        self.onChange = onChange
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero,
                                       options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
                                       owner: self))
    }

    override func mouseEntered(with event: NSEvent) { onChange(true) }
    override func mouseExited(with event: NSEvent) { onChange(false) }
}
