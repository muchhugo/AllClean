import AppKit
import SwiftUI

struct MenuBarView: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.openWindow) private var openWindow
    @State private var confirming = false

    private var safeSize: Int64 { model.safeCaches.reduce(0) { $0 + $1.size } }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 0) {
                Text(tr("Dá pra liberar", "Can be freed"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text(Fmt.bytes(model.total))
                    .font(.system(size: 32, weight: .bold))
                    .monospacedDigit()
            }

            StackedBar(parts: CleanCategory.allCases.map { ($0.tint, model.total(in: $0)) })
                .frame(height: 8)

            VStack(spacing: 7) {
                ForEach(CleanCategory.allCases) { category in
                    let size = model.total(in: category)
                    if size > 0 {
                        HStack {
                            Circle().fill(category.tint).frame(width: 8, height: 8)
                            Text(category.title)
                            Spacer()
                            Text(Fmt.bytes(size)).fontWeight(.semibold).monospacedDigit()
                        }
                        .font(.callout)
                    }
                }
            }

            Divider()

            if confirming {
                Text(tr("Mover \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) para a Lixeira? Os apps criam de novo quando precisarem.",
                        "Move \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) to the Trash? Apps recreate them when needed."))
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button(tr("Cancelar", "Cancel")) { confirming = false }
                        .secondaryButton()
                    Spacer()
                    Button(tr("Mover para a Lixeira", "Move to Trash")) {
                        model.moveToTrash(model.safeCaches)
                        confirming = false
                    }
                    .primaryButton()
                }
                .controlSize(.large)
            } else {
                Button {
                    confirming = true
                } label: {
                    Text(tr("Limpar só os caches seguros", "Clean safe caches only"))
                        .frame(maxWidth: .infinity)
                }
                .primaryButton()
                .controlSize(.large)
                .disabled(model.safeCaches.isEmpty || model.isScanning)
            }

            Button {
                openWindow(id: "main")
                NSApp.activate(ignoringOtherApps: true)
            } label: {
                Text(tr("Abrir o AllClean", "Open AllClean"))
                    .frame(maxWidth: .infinity)
            }
            .secondaryButton()
            .controlSize(.large)

            HStack(spacing: 10) {
                if model.isScanning {
                    ProgressView().controlSize(.small)
                    Text(tr("Procurando…", "Looking…"))
                } else if let last = model.lastScan {
                    Text(tr("Última varredura \(Fmt.relative(last))", "Last scan \(Fmt.relative(last))"))
                }
                Spacer()
                Button(tr("Varrer", "Scan")) { model.scan() }
                    .buttonStyle(.link)
                    .disabled(model.isScanning)
                Button(tr("Sair", "Quit")) { NSApp.terminate(nil) }
                    .buttonStyle(.link)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(18)
        .frame(width: 320)
    }
}

struct StackedBar: View {
    let parts: [(Color, Int64)]

    var body: some View {
        GeometryReader { geo in
            let total = max(parts.reduce(0) { $0 + $1.1 }, 1)
            HStack(spacing: 2) {
                ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                    if part.1 > 0 {
                        Rectangle()
                            .fill(part.0)
                            .frame(width: max(2, (geo.size.width - 12) * CGFloat(part.1) / CGFloat(total)))
                    }
                }
            }
            .clipShape(Capsule())
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Capsule().fill(.quaternary))
        }
    }
}
