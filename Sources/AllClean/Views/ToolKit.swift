import AppKit
import SwiftUI

/// Opens the page of any tool. ContentView routes every `.tool` here, so a new tool
/// only needs a case in `Tool` and a line in this switch.
struct ToolPage: View {
    let tool: Tool

    var body: some View {
        switch tool {
        case .uninstaller: UninstallerView(focus: .all)
        case .diskMap: DiskMapView()
        case .trashes: TrashesView()
        case .loginItems: LoginItemsView()
        }
    }
}

/// The page behind a review group: the tool page that lists what the last analysis found,
/// already filled in, with its own controls to search again.
struct ReviewPage: View {
    let group: ReviewGroup

    var body: some View {
        switch group {
        case .largeFiles: LargeFilesView()
        case .duplicates: DuplicatesView()
        case .suggestedApps: UninstallerView(focus: .suggested)
        case .branches: BranchesView()
        }
    }
}

// MARK: - Choosing a disk

/// Where a tool looks: the home folder or the root of another mounted disk.
/// Kept as a plain string so pickers can tag it; the home folder is `DiskChoice.home`.
enum DiskChoice {
    static let home = "~"

    /// The `root` the engine expects: nothing for the home folder, the disk's root otherwise.
    static func root(_ choice: String) -> String? {
        choice == home ? nil : choice
    }

    /// The disks a clean may touch besides the home folder: the chosen disk, if any.
    static func volumes(_ choice: String) -> [String] {
        root(choice).map { [$0] } ?? []
    }
}

/// A menu with the home folder and every other mounted disk, with its free space.
/// The list is read off the main thread when the picker first shows.
struct DiskPicker: View {
    @Binding var choice: String
    @ObservedObject private var tools = ToolsModel.shared

    var body: some View {
        Picker(tr("Onde procurar", "Where to look", "Dónde buscar"), selection: $choice) {
            Label(tr("Sua pasta pessoal", "Your home folder", "Tu carpeta personal"), systemImage: "house")
                .tag(DiskChoice.home)
            if !tools.otherVolumes.isEmpty {
                Divider()
                ForEach(tools.otherVolumes) { volume in
                    Label(title(for: volume),
                          systemImage: volume.isRemovableOrExternal ? "externaldrive" : "internaldrive")
                        .tag(volume.path)
                }
            }
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .fixedSize()
        .help(tr("Onde procurar", "Where to look", "Dónde buscar"))
        .task { tools.loadVolumes() }
        .onChange(of: tools.otherVolumes) {
            // A disk that was ejected can't be searched any more.
            if choice != DiskChoice.home && !tools.otherVolumes.contains(where: { $0.path == choice }) {
                choice = DiskChoice.home
            }
        }
    }

    private func title(for volume: Engine.Volume) -> String {
        let free = Fmt.bytes(volume.freeBytes)
        let total = Fmt.bytes(volume.totalBytes)
        return tr("\(volume.name) · \(free) livres de \(total)",
                  "\(volume.name) · \(free) free of \(total)",
                  "\(volume.name) · \(free) libres de \(total)")
    }
}

// MARK: - Removing files

/// The words for removing things, which follow the "delete for good" setting:
/// to the Trash (can be put back) or deleted at once (can't be undone).
@MainActor
enum Removal {
    /// What a page calls the things it removes, in the singular and the plural.
    enum Noun {
        case files, items, copies, worktrees, caches, groups

        func word(_ count: Int) -> String {
            let one = count == 1
            switch self {
            case .files: return one ? tr("arquivo", "file", "archivo") : tr("arquivos", "files", "archivos")
            case .items: return one ? tr("item", "item", "elemento") : tr("itens", "items", "elementos")
            case .copies: return one ? tr("cópia", "copy", "copia") : tr("cópias", "copies", "copias")
            case .worktrees: return one ? "worktree" : "worktrees"
            case .caches: return one ? tr("cache", "cache", "caché") : tr("caches", "caches", "cachés")
            case .groups: return one ? tr("grupo", "group", "grupo") : tr("grupos", "groups", "grupos")
            }
        }

        /// The number and the word, like "1 item" or "3 itens".
        func counted(_ count: Int) -> String { "\(count) \(word(count))" }
    }

    static var isPermanent: Bool { SettingsStore.shared.deleteForGood }

    /// The button on a page's bottom bar.
    static var barButton: String {
        isPermanent ? tr("Apagar para sempre…", "Delete for good…", "Borrar para siempre…")
                    : tr("Mover à Lixeira…", "Move to Trash…", "Mover a la Papelera…")
    }

    static func confirmTitle(count: Int, noun: Noun) -> String {
        let word = noun.word(count)
        return isPermanent
            ? tr("Apagar \(count) \(word) para sempre?", "Delete \(count) \(word) for good?",
                 "¿Borrar \(count) \(word) para siempre?")
            : tr("Mover \(count) \(word) à Lixeira?", "Move \(count) \(word) to the Trash?",
                 "¿Mover \(count) \(word) a la Papelera?")
    }

    static func confirmButton(size: Int64) -> String {
        let amount = Fmt.bytes(size)
        return isPermanent
            ? tr("Apagar \(amount) para sempre", "Delete \(amount) for good", "Borrar \(amount) para siempre")
            : tr("Mover \(amount) à Lixeira", "Move \(amount) to the Trash", "Mover \(amount) a la Papelera")
    }

    static var confirmMessage: String {
        isPermanent
            ? tr("Eles não passam pela Lixeira. Não dá para desfazer.",
                 "They skip the Trash. This can't be undone.",
                 "No pasan por la Papelera. No se puede deshacer.")
            : tr("Eles vão para a Lixeira e podem ser restaurados pelo Finder. O espaço só é liberado ao esvaziá-la.",
                 "They go to the Trash and can be restored from the Finder. Disk space is freed only when you empty it.",
                 "Van a la Papelera y se pueden restaurar desde el Finder. El espacio solo se libera al vaciarla.")
    }

    /// A short button with no size, for small spaces like the menu bar panel.
    static var shortButton: String {
        isPermanent ? tr("Apagar para sempre", "Delete for good", "Borrar para siempre")
                    : tr("Mover para a Lixeira", "Move to Trash", "Mover a la Papelera")
    }

    /// One line under a cleanup button that says where things go.
    static var hint: String {
        isPermanent ? tr("Apaga na hora, sem passar pela Lixeira. Não dá para desfazer.",
                         "Deletes right away, skipping the Trash. This can't be undone.",
                         "Borra al momento, sin pasar por la Papelera. No se puede deshacer.")
                    : tr("Vai para a Lixeira. Dá para restaurar pelo Finder.",
                         "Goes to the Trash. You can restore it from the Finder.",
                         "Va a la Papelera. Puedes restaurarlo desde el Finder.")
    }

    /// The role of the confirm button: only a removal that can't be undone is destructive.
    static var confirmRole: ButtonRole? { isPermanent ? .destructive : nil }

    /// The toast after a removal.
    static func doneMessage(freed: Int64, notMoved: Int, permanent: Bool, changed: Int, missing: Int) -> String {
        let amount = Fmt.bytes(freed)
        let message = changed == 0
            ? tr("Nenhum item foi removido.", "Nothing was removed.", "No se quitó ningún elemento.")
            : permanent
                ? tr("Exclusão permanente concluída (≈ \(amount)).",
                     "Permanent deletion finished (≈ \(amount)).",
                     "Borrado permanente completado (≈ \(amount)).")
                : tr("≈ \(amount) foram para a Lixeira. O espaço volta quando você esvaziá-la.",
                     "≈ \(amount) moved to the Trash. The space comes back when you empty it.",
                     "≈ \(amount) se movieron a la Papelera. El espacio vuelve al vaciarla.")
        let extra = problems(notMoved: notMoved, missing: missing)
        return extra.isEmpty ? message : message + " " + extra
    }

    /// What didn't go as asked: paths already gone and paths that stayed. Empty when all went.
    static func problems(notMoved: Int, missing: Int) -> String {
        var parts: [String] = []
        if missing > 0 {
            parts.append(missingMessage(missing))
        }
        if notMoved == 1 {
            parts.append(tr("1 item não pôde ser removido.", "1 item couldn't be removed.",
                            "1 elemento no se pudo quitar."))
        } else if notMoved > 1 {
            parts.append(tr("\(notMoved) itens não puderam ser removidos.", "\(notMoved) items couldn't be removed.",
                            "\(notMoved) elementos no se pudieron quitar."))
        }
        return parts.joined(separator: " ")
    }

    static func missingMessage(_ count: Int) -> String {
        count == 1 ? tr("1 item já não estava no local.", "1 item was already missing.",
                        "1 elemento ya no estaba en su ubicación.")
                   : tr("\(count) itens já não estavam no local.", "\(count) items were already missing.",
                        "\(count) elementos ya no estaban en su ubicación.")
    }

    /// How many targets the engine did not remove.
    static func notRemoved(_ result: Engine.TrashResult) -> Int {
        result.failed.count + (result.refused?.count ?? 0)
    }
}

// MARK: - Shared pieces

/// The floating bar at the bottom of a page with a selection: what is chosen and one button.
struct SelectionBar: View {
    let summary: String
    let actionTitle: String
    var destructive = false
    var busy = false
    let disabled: Bool
    let action: () -> Void

    var body: some View {
        HStack(spacing: Space.l) {
            if busy {
                SweepingBroom(size: 18)
            }
            Text(summary)
                .font(.headline)
                .monospacedDigit()
                .lineLimit(1)
            Spacer(minLength: Space.m)
            button
                .controlSize(.large)
                .disabled(disabled || busy)
                .keyboardShortcut(.delete, modifiers: .command)
        }
        .padding(.leading, Space.l)
        .padding(.trailing, Space.s)
        .padding(.vertical, Space.s)
        .floatingSurface()
        .padding(.horizontal, Space.xl)
        .padding(.bottom, Space.l)
    }

    @ViewBuilder
    private var button: some View {
        if destructive {
            Button(actionTitle, role: .destructive, action: action)
                .buttonStyle(.borderedProminent)
                .tint(.red)
        } else {
            Button(actionTitle, action: action)
                .primaryButton()
        }
    }
}

extension View {
    /// Lets a click anywhere on this part of a row tick the row's box, so the small box isn't the
    /// only target. Put it on the part with the icon and the words, never on one with a button.
    func togglesOnClick(_ toggle: @escaping () -> Void) -> some View {
        contentShape(Rectangle())
            .onTapGesture(perform: toggle)
    }
}

/// A one-line note in a panel, with an optional button. Used for hints like Full Disk Access.
struct ToolNotice: View {
    let symbol: String
    let text: String
    var action: String? = nil
    var perform: () -> Void = {}

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: symbol)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            // A line limit and a flexible frame, not a fixed height: text sized against its own
            // height next to a button is the kind of layout that once left the sidebar blank.
            Text(text)
                .font(.callout)
                .lineLimit(3)
                .frame(maxWidth: .infinity, alignment: .leading)
            if let action {
                Button(action, action: perform)
                    .secondaryButton()
                    .fixedSize()
            }
        }
        .padding(Space.m)
        .panel()
    }
}

/// The Full Disk Access hint, worded like the one on the overview.
struct FullDiskAccessNotice: View {
    let text: String

    var body: some View {
        ToolNotice(symbol: "lock", text: text, action: tr("Abrir Ajustes", "Open Settings", "Abrir Ajustes")) {
            AppModel.shared.openFullDiskAccessSettings()
        }
    }
}

/// A small colored capsule for a state, like "merged" or "open".
struct StateBadge: View {
    let text: String
    var tint: Color = .secondary

    var body: some View {
        Text(text)
            .font(.caption.weight(.medium))
            .padding(.horizontal, Space.s)
            .padding(.vertical, 2)
            .background(tint.opacity(0.14), in: Capsule())
            .foregroundStyle(tint)
            .lineLimit(1)
            .fixedSize()
    }
}

/// A short date in the app's language, like "12 dez. 2026".
enum ToolDate {
    static func short(_ seconds: Double?) -> String? {
        guard let seconds else { return nil }
        return Fmt.day(Date(timeIntervalSince1970: seconds))
    }
}

/// How long the toast over the bottom of the window stays, and how VoiceOver hears it.
enum Toast {
    /// About 15 characters a second, between 4 and 12 seconds. A toast with a button, like Undo,
    /// stays at least 8 seconds, so there's time to reach it, and one with two buttons or more
    /// the full 12, so there's time to choose.
    static func seconds(_ text: String, actions: Int) -> Double {
        let reading = Double(text.count) / 15
        let shortest: Double = actions == 0 ? 4 : actions == 1 ? 8 : 12
        return min(12, max(shortest, reading))
    }

    /// Reads the toast out with VoiceOver, which doesn't notice text that just shows up.
    @MainActor
    static func announce(_ text: String) {
        guard let app = NSApp else { return }
        let element: Any
        if let window = app.keyWindow ?? app.mainWindow {
            element = window
        } else {
            element = app
        }
        NSAccessibility.post(element: element, notification: .announcementRequested,
                             userInfo: [.announcement: text,
                                        .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }
}
