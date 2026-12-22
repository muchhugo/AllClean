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
    /// Like "1 cache" or "12 caches".
    private var cachesCount: String { Removal.Noun.caches.counted(model.safeCaches.count) }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            if confirming {
                Text(Removal.isPermanent
                     ? tr("Apagar \(cachesCount) (\(Fmt.bytes(safeSize))) para sempre? Os apps criam de novo quando precisarem.",
                          "Delete \(cachesCount) (\(Fmt.bytes(safeSize))) for good? Apps recreate them when needed.",
                          "¿Borrar \(cachesCount) (\(Fmt.bytes(safeSize))) para siempre? Las apps las vuelven a crear cuando las necesitan.")
                     : tr("Mover \(cachesCount) (\(Fmt.bytes(safeSize))) para a Lixeira? Os apps criam de novo quando precisarem.",
                          "Move \(cachesCount) (\(Fmt.bytes(safeSize))) to the Trash? Apps recreate them when needed.",
                          "¿Mover \(cachesCount) (\(Fmt.bytes(safeSize))) a la Papelera? Las apps las vuelven a crear cuando las necesitan."))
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
                    // A scan may have started after the question showed up.
                    .disabled(!model.canClean || model.safeCaches.isEmpty)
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
                .disabled(model.safeCaches.isEmpty || !model.canClean)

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

/// "Can be freed" with the big number, cleanup and review groups together, how much of it
/// needs a look first, and the scan state under it.
struct QuickSummary: View {
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared

    private var waiting: Bool { model.neverScanned || (model.isScanning && model.items.isEmpty) }

    var body: some View {
        let freeable = FreeableSpace.current
        VStack(alignment: .leading, spacing: Space.xs) {
            Text(tr("Dá pra liberar", "Can be freed", "Puedes liberar"))
                .font(.caption)
                .foregroundStyle(.secondary)
            Text(waiting ? "…" : Fmt.bytes(freeable.total))
                .font(.system(size: 30, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .foregroundStyle(Color.brand)
            if !waiting && freeable.reviewTotal > 0 {
                Text(tr("\(Fmt.bytes(freeable.cleanup)) de limpeza · \(Fmt.bytes(freeable.reviewTotal)) para revisar",
                        "\(Fmt.bytes(freeable.cleanup)) of cleanup · \(Fmt.bytes(freeable.reviewTotal)) to review",
                        "\(Fmt.bytes(freeable.cleanup)) de limpieza · \(Fmt.bytes(freeable.reviewTotal)) para revisar"))
                    .font(.caption.weight(.medium))
                    .monospacedDigit()
            }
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
