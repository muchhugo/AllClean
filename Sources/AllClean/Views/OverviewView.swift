import SwiftUI

struct OverviewView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel

    private var largestCategory: Int64 {
        CleanCategory.allCases.map { model.total(in: $0) }.max() ?? 0
    }

    /// Before the first scan the start card sits in the middle of the window.
    private var showsWelcome: Bool { model.neverScanned && !model.isScanning }

    var body: some View {
        GeometryReader { window in
            ScrollView {
                content
                    .padding(Space.xxl)
                    .frame(maxWidth: 820)
                    // Centered across the window, so both sides keep the same margin.
                    .frame(maxWidth: .infinity, minHeight: showsWelcome ? window.size.height : nil)
            }
        }
        .navigationTitle(tr("Visão geral", "Overview", "Visión general"))
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            summary
            if model.scanFailed && !model.isScanning {
                Notice(symbol: "exclamationmark.triangle",
                       text: tr("A análise não terminou. Tente de novo; se continuar, abra uma issue no GitHub do projeto.",
                                "The scan didn't finish. Try again; if it keeps happening, open an issue on the project's GitHub.",
                                "El análisis no terminó. Inténtalo de nuevo; si sigue pasando, abre un issue en el GitHub del proyecto."),
                       action: tr("Analisar de novo", "Scan again", "Analizar de nuevo")) { model.scan() }
            }
            if !model.hasFullDiskAccess && !model.isScanning {
                Notice(symbol: "lock",
                       text: tr("Sem Acesso Total ao Disco, o AllClean não vê os caches do Safari, do Mail e de alguns apps.",
                                "Without Full Disk Access, AllClean can't see Safari, Mail and some app caches.",
                                "Sin acceso total al disco, AllClean no ve las cachés de Safari, de Mail ni de algunas apps."),
                       action: tr("Abrir Ajustes", "Open Settings", "Abrir Ajustes")) {
                    model.openFullDiskAccessSettings()
                }
            }
            if !showsWelcome {
                categories
            }
        }
    }

    @ViewBuilder
    private var summary: some View {
        if showsWelcome {
            welcome
        } else {
            results
        }
    }

    /// First screen, before any scan: what AllClean does and one button.
    private var welcome: some View {
        HStack(alignment: .center, spacing: Space.xl) {
            BrandTile(size: 88)
            VStack(alignment: .leading, spacing: Space.s) {
                Text(tr("Encontre o que você pode mover à Lixeira", "Find what you can move to the Trash",
                        "Encuentra lo que puedes mover a la Papelera"))
                    .font(.title2.weight(.semibold))
                    .fixedSize(horizontal: false, vertical: true)
                Text(tr("O AllClean olha caches, restos de apps, pastas de projetos e Downloads. Nada é removido sem a sua confirmação.",
                        "AllClean looks at caches, app leftovers, project folders and Downloads. Nothing is removed without your confirmation.",
                        "AllClean revisa cachés, restos de apps, carpetas de proyectos y Descargas. No se elimina nada sin tu confirmación."))
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                scanButton
                    .padding(.top, Space.s)
            }
        }
        .padding(Space.xl)
        .frame(maxWidth: .infinity, alignment: .leading)
        .brandPanel()
    }

    private var results: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(model.isScanning ? tr("Analisando", "Scanning", "Analizando")
                                  : tr("Espaço que dá para liberar", "Space you can free", "Espacio que puedes liberar"))
                .font(.subheadline.weight(.medium))
                .foregroundStyle(.secondary)
            if model.isScanning {
                HStack(spacing: Space.m) {
                    ProgressView().controlSize(.small)
                    Text(model.progressText.isEmpty ? tr("Começando…", "Starting…", "Empezando…") : model.progressText)
                        .font(.callout.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                .frame(height: 56, alignment: .leading)
                .accessibilityElement(children: .combine)
            } else {
                Text(Fmt.bytes(model.total))
                    .font(.system(size: 48, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(Color.brand)
                    .contentTransition(.numericText())
                    .accessibilityLabel(Text(tr("\(Fmt.bytes(model.total)) para liberar",
                                                "\(Fmt.bytes(model.total)) can be freed",
                                                "\(Fmt.bytes(model.total)) para liberar")))
            }
            HStack(spacing: Space.m) {
                if model.isScanning {
                    Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) { model.cancelScan() }
                        .secondaryButton()
                        .controlSize(.large)
                        .keyboardShortcut(.cancelAction)
                } else {
                    scanButton
                }
                if let last = model.lastScan, !model.isScanning {
                    Text(tr("Última análise \(Fmt.relative(last)), em \(model.lastScanSeconds) s.",
                            "Last scan \(Fmt.relative(last)), took \(model.lastScanSeconds) s.",
                            "Último análisis \(Fmt.relative(last)), en \(model.lastScanSeconds) s."))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.top, Space.xs)
            Text(tr("Nada sai sem você escolher. O que você marcar vai para a Lixeira.",
                    "Nothing leaves unless you choose it. What you check goes to the Trash.",
                    "No se va nada sin que lo elijas. Lo que marques va a la Papelera."))
                .font(.callout)
                .foregroundStyle(.secondary)
        }
        .padding(Space.xl)
        .frame(maxWidth: .infinity, alignment: .leading)
        .brandPanel()
    }

    private var scanButton: some View {
        Button {
            model.scan()
        } label: {
            Label(model.neverScanned ? tr("Analisar o Mac", "Scan this Mac", "Analizar este Mac")
                                     : tr("Analisar de novo", "Scan again", "Analizar de nuevo"),
                  systemImage: "magnifyingglass")
                .padding(.horizontal, Space.xs)
        }
        .primaryButton()
        .controlSize(.large)
        .keyboardShortcut("r", modifiers: .command)
    }

    private var categories: some View {
        VStack(spacing: 0) {
            ForEach(Array(CleanCategory.allCases.enumerated()), id: \.element) { index, category in
                if index > 0 { Divider().padding(.leading, 44) }
                CategoryRow(category: category,
                            size: model.total(in: category),
                            count: model.items(in: category).count,
                            scale: largestCategory,
                            scanning: model.isScanning) {
                    selection = .category(category)
                }
            }
        }
        .panel()
    }
}

private struct CategoryRow: View {
    let category: CleanCategory
    let size: Int64
    let count: Int
    let scale: Int64
    let scanning: Bool
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            HStack(spacing: Space.m) {
                Image(systemName: category.symbol)
                    .font(.body)
                    .foregroundStyle(Color.brand)
                    .frame(width: 20)
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(category.title).font(.body.weight(.medium))
                        Spacer()
                        Text(trailing)
                            .font(.callout)
                            .foregroundStyle(size > 0 ? Color.primary : Color.secondary)
                            .monospacedDigit()
                    }
                    Text(category.subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                    ShareBar(value: size, scale: scale)
                        .padding(.top, 2)
                }
                Image(systemName: "chevron.right")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
            .padding(.horizontal, Space.l)
            .padding(.vertical, Space.m)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint(Text(tr("Abre a lista de itens", "Opens the item list", "Abre la lista de elementos")))
    }

    private var trailing: String {
        if scanning && size == 0 { return "…" }
        if count == 0 { return tr("Nada encontrado", "Nothing found", "No se encontró nada") }
        return tr("\(Fmt.bytes(size)) · \(count) \(count == 1 ? "item" : "itens")",
                  "\(Fmt.bytes(size)) · \(count) \(count == 1 ? "item" : "items")",
                  "\(Fmt.bytes(size)) · \(count) \(count == 1 ? "elemento" : "elementos")")
    }
}

/// A one-line message with an action, for things the user can fix.
struct Notice: View {
    let symbol: String
    let text: String
    let action: String
    let perform: () -> Void

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: symbol).foregroundStyle(.secondary)
            Text(text)
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: Space.m)
            Button(action, action: perform)
                .secondaryButton()
        }
        .padding(Space.m)
        .panel()
    }
}
