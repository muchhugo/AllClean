import SwiftUI

enum SidebarItem: Hashable {
    case overview
    case category(CleanCategory)
    case exceptions
}

struct ContentView: View {
    @EnvironmentObject private var model: AppModel
    @State private var selection: SidebarItem? = .overview

    var body: some View {
        NavigationSplitView {
            SidebarView(selection: $selection)
                .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 300)
        } detail: {
            detail
                .toolbar {
                    ToolbarItem(placement: .primaryAction) {
                        Button {
                            model.scan()
                        } label: {
                            Label(tr("Varrer de novo", "Scan again"), systemImage: "arrow.clockwise")
                        }
                        .disabled(model.isScanning)
                        .help(tr("Procurar de novo", "Look again"))
                    }
                }
        }
        .overlay(alignment: .top) {
            if let toast = model.toast {
                Text(toast)
                    .font(.callout.weight(.medium))
                    .padding(.horizontal, 18)
                    .padding(.vertical, 10)
                    .glassCapsule()
                    .padding(.top, 14)
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
        }
        .animation(.spring(duration: 0.35), value: model.toast)
        .task(id: model.toast) {
            guard model.toast != nil else { return }
            try? await Task.sleep(for: .seconds(4))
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
        case .exceptions:
            ExceptionsView()
        }
    }
}

struct SidebarView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel

    var body: some View {
        List(selection: $selection) {
            Section {
                row(.overview, title: tr("Visão geral", "Overview"), symbol: "square.grid.2x2", size: model.total)
                ForEach(CleanCategory.allCases) { category in
                    row(.category(category), title: category.title, symbol: category.symbol,
                        size: model.total(in: category))
                }
            }
            Section {
                Label(tr("Nunca apagar", "Never delete"), systemImage: "checkmark.shield")
                    .tag(SidebarItem.exceptions)
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .bottom) {
            DiskUsageCard()
                .padding(12)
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

struct DiskUsageCard: View {
    @EnvironmentObject private var model: AppModel

    private var usage: (used: Int64, total: Int64)? {
        let url = URL(fileURLWithPath: "/")
        guard let v = try? url.resourceValues(forKeys: [.volumeTotalCapacityKey,
                                                        .volumeAvailableCapacityForImportantUsageKey]),
              let total = v.volumeTotalCapacity,
              let free = v.volumeAvailableCapacityForImportantUsage else { return nil }
        return (Int64(total) - free, Int64(total))
    }

    var body: some View {
        if let usage {
            let fraction = Double(usage.used) / Double(max(usage.total, 1))
            VStack(alignment: .leading, spacing: 6) {
                Text("Macintosh HD").font(.caption).foregroundStyle(.secondary)
                Text(tr("\(Fmt.bytes(usage.used)) de \(Fmt.bytes(usage.total)) usados",
                        "\(Fmt.bytes(usage.used)) of \(Fmt.bytes(usage.total)) used"))
                    .font(.callout)
                ProgressView(value: fraction)
                    .tint(fraction > 0.85 ? .orange : .brandDeep)
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassCard(cornerRadius: 14)
            .id(model.lastScan)
        }
    }
}
