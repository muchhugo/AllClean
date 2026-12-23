import AppKit
import SwiftUI

struct MenuBarView: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.openWindow) private var openWindow

    private var categories: [(CleanCategory, Int64)] {
        CleanCategory.spaceCategories.map { ($0, model.total(in: $0)) }.filter { $0.1 > 0 }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.s) {
                BrandTile(size: 20)
                Text("AllClean").font(.headline)
            }
            .accessibilityElement(children: .combine)
            QuickSummary()

            if !categories.isEmpty {
                let scale = categories.map(\.1).max() ?? 0
                VStack(spacing: Space.s) {
                    ForEach(categories, id: \.0) { category, size in
                        VStack(alignment: .leading, spacing: Space.xs) {
                            HStack {
                                Text(category.title)
                                Spacer()
                                Text(Fmt.bytes(size)).monospacedDigit().foregroundStyle(.secondary)
                            }
                            .font(.callout)
                            ShareBar(value: size, scale: scale)
                        }
                    }
                }
            }

            QuickActions()

            Divider()

            HStack(spacing: Space.m) {
                if model.isBusy {
                    Button(tr("Cancelar análise", "Cancel scan", "Cancelar análisis")) { model.cancelScan() }
                } else {
                    Button(model.neverScanned ? tr("Analisar", "Scan", "Analizar")
                                              : tr("Analisar de novo", "Scan again", "Analizar de nuevo")) {
                        model.scan()
                    }
                }
                Spacer()
                Button(tr("Sair", "Quit", "Salir")) { NSApp.terminate(nil) }
                    .keyboardShortcut("q")
            }
            .buttonStyle(.link)
            .font(.callout)
        }
        .padding(Space.l)
        .frame(width: 320)
        .onAppear { MainWindow.opener = openWindow }
    }
}
