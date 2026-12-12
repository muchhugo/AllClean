import SwiftUI

/// The first page. Before a scan and while one runs, the brush orb sits in the middle of the
/// window; afterwards the page shows what can be freed, a chart by kind and a card for each kind.
struct OverviewView: View {
    @Binding var selection: SidebarItem?
    @EnvironmentObject private var model: AppModel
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
                        categories
                        ReviewSection(selection: $selection)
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
                Text(tr("O AllClean procura caches, restos de apps, pastas de projetos e Downloads esquecidos. Nada é removido sem a sua confirmação.",
                        "AllClean looks for caches, app leftovers, project folders and forgotten Downloads. Nothing is removed without your confirmation.",
                        "AllClean busca cachés, restos de apps, carpetas de proyectos y Descargas olvidadas. No se elimina nada sin tu confirmación."))
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 500)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ScanButton(title: tr("Analisar o Mac", "Scan this Mac", "Analizar este Mac"))
                .padding(.top, Space.s)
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
        HStack(alignment: .center, spacing: Space.xxl) {
            Group {
                if model.isCleaning {
                    ScanOrb(scanning: false, cleaning: true, size: 80)
                        .transition(.opacity.combined(with: .scale(scale: 0.9)))
                } else {
                    CategoryRing(highlight: $highlighted, size: 168)
                        .transition(.opacity)
                }
            }
            .frame(width: 168, height: 168)
            .animation(.smooth(duration: 0.3), value: model.isCleaning)
            VStack(alignment: .leading, spacing: Space.s) {
                Text(model.total > 0 ? tr("Você pode liberar", "You can free", "Puedes liberar")
                                     : tr("Tudo limpo por aqui", "All clean here", "Todo limpio por aquí"))
                    .font(.headline)
                    .foregroundStyle(.secondary)
                Text(Fmt.bytes(model.total))
                    .font(.system(size: Tokens.Typography.hero, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(Color.brand)
                    .contentTransition(.numericText())
                    .accessibilityLabel(Text(tr("\(Fmt.bytes(model.total)) para liberar",
                                                "\(Fmt.bytes(model.total)) can be freed",
                                                "\(Fmt.bytes(model.total)) para liberar")))
                Text(summaryLine)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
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
                        .disabled(model.isCleaning)
                    }
                    Button {
                        model.scan()
                    } label: {
                        Label(tr("Analisar de novo", "Scan again", "Analizar de nuevo"), systemImage: "arrow.clockwise")
                    }
                    .secondaryButton()
                    .controlSize(.large)
                    .keyboardShortcut("r", modifiers: .command)
                }
                .padding(.top, Space.s)
                Text(Removal.isPermanent
                     ? tr("A limpeza apaga na hora, sem passar pela Lixeira. Dá para mudar isso nos Ajustes.",
                          "Cleaning deletes right away, skipping the Trash. You can change this in Settings.",
                          "La limpieza borra al momento, sin pasar por la Papelera. Puedes cambiarlo en Ajustes.")
                     : tr("Tudo vai para a Lixeira, e você pode desfazer pelo Finder.",
                          "Everything goes to the Trash, and you can undo it from the Finder.",
                          "Todo va a la Papelera, y puedes deshacerlo desde el Finder."))
                    .font(.caption)
                    .foregroundStyle(.tertiary)
            }
            Spacer(minLength: 0)
        }
        .padding(Space.xl)
        .frame(maxWidth: .infinity, alignment: .leading)
        .brandPanel()
    }

    private var summaryLine: String {
        let count = model.items.count
        let kinds = CleanCategory.allCases.filter { model.total(in: $0) > 0 }.count
        let when = model.lastScan.map { Fmt.relative($0) } ?? ""
        if count == 0 {
            return tr("A análise de \(when) não achou nada para limpar.",
                      "The scan \(when) found nothing to clean.",
                      "El análisis de \(when) no encontró nada que limpiar.")
        }
        return tr("\(count) itens em \(kinds) grupos · análise \(when), em \(model.lastScanSeconds) s",
                  "\(count) items in \(kinds) groups · scanned \(when), in \(model.lastScanSeconds) s",
                  "\(count) elementos en \(kinds) grupos · análisis \(when), en \(model.lastScanSeconds) s")
    }

    @ViewBuilder
    private var notices: some View {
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
    }

    private var categories: some View {
        let scale = CleanCategory.allCases.map { model.total(in: $0) }.max() ?? 0
        return LazyVGrid(columns: [GridItem(.flexible(), spacing: Space.m), GridItem(.flexible())],
                         spacing: Space.m) {
            ForEach(CleanCategory.allCases) { category in
                CategoryCard(category: category,
                             size: model.total(in: category),
                             count: model.items(in: category).count,
                             scale: scale,
                             highlight: $highlighted) {
                    selection = .category(category)
                }
            }
        }
    }
}

/// The big round button that starts the first scan.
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
        .keyboardShortcut("r", modifiers: .command)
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

/// Donut chart of what was found, one arc per kind, in the kinds' colors.
struct CategoryRing: View {
    @Binding var highlight: CleanCategory?
    var size: CGFloat = 160
    @EnvironmentObject private var model: AppModel

    private static let thickness: CGFloat = 18

    private struct Arc: Identifiable {
        let id: CleanCategory
        let start: Double
        let end: Double
    }

    /// One arc per kind that holds something, with a thin gap between arcs.
    private var arcs: [Arc] {
        let parts = CleanCategory.allCases.map { ($0, model.total(in: $0)) }.filter { $0.1 > 0 }
        let sum = Double(max(parts.reduce(0) { $0 + $1.1 }, 1))
        let gap = parts.count > 1 ? 0.006 : 0
        var start = 0.0
        return parts.map { category, size in
            let share = Double(size) / sum
            let arc = Arc(id: category, start: start + gap / 2, end: max(start + gap / 2, start + share - gap / 2))
            start += share
            return arc
        }
    }

    var body: some View {
        let arcs = self.arcs
        ZStack {
            Circle().stroke(Color.primary.opacity(0.07), lineWidth: Self.thickness)
            ForEach(arcs) { arc in
                let lit = highlight == arc.id
                Circle()
                    .trim(from: arc.start, to: arc.end)
                    .stroke(arc.id.tint.opacity(highlight == nil || lit ? 1 : 0.35),
                            style: StrokeStyle(lineWidth: lit ? Self.thickness + 6 : Self.thickness, lineCap: .butt))
                    .rotationEffect(.degrees(-90))
            }
            center
                .frame(width: size - Self.thickness * 2 - 16)
        }
        .frame(width: size, height: size)
        .contentShape(Circle())
        .onContinuousHover { phase in
            switch phase {
            case .active(let point): highlight = arc(at: point, in: arcs)
            case .ended: highlight = nil
            }
        }
        .animation(.easeOut(duration: 0.15), value: highlight)
        .accessibilityElement()
        .accessibilityLabel(Text(tr("\(model.items.count) itens encontrados", "\(model.items.count) items found",
                                    "\(model.items.count) elementos encontrados")))
    }

    /// The total, or what the arc under the pointer stands for.
    @ViewBuilder
    private var center: some View {
        if let category = highlight, model.total(in: category) > 0 {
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
    private func arc(at point: CGPoint, in arcs: [Arc]) -> CleanCategory? {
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
            VStack(alignment: .leading, spacing: Space.m) {
                HStack(alignment: .top, spacing: Space.m) {
                    IconTile(symbol: category.symbol, tint: category.tint, size: 34)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(category.title).font(.body.weight(.semibold))
                        Text(category.subtitle)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(2, reservesSpace: true)
                    }
                    Spacer(minLength: 0)
                }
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
                ShareBar(value: size, scale: scale, tint: category.tint)
            }
            .padding(Space.l)
            .frame(maxWidth: .infinity, alignment: .leading)
            .panel()
            .overlay(RoundedRectangle(cornerRadius: Radius.panel, style: .continuous)
                .strokeBorder(category.tint.opacity(hovering ? 0.5 : 0)))
            .contentShape(Rectangle())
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

/// What the tools found that needs a look before anything goes: apps worth uninstalling,
/// large files, repeated copies, old branches and the biggest folders. Each row opens its tool.
/// None of it joins the one-click clean.
private struct ReviewSection: View {
    @Binding var selection: SidebarItem?
    @ObservedObject private var insights = InsightsModel.shared
    @ObservedObject private var tools = ToolsModel.shared

    var body: some View {
        let rows = self.rows
        if !rows.isEmpty || insights.isRunning {
            VStack(alignment: .leading, spacing: Space.s) {
                HStack(spacing: Space.s) {
                    Text(tr("Mais para revisar", "More to review", "Más para revisar"))
                        .font(.headline)
                        .accessibilityAddTraits(.isHeader)
                    if insights.isRunning {
                        ProgressView()
                            .controlSize(.small)
                            .accessibilityLabel(Text(tr("Procurando", "Looking", "Buscando")))
                    }
                    Spacer(minLength: 0)
                }
                Text(tr("Coisas que valem uma olhada antes de apagar. Elas não entram na limpeza com um clique.",
                        "Worth a look before anything goes. They aren't part of the one-click clean.",
                        "Cosas que vale la pena revisar antes de borrar. No entran en la limpieza con un clic."))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if !rows.isEmpty {
                    VStack(spacing: 0) {
                        ForEach(rows) { row in
                            ReviewRowView(row: row) { open(row.tool) }
                            if row.id != rows.last?.id {
                                Divider().padding(.leading, Space.l + 30 + Space.m)
                            }
                        }
                    }
                    .panel()
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .animation(.easeOut(duration: 0.2), value: rows.map(\.id))
        }
    }

    private var rows: [ReviewRow] {
        [uninstallRow, largeFilesRow, duplicatesRow, branchesRow, foldersRow].compactMap { $0 }
    }

    private var uninstallRow: ReviewRow? {
        let suggestions = tools.suggestions
        guard !suggestions.isEmpty else { return nil }
        let count = suggestions.count
        let line = count == 1
            ? tr("1 app sem uso ou com cache grande", "1 app unused or with a large cache",
                 "1 app sin uso o con mucha caché")
            : tr("\(count) apps sem uso ou com cache grande", "\(count) apps unused or with a large cache",
                 "\(count) apps sin uso o con mucha caché")
        return ReviewRow(tool: .uninstaller, line: line,
                         size: suggestions.reduce(Int64(0)) { $0 + $1.reclaimable })
    }

    private var largeFilesRow: ReviewRow? {
        guard let files = insights.largeFiles, files.count > 0 else { return nil }
        let count = files.count
        let limit = Fmt.bytes(insights.largeFileMinBytes)
        let line = count == 1
            ? tr("1 arquivo com mais de \(limit)", "1 file over \(limit)", "1 archivo de más de \(limit)")
            : tr("\(count) arquivos com mais de \(limit)", "\(count) files over \(limit)",
                 "\(count) archivos de más de \(limit)")
        return ReviewRow(tool: .largeFiles, line: line, size: files.bytes)
    }

    private var duplicatesRow: ReviewRow? {
        guard let found = insights.duplicates, found.groups > 0, found.wastedBytes > 0 else { return nil }
        let count = found.groups
        let line = count == 1
            ? tr("1 arquivo com cópias repetidas", "1 file with extra copies", "1 archivo con copias repetidas")
            : tr("\(count) arquivos com cópias repetidas", "\(count) files with extra copies",
                 "\(count) archivos con copias repetidas")
        return ReviewRow(tool: .duplicates, line: line, size: found.wastedBytes)
    }

    private var branchesRow: ReviewRow? {
        guard let found = insights.branches else { return nil }
        var parts: [String] = []
        let merged = found.mergedBranches
        if merged == 1 {
            parts.append(tr("1 branch já integrada", "1 merged branch", "1 rama ya integrada"))
        } else if merged > 1 {
            parts.append(tr("\(merged) branches já integradas", "\(merged) merged branches",
                            "\(merged) ramas ya integradas"))
        }
        let idle = found.idleWorktrees
        if idle == 1 {
            parts.append(tr("1 worktree parada", "1 idle worktree", "1 worktree sin uso"))
        } else if idle > 1 {
            parts.append(tr("\(idle) worktrees paradas", "\(idle) idle worktrees", "\(idle) worktrees sin uso"))
        }
        guard !parts.isEmpty else { return nil }
        return ReviewRow(tool: .branches, line: parts.joined(separator: " · "), size: nil)
    }

    private var foldersRow: ReviewRow? {
        guard !insights.biggestFolders.isEmpty else { return nil }
        let names = insights.biggestFolders.map { "\($0.name) \(Fmt.bytes($0.size))" }.joined(separator: ", ")
        return ReviewRow(tool: .diskMap,
                         line: tr("Maiores pastas: \(names)", "Biggest folders: \(names)",
                                  "Carpetas más grandes: \(names)"),
                         size: nil)
    }

    /// Opens the tool, already showing or looking for what the row counted where it can.
    private func open(_ tool: Tool) {
        switch tool {
        case .uninstaller:
            tools.appFilter = .suggested
        case .largeFiles:
            if tools.largeFilesPhase == .idle && tools.largeFilesPlace == DiskChoice.home {
                tools.loadLargeFiles()
            }
        case .duplicates:
            let finder = DuplicatesModel.shared
            if finder.phase == .idle && finder.place == DiskChoice.home { finder.load() }
        case .diskMap:
            let map = DiskMapModel.shared
            if map.phase == .idle && map.place == DiskChoice.home { map.load() }
        default:
            break
        }
        selection = .tool(tool)
    }
}

/// One line of "More to review": what a tool found, and how much space it holds when that's known.
private struct ReviewRow: Identifiable {
    let tool: Tool
    let line: String
    let size: Int64?

    var id: Tool { tool }
}

private struct ReviewRowView: View {
    let row: ReviewRow
    let open: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: open) {
            HStack(spacing: Space.m) {
                IconTile(symbol: row.tool.symbol, tint: .brand, size: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(row.tool.title).font(.body.weight(.medium))
                    Text(row.line)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                Spacer(minLength: Space.m)
                if let size = row.size {
                    Text(Fmt.bytes(size))
                        .font(.body.weight(.semibold))
                        .monospacedDigit()
                }
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, Space.l)
            .padding(.vertical, Space.m)
            .background(Color.primary.opacity(hovering ? 0.04 : 0))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityElement(children: .combine)
        .accessibilityHint(Text(tr("Abre a ferramenta", "Opens the tool", "Abre la herramienta")))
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
