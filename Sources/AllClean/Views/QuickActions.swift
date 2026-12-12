import AppKit
import SwiftUI

/// Brings the main window forward, reopening it if it was closed.
@MainActor
enum MainWindow {
    /// Set by any SwiftUI view that has the scene's openWindow action.
    static var opener: OpenWindowAction?

    static func show() {
        NSApp.activate(ignoringOtherApps: true)
        if let window = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("main") == true }) {
            window.makeKeyAndOrderFront(nil)
        } else {
            opener?(id: "main")
        }
    }
}

/// The short version of the app, shared by the menu bar and the notch:
/// total, safe caches with a confirmation step, open the window, scan.
struct QuickActions: View {
    @EnvironmentObject private var model: AppModel
    @State private var confirming = false

    private var safeSize: Int64 { model.safeCaches.reduce(0) { $0 + $1.size } }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            if confirming {
                Text(Removal.isPermanent
                     ? tr("Apagar \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) para sempre? Os apps criam de novo quando precisarem.",
                          "Delete \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) for good? Apps recreate them when needed.",
                          "¿Borrar \(model.safeCaches.count) cachés (\(Fmt.bytes(safeSize))) para siempre? Las apps las vuelven a crear cuando las necesitan.")
                     : tr("Mover \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) para a Lixeira? Os apps criam de novo quando precisarem.",
                          "Move \(model.safeCaches.count) caches (\(Fmt.bytes(safeSize))) to the Trash? Apps recreate them when needed.",
                          "¿Mover \(model.safeCaches.count) cachés (\(Fmt.bytes(safeSize))) a la Papelera? Las apps las vuelven a crear cuando las necesitan."))
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button(tr("Cancelar", "Cancel", "Cancelar")) { confirming = false }
                        .secondaryButton()
                        .keyboardShortcut(.cancelAction)
                    Spacer()
                    Button(Removal.shortButton) {
                        model.moveToTrash(model.safeCaches)
                        confirming = false
                    }
                    .primaryButton()
                }
            } else {
                Button {
                    confirming = true
                } label: {
                    Text(model.safeCaches.isEmpty
                         ? tr("Nenhum cache seguro para limpar", "No safe caches to clean",
                              "No hay cachés seguras para limpiar")
                         : tr("Limpar os caches seguros (\(Fmt.bytes(safeSize)))…",
                              "Clean safe caches (\(Fmt.bytes(safeSize)))…",
                              "Limpiar las cachés seguras (\(Fmt.bytes(safeSize)))…"))
                        .frame(maxWidth: .infinity)
                }
                .primaryButton()
                .disabled(model.safeCaches.isEmpty || model.isScanning)

                Button {
                    MainWindow.show()
                } label: {
                    Text(tr("Abrir o AllClean", "Open AllClean", "Abrir AllClean")).frame(maxWidth: .infinity)
                }
                .secondaryButton()
            }
        }
        .controlSize(.large)
    }
}

/// "Can be freed" with the big number, and the scan state under it.
struct QuickSummary: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(tr("Dá pra liberar", "Can be freed", "Puedes liberar"))
                .font(.caption)
                .foregroundStyle(.secondary)
            Text(model.neverScanned || (model.isScanning && model.items.isEmpty) ? "…" : Fmt.bytes(model.total))
                .font(.system(size: 30, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .foregroundStyle(Color.brand)
            Group {
                if model.isScanning {
                    Text(model.progressText.isEmpty ? tr("Procurando…", "Looking…", "Buscando…") : model.progressText)
                        .lineLimit(1)
                        .truncationMode(.middle)
                } else if model.scanFailed {
                    Text(tr("A última análise falhou. Tente de novo.", "The last scan failed. Try again.",
                            "El último análisis falló. Inténtalo de nuevo."))
                } else if let last = model.lastScan {
                    Text(tr("Última análise \(Fmt.relative(last))", "Last scan \(Fmt.relative(last))",
                            "Último análisis \(Fmt.relative(last))"))
                } else {
                    Text(tr("Ainda sem análise.", "Not scanned yet.", "Aún sin analizar."))
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .accessibilityElement(children: .combine)
    }
}
