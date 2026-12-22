import SwiftUI

enum SidebarItem: Hashable {
    case overview
    case category(CleanCategory)
    case review(ReviewGroup)
    case tool(Tool)
    case protection
}

/// For the build's smoke test: opens the pages named in ALLCLEAN_TEST_PAGES one after
/// another, a few seconds apart, the way clicks in the sidebar would. When
/// ALLCLEAN_TEST_SHOTS names a folder, it also saves a picture of the window for each page,
/// which scripts/check-window-shots.swift reads to make sure no part of the window is blank.
@MainActor
enum SmokeTour {
    static func walk(_ open: (SidebarItem) -> Void) async {
        let env = ProcessInfo.processInfo.environment
        guard let list = env["ALLCLEAN_TEST_PAGES"] else { return }
        for (index, name) in list.split(separator: ",").map(String.init).enumerated() {
            if name == "onboarding" {
                try? await Task.sleep(for: .seconds(3))
                OnboardingTrigger.shared.shownByTest = true
                NSLog("AllClean opened page %@", name)
                if let folder = env["ALLCLEAN_TEST_SHOTS"] {
                    try? await Task.sleep(for: .seconds(2))
                    await capture(to: "\(folder)/\(index)-\(name).png", sheet: true)
                }
                try? await Task.sleep(for: .seconds(1))
                OnboardingTrigger.shared.shownByTest = false
                continue
            }
            if name == "appDetail" {
                try? await Task.sleep(for: .seconds(3))
                open(.tool(.uninstaller))
                guard await openFirstApp() else { continue }
                NSLog("AllClean opened page %@", name)
                if let folder = env["ALLCLEAN_TEST_SHOTS"] {
                    try? await Task.sleep(for: .seconds(2))
                    await capture(to: "\(folder)/\(index)-\(name).png", sheet: true)
                }
                // Closed again, or the next sheet couldn't open over it.
                try? await Task.sleep(for: .seconds(1))
                ToolsModel.shared.openedApp = nil
                continue
            }
            guard let page = page(named: name) else { continue }
            try? await Task.sleep(for: .seconds(3))
            open(page)
            NSLog("AllClean opened page %@", name)
            if let folder = env["ALLCLEAN_TEST_SHOTS"] {
                try? await Task.sleep(for: .seconds(2))
                await capture(to: "\(folder)/\(index)-\(name).png")
            }
        }
    }

    /// Waits for the app list, then opens the first app's own screen.
    private static func openFirstApp() async -> Bool {
        let tools = ToolsModel.shared
        for _ in 0..<60 where tools.appsPhase != .loaded {
            try? await Task.sleep(for: .seconds(1))
        }
        guard let first = tools.apps.first else {
            NSLog("AllClean found no app to open")
            return false
        }
        tools.openedApp = first
        return true
    }

    /// Saves the main window, or the sheet on it, without its shadow, through the system's
    /// screencapture tool. Waits for the tool off the main thread, or the wait itself would
    /// trip the watchdog.
    private static func capture(to path: String, sheet: Bool = false) async {
        guard let main = NSApp.windows.filter({ $0.isVisible }).max(by: { $0.frame.width < $1.frame.width })
        else { return }
        let window = sheet ? (main.attachedSheet ?? main) : main
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        task.arguments = ["-x", "-o", "-l\(window.windowNumber)", path]
        await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
            task.terminationHandler = { _ in done.resume() }
            do { try task.run() } catch {
                task.terminationHandler = nil
                done.resume()
            }
        }
    }

    private static func page(named name: String) -> SidebarItem? {
        if name == "overview" { return .overview }
        if name == "protection" { return .protection }
        if let tool = Tool(rawValue: name) { return .tool(tool) }
        if let group = ReviewGroup(rawValue: name) { return .review(group) }
        if let category = CleanCategory(rawValue: name) { return .category(category) }
        return nil
    }
}

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var settings: SettingsStore
    @EnvironmentObject private var updater: Updater
    @Environment(\.openWindow) private var openWindow
    @State private var selection: SidebarItem? = .overview

    var body: some View {
        NavigationSplitView {
            SidebarView(selection: $selection)
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } detail: {
            VStack(spacing: 0) {
                if let release = updater.availableRelease {
                    UpdateBanner(release: release)
                }
                detail
            }
            .toolbar {
                if showsScanButton {
                    ToolbarItem(placement: .primaryAction) {
                        scanButton
                    }
                }
            }
        }
        .overlay(alignment: .bottom) {
            if let toast = model.toast {
                HStack(spacing: Space.m) {
                    Text(toast)
                        .font(.callout)
                        .multilineTextAlignment(.center)
                        .accessibilityAddTraits(.isStaticText)
                    ForEach(Array(model.toastActions.enumerated()), id: \.offset) { index, action in
                        Button(action.title) { model.performToastAction(at: index) }
                            .secondaryButton()
                            .fixedSize()
                    }
                }
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.m)
                .frame(maxWidth: 560)
                .floatingSurface()
                .padding(.bottom, 96)
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: model.toast)
        .sheet(isPresented: $model.showingCleanupFailures) {
            CleanupFailuresSheet()
        }
        .onAppear { MainWindow.opener = openWindow }
        .task { await SmokeTour.walk { selection = $0 } }
        .task(id: model.toast) {
            guard let toast = model.toast else { return }
            try? await Task.sleep(for: .seconds(Toast.seconds(toast, actions: model.toastActions.count)))
            // A newer toast cancels this wait; it must not close the newer one.
            guard !Task.isCancelled, model.toast == toast else { return }
            model.toast = nil
        }
        .modifier(OnboardingPresenter(settings: SettingsStore.shared))
        .modifier(EntranceCover())
    }

    /// Scanning fills the overview and the cleanup groups, so the button only shows there.
    /// On a tool page its arrow read as "reload this page" but scanned the whole Mac instead.
    /// While any part of a scan runs, Cancel shows on every page.
    private var showsScanButton: Bool {
        switch selection ?? .overview {
        case .overview, .category, .review: return true
        case .tool, .protection: return model.isBusy
        }
    }

    @ViewBuilder
    private var scanButton: some View {
        if model.isBusy {
            Button {
                model.cancelScan()
            } label: {
                Label(tr("Cancelar análise", "Cancel scan", "Cancelar análisis"), systemImage: "xmark")
            }
            .help(tr("Cancelar análise", "Cancel scan", "Cancelar análisis"))
        } else {
            // Runs the last mode chosen, the same as ⌘R.
            Button {
                model.scan()
            } label: {
                Label(tr("Analisar", "Scan", "Analizar"), systemImage: "arrow.clockwise")
            }
            .help(tr("Analisar: \(settings.scanMode.scanName) (⌘R)",
                     "Scan: \(settings.scanMode.scanName) (⌘R)",
                     "Analizar: \(settings.scanMode.scanName) (⌘R)"))
        }
    }

    @ViewBuilder
    private var detail: some View {
        switch selection ?? .overview {
        case .overview:
            OverviewView(selection: $selection)
        case .category(let category):
            CategoryListView(category: category)
                .id(category)
        case .review(let group):
            ReviewPage(group: group)
                .id(group)
        case .tool(let tool):
            ToolPage(tool: tool)
                .id(tool)
        case .protection:
            ProtectionPage()
        }
    }
}

struct SidebarView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var settings: SettingsStore

    var body: some View {
        // The list and the footer share a plain stack, so the list ends above the footer and its
        // rows never scroll underneath it. A safe-area inset let them slide under the footer,
        // and the list jumped when a row half hidden behind it was clicked.
        // The brand sits above the list, outside it, so it can't be selected or scrolled away.
        VStack(spacing: 0) {
            SidebarBrand()
            list
            footer
        }
        .onChange(of: settings.showPrivacyCleanup) {
            // Turned off while its page is open: the page goes with the category.
            if !settings.showPrivacyCleanup && selection == .category(.privacy) {
                selection = .overview
            }
        }
    }

    private var list: some View {
        List(selection: $selection) {
            OverviewSidebarRow()
                .tag(SidebarItem.overview)
            Section(tr("Limpeza", "Cleanup", "Limpieza")) {
                ForEach(CleanCategory.shown(privacy: settings.showPrivacyCleanup)) { category in
                    row(.category(category), title: category.title, symbol: category.symbol,
                        size: model.total(in: category))
                }
                ForEach(ReviewGroup.allCases) { group in
                    ReviewSidebarRow(group: group)
                        .tag(SidebarItem.review(group))
                }
            }
            Section(tr("Ferramentas", "Tools", "Herramientas")) {
                ForEach(Tool.allCases) { tool in
                    Label(tool.title, systemImage: tool.symbol).tag(SidebarItem.tool(tool))
                }
            }
            Section(tr("Preferências", "Preferences", "Preferencias")) {
                Label(tr("Nunca apagar", "Never delete", "Nunca borrar"), systemImage: "lock.shield")
                    .tag(SidebarItem.protection)
            }
        }
        .listStyle(.sidebar)
    }

    /// Settings sit at the bottom, above the disk, in the same place as on Windows and Linux.
    /// The row opens the Settings window (⌘,), the one place the settings live on the Mac.
    private var footer: some View {
        VStack(spacing: Space.s) {
            Divider()
            SettingsRow()
            DiskUsage()
        }
        .padding(.horizontal, Space.m)
        .padding(.bottom, Space.m)
    }

    private func row(_ item: SidebarItem, title: String, symbol: String, size: Int64) -> some View {
        HStack {
            Label(title, systemImage: symbol)
            Spacer()
            if size > 0 {
                Text(Fmt.bytes(size))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
        }
        .tag(item)
    }
}

/// The overview in the sidebar, with the same total as its page: the cleanup and the review
/// groups together. Its own view, so only this row redraws when a review list changes.
private struct OverviewSidebarRow: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared

    var body: some View {
        let total = FreeableSpace.current.total
        HStack {
            Label(tr("Visão geral", "Overview", "Visión general"), systemImage: "gauge.with.dots.needle.33percent")
            Spacer()
            if total > 0 {
                Text(Fmt.bytes(total))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .monospacedDigit()
            }
        }
    }
}

/// A review group in the sidebar: what its page lists now, or a spinner while the analysis
/// still looks for it. A size where it frees space, a count for branches and worktrees.
private struct ReviewSidebarRow: View {
    let group: ReviewGroup
    @ObservedObject private var review = ReviewScan.shared
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared
    @ObservedObject private var git = BranchesModel.shared

    var body: some View {
        HStack {
            Label(group.title, systemImage: group.symbol)
            Spacer()
            trailing
        }
    }

    @ViewBuilder
    private var trailing: some View {
        if review.status(of: group) == .running {
            ProgressView()
                .controlSize(.mini)
                .accessibilityLabel(Text(tr("Procurando", "Looking", "Buscando")))
        } else if let finding = group.finding, finding.count > 0 {
            Text(finding.bytes > 0 ? Fmt.bytes(finding.bytes) : "\(finding.count)")
                .font(.caption)
                .foregroundStyle(.secondary)
                .monospacedDigit()
        }
    }
}

/// The app's icon and name at the top of the sidebar. A small heading, not a row: it has no
/// highlight or hover, and the brand tile is the same drawing as the app icon, so it reads
/// the same on light, dark and glass sidebars.
private struct SidebarBrand: View {
    var body: some View {
        HStack(spacing: Space.s) {
            BrandTile(size: 26)
            Text(verbatim: "AllClean")
                .font(.system(size: Tokens.Typography.section, weight: .semibold))
                .foregroundStyle(.primary)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Space.l)
        .padding(.top, Space.xs)
        .padding(.bottom, Space.s)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: "AllClean"))
        .accessibilityAddTraits(.isHeader)
    }
}

/// The Settings row pinned under the sidebar list. It looks like a sidebar row and opens the
/// Settings window, the same as ⌘,.
private struct SettingsRow: View {
    @Environment(\.openSettings) private var openSettings
    @State private var hovering = false

    var body: some View {
        Button {
            openSettings()
        } label: {
            Label(tr("Ajustes", "Settings", "Ajustes"), systemImage: "gearshape")
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Space.s)
                .padding(.vertical, 6)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(Color.primary)
        .background(hovering ? Color.primary.opacity(0.06) : Color.clear,
                    in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        .onHover { hovering = $0 }
        .animation(.easeOut(duration: 0.12), value: hovering)
        .help(tr("Abrir os Ajustes (⌘,)", "Open Settings (⌘,)", "Abrir Ajustes (⌘,)"))
        .accessibilityAddTraits(.isButton)
    }
}

struct DiskUsage: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var space = DiskSpace.shared

    var body: some View {
        Group {
            if let usage = space.usage {
                let used = usage.total - usage.free
                let fraction = Double(used) / Double(max(usage.total, 1))
                VStack(alignment: .leading, spacing: Space.xs) {
                    Label(tr("Disco", "Disk", "Disco"), systemImage: "internaldrive")
                        .font(.caption.weight(.medium))
                        .foregroundStyle(.secondary)
                    Text(tr("\(Fmt.bytes(usage.free)) livres de \(Fmt.bytes(usage.total))",
                            "\(Fmt.bytes(usage.free)) free of \(Fmt.bytes(usage.total))",
                            "\(Fmt.bytes(usage.free)) libres de \(Fmt.bytes(usage.total))"))
                        .font(.callout)
                        .monospacedDigit()
                    ProgressView(value: fraction)
                        .tint(fraction > 0.9 ? .orange : .brand)
                        .accessibilityLabel(Text(tr("Espaço usado", "Space used", "Espacio usado")))
                }
                .padding(Space.m)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.primary.opacity(0.05),
                            in: RoundedRectangle(cornerRadius: Radius.panel, style: .continuous))
            }
        }
        // Read again after a scan and after anything goes to the Trash (each one shows a toast).
        .onAppear { space.refresh() }
        .onChange(of: model.lastScan) { space.refresh() }
        .onChange(of: model.toast) { space.refresh() }
    }
}
