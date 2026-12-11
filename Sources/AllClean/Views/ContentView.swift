import SwiftUI

enum SidebarItem: Hashable {
    case overview
    case category(CleanCategory)
    case tool(Tool)
    case protection
}

/// For the build's smoke test: opens the pages named in ALLCLEAN_TEST_PAGES one after
/// another, a few seconds apart, the way clicks in the sidebar would.
@MainActor
enum SmokeTour {
    static func walk(_ open: (SidebarItem) -> Void) async {
        guard let list = ProcessInfo.processInfo.environment["ALLCLEAN_TEST_PAGES"] else { return }
        for name in list.split(separator: ",").map(String.init) {
            guard let page = page(named: name) else { continue }
            try? await Task.sleep(for: .seconds(3))
            open(page)
            NSLog("AllClean opened page %@", name)
        }
    }

    private static func page(named name: String) -> SidebarItem? {
        if name == "overview" { return .overview }
        if name == "protection" { return .protection }
        if let tool = Tool(rawValue: name) { return .tool(tool) }
        if let category = CleanCategory(rawValue: name) { return .category(category) }
        return nil
    }
}

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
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
                ToolbarItem(placement: .primaryAction) {
                    if model.isScanning {
                        Button {
                            model.cancelScan()
                        } label: {
                            Label(tr("Cancelar análise", "Cancel scan"), systemImage: "xmark")
                        }
                        .help(tr("Cancelar análise", "Cancel scan"))
                    } else {
                        Button {
                            model.scan()
                        } label: {
                            Label(tr("Analisar", "Scan"), systemImage: "arrow.clockwise")
                        }
                        .help(tr("Analisar (⌘R)", "Scan (⌘R)"))
                    }
                }
            }
        }
        .overlay(alignment: .bottom) {
            if let toast = model.toast {
                Text(toast)
                    .font(.callout)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, Space.l)
                    .padding(.vertical, Space.m)
                    .frame(maxWidth: 520)
                    .floatingSurface()
                    .padding(.bottom, 96)
                    .transition(.opacity)
                    .accessibilityAddTraits(.isStaticText)
            }
        }
        .animation(.easeOut(duration: 0.2), value: model.toast)
        .onAppear { MainWindow.opener = openWindow }
        .task { await SmokeTour.walk { selection = $0 } }
        .task(id: model.toast) {
            guard model.toast != nil else { return }
            try? await Task.sleep(for: .seconds(5))
            model.toast = nil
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
        case .tool(.uninstaller):
            UninstallerView()
        case .tool(.largeFiles):
            LargeFilesView()
        case .protection:
            ProtectionSettings()
                .navigationTitle(tr("Nunca apagar", "Never delete"))
        }
    }
}

struct SidebarView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel

    var body: some View {
        List(selection: $selection) {
            row(.overview, title: tr("Visão geral", "Overview"), symbol: "gauge.with.dots.needle.33percent",
                size: model.total)
            Section(tr("Limpeza", "Cleanup")) {
                ForEach(CleanCategory.allCases) { category in
                    row(.category(category), title: category.title, symbol: category.symbol,
                        size: model.total(in: category))
                }
            }
            Section(tr("Ferramentas", "Tools")) {
                ForEach(Tool.allCases) { tool in
                    Label(tool.title, systemImage: tool.symbol).tag(SidebarItem.tool(tool))
                }
            }
            Section(tr("Proteção", "Protection")) {
                Label(tr("Nunca apagar", "Never delete"), systemImage: "lock.shield")
                    .tag(SidebarItem.protection)
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .top) {
            HStack(spacing: Space.s) {
                BrandTile(size: 26)
                Text("AllClean")
                    .font(.headline)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.l)
            .padding(.bottom, Space.xs)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
        }
        .safeAreaInset(edge: .bottom) {
            DiskUsage()
                .padding(Space.m)
        }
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

struct DiskUsage: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var space = DiskSpace.shared

    var body: some View {
        Group {
            if let usage = space.usage {
                let used = usage.total - usage.free
                let fraction = Double(used) / Double(max(usage.total, 1))
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(tr("Disco", "Disk")).font(.caption).foregroundStyle(.secondary)
                    Text(tr("\(Fmt.bytes(usage.free)) livres de \(Fmt.bytes(usage.total))",
                            "\(Fmt.bytes(usage.free)) free of \(Fmt.bytes(usage.total))"))
                        .font(.callout)
                        .monospacedDigit()
                    ProgressView(value: fraction)
                        .tint(fraction > 0.9 ? .orange : .brand)
                        .accessibilityLabel(Text(tr("Espaço usado", "Space used")))
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        // Read again after a scan and after anything goes to the Trash (each one shows a toast).
        .onAppear { space.refresh() }
        .onChange(of: model.lastScan) { space.refresh() }
        .onChange(of: model.toast) { space.refresh() }
    }
}
