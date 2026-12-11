import SwiftUI

struct OverviewView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel

    private let columns = [GridItem(.adaptive(minimum: 230), spacing: 14)]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                header

                if !model.hasFullDiskAccess && !model.isScanning {
                    fullDiskAccessBanner
                }

                LazyVGrid(columns: columns, spacing: 14) {
                    ForEach(CleanCategory.allCases) { category in
                        CategoryCard(category: category,
                                     size: model.total(in: category),
                                     count: model.items(in: category).count) {
                            selection = .category(category)
                        }
                    }
                }
            }
            .padding(32)
        }
        .navigationTitle(tr("Visão geral", "Overview"))
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 36) {
            UsageRing(parts: CleanCategory.allCases.map { ($0.tint, model.total(in: $0)) },
                      total: model.total,
                      scanning: model.isScanning)

            VStack(alignment: .leading, spacing: 12) {
                if model.isScanning {
                    Text(tr("Procurando o que dá pra apagar…", "Looking for things you can delete…"))
                        .font(.system(size: 26, weight: .bold))
                    Text(model.progressText)
                        .font(.callout.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                } else if model.total > 0 {
                    Text(tr("Seu Mac tem \(Fmt.bytes(model.total)) que você pode apagar",
                            "Your Mac has \(Fmt.bytes(model.total)) you could delete"))
                        .font(.system(size: 26, weight: .bold))
                        .fixedSize(horizontal: false, vertical: true)
                    Text(tr("Nada sai sem você escolher. O que você marcar vai para a Lixeira, e o que está em Nunca apagar fica fora da busca.",
                            "Nothing goes unless you pick it. What you check goes to the Trash, and anything in Never delete is skipped."))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: 520, alignment: .leading)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    Text(tr("Tudo limpo por aqui", "All clean here"))
                        .font(.system(size: 26, weight: .bold))
                    Text(tr("Não achei nada grande pra apagar.", "Nothing big to delete."))
                        .foregroundStyle(.secondary)
                }

                HStack(spacing: 10) {
                    if let biggest = CleanCategory.allCases.max(by: { model.total(in: $0) < model.total(in: $1) }),
                       model.total(in: biggest) > 0 {
                        Button {
                            selection = .category(biggest)
                        } label: {
                            Text(tr("Revisar e limpar", "Review and clean")).padding(.horizontal, 6)
                        }
                        .primaryButton()
                        .controlSize(.large)
                    }
                    Button {
                        model.scan()
                    } label: {
                        Text(tr("Varrer de novo", "Scan again")).padding(.horizontal, 6)
                    }
                    .secondaryButton()
                    .controlSize(.large)
                    .disabled(model.isScanning)
                }
                .padding(.top, 4)

                if let last = model.lastScan, !model.isScanning {
                    Text(tr("Última varredura \(Fmt.relative(last)), levou \(model.lastScanSeconds) s",
                            "Last scan \(Fmt.relative(last)), took \(model.lastScanSeconds) s"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
        }
    }

    private var fullDiskAccessBanner: some View {
        HStack(spacing: 14) {
            Image(systemName: "lock.shield")
                .font(.title2)
                .foregroundStyle(.orange)
            VStack(alignment: .leading, spacing: 2) {
                Text(tr("Algumas pastas ficaram de fora", "Some folders were skipped"))
                    .font(.headline)
                Text(tr("Para achar o cache do Safari e pastas de apps removidos, libere o Acesso Total ao Disco para o AllClean.",
                        "To find Safari's cache and folders from removed apps, give AllClean Full Disk Access."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer()
            Button(tr("Abrir Ajustes", "Open Settings")) { model.openFullDiskAccessSettings() }
                .secondaryButton()
        }
        .padding(16)
        .glassCard()
    }
}

struct UsageRing: View {
    let parts: [(Color, Int64)]
    let total: Int64
    let scanning: Bool

    private struct Segment: Identifiable {
        let id: Int
        let color: Color
        let start: Double
        let end: Double
    }

    private var segments: [Segment] {
        guard total > 0 else { return [] }
        var result: [Segment] = []
        var start = 0.0
        for (index, part) in parts.enumerated() where part.1 > 0 {
            let end = start + Double(part.1) / Double(total)
            result.append(Segment(id: index, color: part.0, start: start, end: min(end, 1)))
            start = end
        }
        return result
    }

    var body: some View {
        ZStack {
            Circle()
                .stroke(.quaternary, lineWidth: 22)
            ForEach(segments) { s in
                Circle()
                    .trim(from: s.start, to: s.end)
                    .stroke(s.color, style: StrokeStyle(lineWidth: 22, lineCap: .butt))
                    .rotationEffect(.degrees(-90))
            }
            VStack(spacing: 2) {
                if scanning {
                    ProgressView().controlSize(.large)
                } else {
                    Text(Fmt.bytes(total))
                        .font(.system(size: 30, weight: .bold))
                        .monospacedDigit()
                        .minimumScaleFactor(0.6)
                    Text(tr("dá pra liberar", "can be freed"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(30)
        }
        .frame(width: 200, height: 200)
        .animation(.easeInOut(duration: 0.4), value: total)
    }
}

struct CategoryCard: View {
    let category: CleanCategory
    let size: Int64
    let count: Int
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Label(category.title, systemImage: category.symbol)
                        .font(.headline)
                        .foregroundStyle(.primary)
                    Spacer()
                    Text(size > 0 ? Fmt.bytes(size) : "—")
                        .font(.title3.weight(.bold))
                        .monospacedDigit()
                        .foregroundStyle(size > 0 ? category.tint : .secondary)
                }
                Text(category.subtitle)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                Text(count == 1 ? tr("1 item", "1 item") : tr("\(count) itens", "\(count) items"))
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
            .padding(16)
            .frame(maxWidth: .infinity, minHeight: 120, alignment: .topLeading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .glassCard()
    }
}
