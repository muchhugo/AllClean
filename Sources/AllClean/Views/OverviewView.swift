import SwiftUI

/// The first page. Before a scan and while one runs, the brush orb sits in the middle of the
/// window; afterwards the page shows what can be freed, a chart by kind and a card for each kind.
struct OverviewView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel
    // The review groups' lists, so the total grows as each group finishes.
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared
    @State private var confirmingSafeCaches = false
    /// The kind under the pointer, in the chart or on its card; both light up together.
    @State private var highlighted: CleanCategory?

    /// Before the first scan, and during any scan, the orb is the whole page.
    private var centered: Bool { model.isScanning || model.neverScanned }

    private var safeSize: Int64 { model.safeCaches.reduce(0) { $0 + $1.size } }

    var body: some View {
        GeometryReader { window in
            ScrollView {
                VStack(spacing: Space.xl) {
                    if model.isScanning {
                        scanning
                    } else if model.neverScanned {
                        welcome
                    } else {
                        results
                    }
                    notices
                    if !centered {
                        StatRow(selection: $selection)
                        CardGrid(selection: $selection, highlighted: $highlighted)
                    }
                }
                .padding(Space.xxl)
                .frame(maxWidth: 880)
                // Centered across the window, so both sides keep the same margin.
                .frame(maxWidth: .infinity, minHeight: centered ? window.size.height : nil)
            }
        }
        .background(alignment: .top) { Backdrop() }
        .animation(.smooth(duration: 0.35), value: model.isScanning)
        .navigationTitle(tr("Visão geral", "Overview", "Visión general"))
        .confirmationDialog(
            Removal.confirmTitle(count: model.safeCaches.count, noun: .caches),
            isPresented: $confirmingSafeCaches, titleVisibility: .visible
        ) {
            Button(Removal.confirmButton(size: safeSize), role: Removal.confirmRole) {
                model.moveToTrash(model.safeCaches)
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(Removal.isPermanent
                 ? tr("Os apps criam esses caches de novo quando precisarem. Eles são apagados sem passar pela Lixeira.",
                      "Apps build these caches again when they need them. They are deleted without going to the Trash.",
                      "Las apps vuelven a crear estas cachés cuando las necesitan. Se borran sin pasar por la Papelera.")
                 : tr("Os apps criam esses caches de novo quando precisarem. Você pode restaurar tudo pelo Finder.",
                      "Apps build these caches again when they need them. You can restore everything from the Finder.",
                      "Las apps vuelven a crear estas cachés cuando las necesitan. Puedes restaurarlo todo desde el Finder."))
        }
    }

    // MARK: - Before the first scan

    private var welcome: some View {
        VStack(spacing: Space.l) {
            ScanOrb(scanning: false, size: 132)
            VStack(spacing: Space.s) {
                Text(tr("Deixe o seu Mac leve de novo", "Make your Mac feel light again",
                        "Deja tu Mac ligero otra vez"))
                    .font(.system(size: Tokens.Typography.title, weight: .semibold))
                    .multilineTextAlignment(.center)
                Text(tr("O AllClean procura caches, restos de apps, pastas de projetos, arquivos grandes e duplicados. Nada é removido sem a sua confirmação.",
                        "AllClean looks for caches, app leftovers, project folders, large files and duplicates. Nothing is removed without your confirmation.",
                        "AllClean busca cachés, restos de apps, carpetas de proyectos, archivos grandes y duplicados. No se elimina nada sin tu confirmación."))
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 500)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ScanModeChooser()
                .padding(.top, Space.s)
            ScanButton(title: tr("Analisar o Mac", "Scan this Mac", "Analizar este Mac"))
            HStack(alignment: .top, spacing: Space.m) {
                Feature(symbol: "shippingbox",
                        title: tr("Caches e logs", "Caches and logs", "Cachés y registros"),
                        detail: tr("De apps, navegadores e ferramentas de IA.", "From apps, browsers and AI tools.",
                                   "De apps, navegadores y herramientas de IA."))
                Feature(symbol: "puzzlepiece.extension",
                        title: tr("Restos de apps", "App leftovers", "Restos de apps"),
                        detail: tr("Pastas de apps que você já apagou.", "Folders from apps you already deleted.",
                                   "Carpetas de apps que ya borraste."))
                Feature(symbol: "hammer",
                        title: tr("Projetos e Downloads", "Projects and Downloads", "Proyectos y Descargas"),
                        detail: tr("node_modules parados, Xcode e instaladores velhos.",
                                   "Idle node_modules, Xcode and old installers.",
                                   "node_modules sin uso, Xcode e instaladores viejos."))
            }
            .frame(maxWidth: 680)
            .padding(.top, Space.l)
        }
        .frame(maxWidth: .infinity)
    }

    // MARK: - While scanning

    private var scanning: some View {
        VStack(spacing: Space.l) {
            ScanOrb(scanning: true, size: 132)
            VStack(spacing: Space.s) {
                Text(tr("Analisando o seu Mac", "Scanning your Mac", "Analizando tu Mac"))
                    .font(.system(size: Tokens.Typography.title, weight: .semibold))
                Text(model.progressText.isEmpty ? tr("Começando…", "Starting…", "Empezando…") : model.progressText)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: 520)
                if let started = model.scanStarted {
                    TimelineView(.periodic(from: started, by: 1)) { context in
                        Text(Self.elapsed(from: started, to: context.date))
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(.tertiary)
                    }
                }
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) { model.cancelScan() }
                .secondaryButton()
                .controlSize(.large)
                .keyboardShortcut(.cancelAction)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .contain)
    }

    private static func elapsed(from start: Date, to now: Date) -> String {
        let seconds = max(0, Int(now.timeIntervalSince(start)))
        return String(format: "%d:%02d", seconds / 60, seconds % 60)
    }

    // MARK: - After a scan

    private var results: some View {
        let freeable = FreeableSpace.current
        return HStack(alignment: .center, spacing: Space.xxl) {
            Group {
                if model.isCleaning {
                    ScanOrb(scanning: false, cleaning: true, size: 80)
                        .transition(.opacity.combined(with: .scale(scale: 0.9)))
                } else {
                    CategoryRing(highlight: $highlighted, review: freeable.review, size: 168)
                        .transition(.opacity)
                }
            }
            .frame(width: 168, height: 168)
            .animation(.smooth(duration: 0.3), value: model.isCleaning)
            VStack(alignment: .leading, spacing: Space.s) {
                Text(freeable.total > 0 ? tr("Você pode liberar", "You can free", "Puedes liberar")
                                        : tr("Tudo limpo por aqui", "All clean here", "Todo limpio por aquí"))
                    .font(.headline)
                    .foregroundStyle(.secondary)
                Text(Fmt.bytes(freeable.total))
                    .font(.system(size: Tokens.Typography.hero, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(Color.brand)
                    .contentTransition(.numericText())
                    .animation(.smooth(duration: 0.4), value: freeable.total)
                    .accessibilityLabel(Text(tr("\(Fmt.bytes(freeable.total)) para liberar",
                                                "\(Fmt.bytes(freeable.total)) can be freed",
                                                "\(Fmt.bytes(freeable.total)) para liberar")))
                if freeable.reviewTotal > 0 {
                    FreeableSplit(freeable: freeable)
                }
                Text(summaryLine)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                ReviewProgressLine()
                HStack(spacing: Space.m) {
                    if !model.safeCaches.isEmpty || model.isCleaning {
                        Button {
                            confirmingSafeCaches = true
                        } label: {
                            if model.isCleaning {
                                Label(tr("Limpando…", "Cleaning…", "Limpiando…"), systemImage: "sparkles")
                            } else {
                                Label(tr("Limpar caches seguros (\(Fmt.bytes(safeSize)))…",
                                         "Clean safe caches (\(Fmt.bytes(safeSize)))…",
                                         "Limpiar cachés seguras (\(Fmt.bytes(safeSize)))…"),
                                      systemImage: "sparkles")
                            }
                        }
                        .primaryButton()
                        .controlSize(.large)
                        .disabled(!model.canClean)
                    }
                    ScanAgainButton()
                }
                .padding(.top, Space.s)
                CleanChosenButton()
                Text(Removal.isPermanent
                     ? tr("Modo permanente: os itens confirmados não passam pela Lixeira. Não dá para desfazer.",
                          "Permanent mode: confirmed items skip the Trash. This can’t be undone.",
                          "Modo permanente: los elementos confirmados no pasan por la papelera. No se puede deshacer.")
                     : tr("Os itens confirmados vão para a Lixeira. O espaço só é liberado ao esvaziá-la.",
                          "Confirmed items go to the Trash. Disk space is freed only when you empty it.",
                          "Los elementos confirmados van a la papelera. El espacio solo se libera al vaciarla."))
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
            Spacer(minLength: 0)
        }
        .padding(Space.xl)
        .frame(maxWidth: .infinity, alignment: .leading)
        .brandPanel()
    }

    /// What the last scan found, with its mode, so the person knows how far it looked.
    private var summaryLine: String {
        let count = model.items.filter { $0.category != .privacy }.count
        let kinds = CleanCategory.spaceCategories.filter { model.total(in: $0) > 0 }.count
        let when = model.lastScan.map { Fmt.relative($0) } ?? ""
        let scan = (model.lastScanMode ?? .quick).scanName
        if count == 0 {
            return tr("A \(scan) \(when) não achou caches nem lixo para limpar.",
                      "The \(scan) \(when) found no caches or junk to clean.",
                      "El \(scan) \(when) no encontró cachés ni basura que limpiar.")
        }
        let found = Removal.Noun.items.counted(count)
        let groups = Removal.Noun.groups.counted(kinds)
        return tr("\(found) em \(groups) · \(scan) \(when), em \(model.lastScanSeconds) s",
                  "\(found) in \(groups) · \(scan) \(when), in \(model.lastScanSeconds) s",
                  "\(found) en \(groups) · \(scan) \(when), en \(model.lastScanSeconds) s")
    }

    /// A failed scan leaves the last results on screen, so the notice says where they came from.
    private var failedScanText: String {
        let main = tr("A análise não terminou. Tente de novo; se continuar, abra uma issue no GitHub do projeto.",
                      "The scan didn't finish. Try again; if it keeps happening, open an issue on the project's GitHub.",
                      "El análisis no terminó. Inténtalo de nuevo; si sigue pasando, abre un issue en el GitHub del proyecto.")
        guard model.lastScan != nil else { return main }
        return main + " " + tr("Os resultados abaixo são da última análise que terminou.",
                               "The results below are from the last scan that finished.",
                               "Los resultados de abajo son del último análisis que terminó.")
    }

    @ViewBuilder
    private var notices: some View {
        if model.scanFailed && !model.isScanning {
            Notice(symbol: "exclamationmark.triangle",
                   text: failedScanText,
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
    }
}

/// One button for everything ticked in the cleanup categories. It asks first, listing each
/// category with its size. The review groups never join it: their files wait on their pages.
private struct CleanChosenButton: View {
    @EnvironmentObject private var model: AppModel
    @State private var confirming = false

    var body: some View {
        let chosen = model.chosenItems
        if !chosen.isEmpty {
            let size = chosen.reduce(Int64(0)) { $0 + $1.size }
            VStack(alignment: .leading, spacing: Space.xs) {
                Button {
                    confirming = true
                } label: {
                    Label(tr("Revisar e limpar o que está marcado (\(Fmt.bytes(size)))…",
                             "Review and clean what's ticked (\(Fmt.bytes(size)))…",
                             "Revisar y limpiar lo marcado (\(Fmt.bytes(size)))…"),
                          systemImage: "checklist")
                }
                .secondaryButton()
                .disabled(!model.canClean)
                Text(tr("Mostra cada grupo antes de limpar. Arquivos grandes, duplicados e apps ficam de fora.",
                        "Shows each group before cleaning. Large files, duplicates and apps stay out.",
                        "Muestra cada grupo antes de limpiar. Los archivos grandes, los duplicados y las apps quedan fuera."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .confirmationDialog(
                Removal.confirmTitle(count: chosen.count, noun: .items),
                isPresented: $confirming,
                titleVisibility: .visible
            ) {
                Button(Removal.confirmButton(size: size), role: Removal.confirmRole) {
                    model.moveToTrash(model.chosenItems)
                }
                Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
            } message: {
                Text(breakdown + "\n\n" + Removal.confirmMessage)
            }
        }
    }

    /// One line per category, like "Navegadores: 1,2 GB · 14 itens".
    private var breakdown: String {
        model.chosenByCategory
            .map { "\($0.category.title): \(Fmt.bytes($0.size)) · \(Removal.Noun.items.counted($0.count))" }
            .joined(separator: "\n")
    }
}

/// The big round button that starts the first scan, in the mode picked above it.
/// ⌘R comes from the app's Scan menu item, which runs the same mode.
private struct ScanButton: View {
    let title: String
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Button {
            model.scan()
        } label: {
            Label(title, systemImage: "magnifyingglass")
                .font(.headline)
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.xs)
        }
        .primaryButton()
        .controlSize(.extraLarge)
        .buttonBorderShape(.capsule)
    }
}

/// The three scan modes, above the first scan's button. The choice is remembered, and the
/// toolbar button and ⌘R run it again later.
private struct ScanModeChooser: View {
    @EnvironmentObject private var settings: SettingsStore

    var body: some View {
        VStack(spacing: Space.m) {
            Picker(tr("Tipo de análise", "Scan type", "Tipo de análisis"), selection: $settings.scanMode) {
                ForEach(ScanMode.allCases) { mode in
                    Text(mode.title).tag(mode)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            Text(settings.scanMode.detail)
                .font(.callout)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 460)
                .fixedSize(horizontal: false, vertical: true)
            if settings.scanMode == .custom {
                CustomGroupsPicker()
                    .padding(Space.m)
                    .panel()
            }
        }
    }
}

/// "Scan again" after a scan: a click runs the last mode, the arrow picks another one.
/// While the review groups still run, it turns into Cancel.
private struct ScanAgainButton: View {
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var settings: SettingsStore
    @State private var choosingGroups = false

    var body: some View {
        Group {
            if model.isReviewing {
                Button {
                    model.cancelScan()
                } label: {
                    Label(tr("Cancelar análise", "Cancel scan", "Cancelar análisis"), systemImage: "xmark")
                }
                .secondaryButton()
            } else {
                Menu {
                    ForEach(ScanMode.allCases) { mode in
                        Toggle(isOn: Binding(get: { settings.scanMode == mode }, set: { _ in run(mode) })) {
                            Text(mode == .custom ? mode.menuTitle + "…" : mode.menuTitle)
                        }
                    }
                } label: {
                    Label(tr("Analisar de novo", "Scan again", "Analizar de nuevo"), systemImage: "arrow.clockwise")
                } primaryAction: {
                    model.scan()
                }
                .menuStyle(.button)
                .secondaryButton()
                .fixedSize()
                .help(tr("Analisar de novo: \(settings.scanMode.scanName) (⌘R)",
                         "Scan again: \(settings.scanMode.scanName) (⌘R)",
                         "Analizar de nuevo: \(settings.scanMode.scanName) (⌘R)"))
            }
        }
        .controlSize(.large)
        .sheet(isPresented: $choosingGroups) { CustomScanSheet() }
    }

    /// The custom mode asks which groups first; the others start at once.
    private func run(_ mode: ScanMode) {
        if mode == .custom {
            choosingGroups = true
        } else {
            model.scan(mode: mode)
        }
    }
}

/// The review groups a custom scan adds, as checkboxes. The quick part always runs, so it
/// shows ticked and fixed.
struct CustomGroupsPicker: View {
    @ObservedObject private var settings = SettingsStore.shared

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Toggle(tr("Caches, lixo e restos de apps (sempre)", "Caches, junk and app leftovers (always)",
                      "Cachés, basura y restos de apps (siempre)"),
                   isOn: .constant(true))
                .disabled(true)
            ForEach(ReviewGroup.allCases) { group in
                Toggle(group.title, isOn: binding(for: group))
            }
        }
        .toggleStyle(.checkbox)
    }

    private func binding(for group: ReviewGroup) -> Binding<Bool> {
        Binding(get: { settings.customScanGroups.contains(group) },
                set: { on in
                    if on {
                        settings.customScanGroups.insert(group)
                    } else {
                        settings.customScanGroups.remove(group)
                    }
                })
    }
}

/// Picks the groups of a custom scan, then starts it. The choice is remembered.
private struct CustomScanSheet: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            Text(ScanMode.custom.menuTitle)
                .font(.title3.weight(.semibold))
            Text(ScanMode.custom.detail)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            CustomGroupsPicker()
            HStack {
                Spacer()
                Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(tr("Analisar", "Scan", "Analizar")) {
                    dismiss()
                    AppModel.shared.scan(mode: .custom)
                }
                .primaryButton()
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Space.xl)
        .frame(width: 420)
    }
}

/// Under the big total: how much of it is cleanup, which the category pages and the one-click
/// clean act on, and how much the review groups found, which is never picked by itself.
private struct FreeableSplit: View {
    let freeable: FreeableSpace

    var body: some View {
        HStack(spacing: Space.l) {
            part(Circle().fill(Color.brand),
                 text: tr("\(Fmt.bytes(freeable.cleanup)) de limpeza", "\(Fmt.bytes(freeable.cleanup)) of cleanup",
                          "\(Fmt.bytes(freeable.cleanup)) de limpieza"))
            part(Circle().strokeBorder(Color.secondary, lineWidth: 2),
                 text: tr("\(Fmt.bytes(freeable.reviewTotal)) para revisar",
                          "\(Fmt.bytes(freeable.reviewTotal)) to review",
                          "\(Fmt.bytes(freeable.reviewTotal)) para revisar"))
                .help(tr("Arquivos grandes, duplicados e apps parados. Nada disso é marcado sozinho nem entra na limpeza de um clique.",
                         "Large files, duplicates and idle apps. None of it is picked for you or joins the one-click clean.",
                         "Archivos grandes, duplicados y apps sin uso. Nada de esto se marca solo ni entra en la limpieza de un clic."))
        }
        .font(.callout.weight(.medium))
        .monospacedDigit()
        .accessibilityElement(children: .combine)
    }

    private func part(_ marker: some View, text: String) -> some View {
        HStack(spacing: Space.xs) {
            marker
                .frame(width: 8, height: 8)
                .accessibilityHidden(true)
            Text(text)
        }
    }
}

/// Under the hero while the review groups run: which one, and how many are left.
private struct ReviewProgressLine: View {
    @ObservedObject private var review = ReviewScan.shared

    var body: some View {
        if review.isRunning {
            HStack(spacing: Space.s) {
                ProgressView()
                    .controlSize(.small)
                    .accessibilityHidden(true)
                Text(line)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .accessibilityElement(children: .combine)
        }
    }

    private var line: String {
        let step = min(review.endedCount + 1, max(review.plannedCount, 1))
        let total = review.plannedCount
        guard let group = review.runningGroup else {
            return tr("Ainda analisando · \(step) de \(total)", "Still scanning · \(step) of \(total)",
                      "Aún analizando · \(step) de \(total)")
        }
        return tr("Ainda analisando: \(group.title) · \(step) de \(total)",
                  "Still scanning: \(group.title) · \(step) of \(total)",
                  "Aún analizando: \(group.title) · \(step) de \(total)")
    }
}

/// One of the three things AllClean looks at, under the start button.
private struct Feature: View {
    let symbol: String
    let title: String
    let detail: String

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            IconTile(symbol: symbol, tint: .brand)
            Text(title).font(.body.weight(.semibold))
            Text(detail)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .panel()
        .accessibilityElement(children: .combine)
    }
}

/// A small rounded square with a symbol, in a soft wash of its color.
struct IconTile: View {
    let symbol: String
    var tint: Color = .brand
    var size: CGFloat = 32

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: size * 0.45, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: size, height: size)
            .background(tint.opacity(0.14), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// A soft wash of the brand color behind the top of the page.
private struct Backdrop: View {
    var body: some View {
        Ellipse()
            .fill(RadialGradient(colors: [Color.brand.opacity(0.14), Color.brand.opacity(0)],
                                 center: .center, startRadius: 0, endRadius: 420))
            .frame(width: 900, height: 520)
            .offset(y: -200)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

/// Donut chart of what can be freed: one arc per cleanup kind in the kinds' colors, then one
/// thinner, lighter arc per review group, so what needs a look stands apart from the cleanup.
struct CategoryRing: View {
    @Binding var highlight: CleanCategory?
    /// The review groups' shares, as `FreeableSpace` counts them.
    let review: [ReviewGroup: Int64]
    var size: CGFloat = 160
    @EnvironmentObject private var model: AppModel
    /// The review arc under the pointer. Review groups have no card highlight to share.
    @State private var reviewHighlight: ReviewGroup?

    private static let thickness: CGFloat = 18
    /// Review arcs are thinner, centered on the same circle.
    private static let reviewThickness: CGFloat = 10

    /// What one arc stands for.
    private enum Slice: Hashable {
        case category(CleanCategory)
        case review(ReviewGroup)

        var tint: Color {
            switch self {
            case .category(let category): return category.tint
            case .review(let group): return group.tint
            }
        }
    }

    private struct Arc: Identifiable {
        let id: Slice
        let start: Double
        let end: Double
    }

    private var lit: Slice? {
        if let reviewHighlight { return .review(reviewHighlight) }
        return highlight.map { .category($0) }
    }

    /// One arc per kind or group that holds something, with a thin gap between arcs.
    private var arcs: [Arc] {
        let cleanup = CleanCategory.spaceCategories.map { (Slice.category($0), model.total(in: $0)) }
        let toReview = ReviewGroup.allCases.map { (Slice.review($0), review[$0] ?? 0) }
        let parts = (cleanup + toReview).filter { $0.1 > 0 }
        let sum = Double(max(parts.reduce(Int64(0)) { $0 + $1.1 }, 1))
        let gap = parts.count > 1 ? 0.006 : 0
        var start = 0.0
        return parts.map { slice, size in
            let share = Double(size) / sum
            let arc = Arc(id: slice, start: start + gap / 2, end: max(start + gap / 2, start + share - gap / 2))
            start += share
            return arc
        }
    }

    var body: some View {
        let arcs = self.arcs
        let lit = self.lit
        ZStack {
            Circle().stroke(Color.primary.opacity(0.07), lineWidth: Self.thickness)
            ForEach(arcs) { arc in
                let isLit = lit == arc.id
                let width = Self.width(of: arc.id)
                Circle()
                    .trim(from: arc.start, to: arc.end)
                    .stroke(arc.id.tint.opacity(Self.opacity(of: arc.id) * (lit == nil || isLit ? 1 : 0.35)),
                            style: StrokeStyle(lineWidth: isLit ? width + 6 : width, lineCap: .butt))
                    .rotationEffect(.degrees(-90))
            }
            center
                .frame(width: size - Self.thickness * 2 - 16)
        }
        .frame(width: size, height: size)
        .contentShape(Circle())
        .onContinuousHover { phase in
            let slice: Slice?
            switch phase {
            case .active(let point): slice = arc(at: point, in: arcs)
            case .ended: slice = nil
            }
            switch slice {
            case .category(let category):
                highlight = category
                reviewHighlight = nil
            case .review(let group):
                highlight = nil
                reviewHighlight = group
            case nil:
                highlight = nil
                reviewHighlight = nil
            }
        }
        .animation(.easeOut(duration: 0.15), value: lit)
        .accessibilityElement()
        .accessibilityLabel(Text(model.items.count == 1
                                 ? tr("1 item encontrado", "1 item found", "1 elemento encontrado")
                                 : tr("\(model.items.count) itens encontrados", "\(model.items.count) items found",
                                      "\(model.items.count) elementos encontrados")))
    }

    private static func width(of slice: Slice) -> CGFloat {
        if case .review = slice { return reviewThickness }
        return thickness
    }

    private static func opacity(of slice: Slice) -> Double {
        if case .review = slice { return 0.6 }
        return 1
    }

    /// The total, or what the arc under the pointer stands for.
    @ViewBuilder
    private var center: some View {
        if let group = reviewHighlight, let bytes = review[group], bytes > 0 {
            VStack(spacing: 2) {
                Text(group.title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(group.tint)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                Text(Fmt.bytes(bytes))
                    .font(.system(size: 22, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                Text(tr("para revisar", "to review", "para revisar"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .multilineTextAlignment(.center)
        } else if let category = highlight, model.total(in: category) > 0 {
            let count = model.items(in: category).count
            VStack(spacing: 2) {
                Text(category.title)
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(category.tint)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                Text(Fmt.bytes(model.total(in: category)))
                    .font(.system(size: 22, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                Text(tr("\(count) \(count == 1 ? "item" : "itens")",
                        "\(count) \(count == 1 ? "item" : "items")",
                        "\(count) \(count == 1 ? "elemento" : "elementos")"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .multilineTextAlignment(.center)
        } else {
            VStack(spacing: 2) {
                Text("\(model.items.count)")
                    .font(.system(size: 30, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                Text(tr("itens", "items", "elementos"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    /// The arc under a point, if the point is on the ring. Angles start at the top and turn clockwise.
    private func arc(at point: CGPoint, in arcs: [Arc]) -> Slice? {
        let dx = point.x - size / 2
        let dy = point.y - size / 2
        let distance = (dx * dx + dy * dy).squareRoot()
        // The stroke is centered on the circle's edge, half inside and half outside.
        let outer = size / 2 + Self.thickness / 2 + 6
        let inner = size / 2 - Self.thickness / 2 - 6
        guard distance >= inner, distance <= outer else { return nil }
        var turn = atan2(dx, -dy) / (2 * .pi)
        if turn < 0 { turn += 1 }
        return arcs.first { turn >= $0.start && turn <= $0.end }?.id
    }
}

/// Free disk space, the never-delete list and the last scan, side by side.
private struct StatRow: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel
    @EnvironmentObject private var settings: SettingsStore
    @ObservedObject private var space = DiskSpace.shared

    var body: some View {
        HStack(spacing: Space.m) {
            if let usage = space.usage {
                Stat(symbol: "internaldrive",
                     title: tr("Livre no disco", "Free on disk", "Libre en el disco"),
                     value: Fmt.bytes(usage.free),
                     detail: tr("de \(Fmt.bytes(usage.total))", "of \(Fmt.bytes(usage.total))",
                                "de \(Fmt.bytes(usage.total))"))
            }
            Button {
                selection = .protection
            } label: {
                Stat(symbol: "lock.shield",
                     title: tr("Nunca apagar", "Never delete", "Nunca borrar"),
                     value: "\(settings.rules.count)",
                     detail: tr("lugares protegidos", "protected places", "lugares protegidos"),
                     opens: true)
            }
            .buttonStyle(.plain)
            Stat(symbol: "clock",
                 title: tr("Última análise", "Last scan", "Último análisis"),
                 value: model.lastScan.map { Fmt.relative($0) } ?? "–",
                 detail: tr("levou \(model.lastScanSeconds) s", "took \(model.lastScanSeconds) s",
                            "tardó \(model.lastScanSeconds) s"))
        }
        .onAppear { space.refresh() }
    }
}

private struct Stat: View {
    let symbol: String
    let title: String
    let value: String
    let detail: String
    var opens = false

    var body: some View {
        HStack(alignment: .top, spacing: Space.m) {
            IconTile(symbol: symbol, tint: .brand, size: 30)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.caption).foregroundStyle(.secondary)
                Text(value)
                    .font(.title3.weight(.semibold))
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
            if opens {
                Image(systemName: "chevron.right")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .panel()
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// The cards under the hero: one per cleanup category, then one per review group, with bars
/// on one scale so they compare. The review cards read the same lists their pages show.
private struct CardGrid: View {
    @Binding var selection: SidebarItem?
    @Binding var highlighted: CleanCategory?
    @EnvironmentObject private var model: AppModel
    @ObservedObject private var review = ReviewScan.shared
    @ObservedObject private var tools = ToolsModel.shared
    @ObservedObject private var duplicates = DuplicatesModel.shared
    @ObservedObject private var git = BranchesModel.shared

    var body: some View {
        let findings: [ReviewGroup: ReviewFinding?] =
            Dictionary(uniqueKeysWithValues: ReviewGroup.allCases.map { ($0, $0.finding) })
        let categorySizes: [Int64] = CleanCategory.spaceCategories.map { model.total(in: $0) }
        let reviewSizes: [Int64] = findings.values.map { $0?.bytes ?? 0 }
        let scale = (categorySizes + reviewSizes).max() ?? 0
        return LazyVGrid(columns: [GridItem(.flexible(), spacing: Space.m), GridItem(.flexible())],
                         spacing: Space.m) {
            ForEach(CleanCategory.spaceCategories) { category in
                CategoryCard(category: category,
                             size: model.total(in: category),
                             count: model.items(in: category).count,
                             scale: scale,
                             highlight: $highlighted) {
                    selection = .category(category)
                }
            }
            ForEach(ReviewGroup.allCases) { group in
                ReviewCard(group: group, status: review.status(of: group),
                           finding: findings[group] ?? nil, scale: scale) {
                    selection = .review(group)
                }
            }
        }
    }
}

/// The frame every card on the overview shares: icon, title and subtitle on top, a line of
/// figures, and a bar on the same scale as the other cards.
private struct CardShell<Figures: View>: View {
    let symbol: String
    let tint: Color
    let title: String
    let subtitle: String
    let barValue: Int64
    let scale: Int64
    let lit: Bool
    @ViewBuilder let figures: () -> Figures

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(alignment: .top, spacing: Space.m) {
                IconTile(symbol: symbol, tint: tint, size: 34)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.body.weight(.semibold))
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2, reservesSpace: true)
                }
                Spacer(minLength: 0)
            }
            figures()
            ShareBar(value: barValue, scale: scale, tint: tint)
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .panel()
        .overlay(RoundedRectangle(cornerRadius: Radius.panel, style: .continuous)
            .strokeBorder(tint.opacity(lit ? 0.5 : 0)))
        .contentShape(Rectangle())
    }
}

/// One kind of item: its color, what it is, how much it holds and a bar on the same scale as the others.
private struct CategoryCard: View {
    let category: CleanCategory
    let size: Int64
    let count: Int
    let scale: Int64
    @Binding var highlight: CleanCategory?
    let open: () -> Void

    private var hovering: Bool { highlight == category }

    var body: some View {
        Button(action: open) {
            CardShell(symbol: category.symbol, tint: category.tint, title: category.title,
                      subtitle: category.subtitle, barValue: size, scale: scale, lit: hovering) {
                HStack(alignment: .lastTextBaseline) {
                    Text(size > 0 ? Fmt.bytes(size) : tr("Nada", "Nothing", "Nada"))
                        .font(.title3.weight(.semibold))
                        .monospacedDigit()
                        .foregroundStyle(size > 0 ? Color.primary : Color.secondary)
                    Spacer()
                    if count > 0 {
                        Text(tr("\(count) \(count == 1 ? "item" : "itens")",
                                "\(count) \(count == 1 ? "item" : "items")",
                                "\(count) \(count == 1 ? "elemento" : "elementos")"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
        .buttonStyle(.plain)
        .onHover { inside in
            if inside {
                highlight = category
            } else if highlight == category {
                highlight = nil
            }
        }
        .animation(.easeOut(duration: 0.15), value: hovering)
        .accessibilityElement(children: .combine)
        .accessibilityHint(Text(tr("Abre a lista de itens", "Opens the item list", "Abre la lista de elementos")))
    }
}

/// A review group: what its page lists now, or where the analysis stands with it. These never
/// join the one-click clean, so the card only offers a look at the page.
private struct ReviewCard: View {
    let group: ReviewGroup
    let status: ReviewScan.Status
    let finding: ReviewFinding?
    let scale: Int64
    let open: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: open) {
            CardShell(symbol: group.symbol, tint: group.tint, title: group.title, subtitle: group.subtitle,
                      barValue: finding?.bytes ?? 0, scale: scale, lit: hovering) {
                // Centered, not on the text baseline: the spinner is a control, and text aligned
                // to a control's baseline once kept the layout from settling.
                HStack(alignment: .center, spacing: Space.s) {
                    figure
                    Spacer(minLength: Space.s)
                    trailing
                }
            }
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.easeOut(duration: 0.15), value: hovering)
        .accessibilityElement(children: .combine)
        .accessibilityHint(Text(tr("Abre a página para revisar", "Opens the page to review", "Abre la página para revisar")))
    }

    /// Something to review in it.
    private var hasFindings: Bool { (finding?.count ?? 0) > 0 }

    @ViewBuilder
    private var figure: some View {
        switch status {
        case .running:
            HStack(spacing: Space.s) {
                ProgressView().controlSize(.small)
                Text(tr("Procurando…", "Looking…", "Buscando…"))
            }
            .font(.title3.weight(.semibold))
            .foregroundStyle(.secondary)
        case .waiting:
            quiet(tr("Na fila", "Waiting", "En espera"))
        case .timedOut:
            quiet(tr("Não terminou a tempo", "Ran out of time", "No terminó a tiempo"))
        case .failed:
            quiet(tr("Não deu para terminar", "Couldn't finish", "No se pudo terminar"))
        case .done, .skipped, .cancelled:
            if let finding {
                if finding.count == 0 {
                    quiet(tr("Nada", "Nothing", "Nada"))
                } else {
                    Text(finding.bytes > 0 ? Fmt.bytes(finding.bytes) : finding.summary)
                        .font(.title3.weight(.semibold))
                        .monospacedDigit()
                        .lineLimit(1)
                }
            } else if status == .cancelled {
                quiet(tr("Cancelado", "Cancelled", "Cancelado"))
            } else {
                quiet(tr("Fora desta análise", "Not in this scan", "Fuera de este análisis"))
            }
        }
    }

    /// The count beside a size, and the way to the page.
    @ViewBuilder
    private var trailing: some View {
        if status != .running && status != .waiting {
            HStack(spacing: Space.s) {
                if let finding, hasFindings, finding.bytes > 0 {
                    Text(finding.summary)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                if hasFindings {
                    Label(tr("Revisar", "Review", "Revisar"), systemImage: "chevron.right")
                        .labelStyle(TrailingIconLabel())
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Color.brand)
                }
            }
        }
    }

    private func quiet(_ text: String) -> some View {
        Text(text)
            .font(.title3.weight(.semibold))
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
    }
}

/// A label with its icon after the text, like "Revisar ›".
private struct TrailingIconLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 2) {
            configuration.title
            configuration.icon
        }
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
