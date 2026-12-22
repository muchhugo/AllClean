import SwiftUI

/// Old git branches and linked worktrees in your project folders. Only merged branches that
/// nobody uses can be picked; worktrees with uncommitted changes stay out unless you allow them.
struct BranchesView: View {
    enum Pane: Hashable { case branches, worktrees }

    @ObservedObject private var git = BranchesModel.shared
    @State private var pane: Pane = .branches
    @State private var confirmingBranches = false
    @State private var confirmingWorktrees = false

    private var showsLists: Bool { git.phase == .loaded && git.gitAvailable }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: ReviewGroup.branches.symbol, title: ReviewGroup.branches.title,
                       detail: tr("Branches já mescladas e worktrees esquecidas nas suas pastas de projetos.",
                                  "Merged branches and forgotten worktrees in your project folders.",
                                  "Ramas ya fusionadas y worktrees olvidados en tus carpetas de proyectos.")) {
                HStack(spacing: Space.m) {
                    Picker(tr("Mostrar", "Show", "Mostrar"), selection: $pane) {
                        Text(tr("Branches \(git.branches.count)", "Branches \(git.branches.count)",
                                "Ramas \(git.branches.count)")).tag(Pane.branches)
                        Text(tr("Worktrees \(git.worktrees.count)", "Worktrees \(git.worktrees.count)",
                                "Worktrees \(git.worktrees.count)")).tag(Pane.worktrees)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                    Spacer(minLength: 0)
                    if showsLists {
                        paneControls
                    }
                    Button(tr("Atualizar", "Refresh", "Actualizar")) { git.load() }
                        .secondaryButton()
                        .disabled(git.phase == .loading || git.working)
                }
            }
            Divider()
            if git.phase == .loaded && !git.gitAvailable {
                StatusView(kind: .empty, title: tr("Não encontrei o git neste Mac.", "git wasn't found on this Mac.",
                                                   "No se encontró git en este Mac."),
                           detail: tr("Instale as ferramentas de linha de comando do Xcode e atualize.",
                                      "Install the Xcode command line tools, then refresh.",
                                      "Instala las herramientas de línea de comandos de Xcode y actualiza."))
            } else if !showsLists {
                // The page reads the repositories as soon as it opens, so "not read yet" shows as loading.
                ToolState(phase: git.phase == .idle ? .loading : git.phase, progress: "",
                          idleText: tr("Lendo os repositórios…", "Reading the repositories…", "Leyendo los repositorios…"),
                          emptyText: "", retry: { git.load() })
            } else {
                switch pane {
                case .branches: branchList
                case .worktrees: worktreeList
                }
            }
        }
        .overlay(alignment: .bottom) { bottomBar }
        .navigationTitle(ReviewGroup.branches.title)
        .task { if git.phase == .idle { git.load() } }
        .confirmationDialog(branchConfirmTitle, isPresented: $confirmingBranches, titleVisibility: .visible) {
            Button(branchConfirmButton, role: .destructive) {
                git.deleteSelectedBranches()
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(branchConfirmMessage)
        }
        .confirmationDialog(Removal.confirmTitle(count: git.chosenWorktrees.count, noun: .worktrees),
                            isPresented: $confirmingWorktrees, titleVisibility: .visible) {
            Button(worktreeConfirmButton, role: Removal.confirmRole) {
                git.removeSelectedWorktrees()
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(worktreeConfirmMessage)
        }
    }

    // MARK: Controls

    @ViewBuilder
    private var paneControls: some View {
        switch pane {
        case .branches:
            Button(tr("Selecionar as mescladas", "Select merged ones", "Seleccionar las fusionadas")) {
                git.selectDeletableBranches()
            }
            .secondaryButton()
            .disabled(git.working || !git.branches.contains(where: \.canDelete))
        case .worktrees:
            Toggle(tr("Incluir com mudanças", "Include with changes", "Incluir con cambios"), isOn: $git.includeDirty)
                .toggleStyle(.switch)
                .controlSize(.small)
                .help(tr("Worktrees com mudanças que não estão em nenhum commit.",
                         "Worktrees with changes that aren't in any commit.",
                         "Worktrees con cambios que no están en ningún commit."))
        }
    }

    @ViewBuilder
    private var bottomBar: some View {
        if showsLists && pane == .branches && !git.branches.isEmpty {
            SelectionBar(summary: branchCount, actionTitle: tr("Apagar branches…", "Delete branches…", "Borrar ramas…"),
                         destructive: true, busy: git.working, disabled: git.selectedBranches.isEmpty) {
                confirmingBranches = true
            }
        } else if showsLists && pane == .worktrees && !git.worktrees.isEmpty {
            SelectionBar(summary: worktreeCount, actionTitle: Removal.barButton, destructive: Removal.isPermanent,
                         busy: git.working, disabled: git.chosenWorktrees.isEmpty) {
                confirmingWorktrees = true
            }
        }
    }

    // MARK: Lists

    @ViewBuilder
    private var branchList: some View {
        if git.branches.isEmpty {
            StatusView(kind: .empty, title: tr("Nenhuma branch local nas pastas de projetos.",
                                               "No local branches in the project folders.",
                                               "No hay ramas locales en las carpetas de proyectos."),
                       detail: Self.projectFoldersHint)
        } else {
            List {
                ForEach(git.repos, id: \.self) { repo in
                    Section {
                        ForEach(git.branches(in: repo)) { branch in
                            BranchRow(branch: branch, isOn: git.selectedBranches.contains(branch.id),
                                      canToggle: git.canSelect(branch), refusal: git.refusals[branch.id]) {
                                git.toggle(branch)
                            }
                        }
                    } header: {
                        RepoHeader(path: repo)
                    }
                }
            }
            .listStyle(.inset)
            .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 76) }
        }
    }

    @ViewBuilder
    private var worktreeList: some View {
        if git.worktrees.isEmpty {
            StatusView(kind: .empty, title: tr("Nenhuma worktree ligada aos seus repositórios.",
                                               "No linked worktrees in your repositories.",
                                               "No hay worktrees enlazados a tus repositorios."),
                       detail: Self.projectFoldersHint)
        } else {
            List(git.worktrees) { worktree in
                WorktreeRow(worktree: worktree, isOn: git.selectedWorktrees.contains(worktree.path),
                            canToggle: git.canSelect(worktree)) {
                    git.toggle(worktree)
                }
            }
            .listStyle(.inset)
            .safeAreaInset(edge: .bottom) { Color.clear.frame(height: 76) }
        }
    }

    // MARK: Words

    /// Where the page looks, and where to change it.
    private static var projectFoldersHint: String {
        tr("O AllClean procura nas pastas de projetos. Dá para adicionar outras em Nunca apagar.",
           "AllClean looks in your project folders. You can add more in Never delete.",
           "AllClean busca en las carpetas de proyectos. Puedes añadir otras en Nunca borrar.")
    }

    private var branchConfirmTitle: String {
        let count = git.selectedBranches.count
        return count == 1 ? tr("Apagar 1 branch?", "Delete 1 branch?", "¿Borrar 1 rama?")
                          : tr("Apagar \(count) branches?", "Delete \(count) branches?", "¿Borrar \(count) ramas?")
    }

    private var branchConfirmButton: String {
        let count = git.selectedBranches.count
        return count == 1 ? tr("Apagar 1 branch", "Delete 1 branch", "Borrar 1 rama")
                          : tr("Apagar \(count) branches", "Delete \(count) branches", "Borrar \(count) ramas")
    }

    private var branchConfirmMessage: String {
        var message = tr("Branch apagada não vai para a Lixeira e não dá para restaurar por lá. Só saem as que já estão mescladas, e o git confere cada uma de novo.",
                         "A deleted branch doesn't go to the Trash and can't be restored from there. Only merged branches go, and git checks each one again.",
                         "Una rama borrada no va a la Papelera y no se puede restaurar desde allí. Solo se van las ya fusionadas, y git revisa cada una otra vez.")
        let squashed = git.chosenSquashedCount
        if squashed > 0 {
            message += " " + (squashed == 1
                ? tr("1 foi mesclada por squash: as mudanças já estão na principal, mas os commits originais dela deixam de existir.",
                     "1 was squash merged: its changes are in the main branch, but its original commits go away.",
                     "1 fue fusionada con squash: sus cambios ya están en la principal, pero sus commits originales dejan de existir.")
                : tr("\(squashed) foram mescladas por squash: as mudanças já estão na principal, mas os commits originais delas deixam de existir.",
                     "\(squashed) were squash merged: their changes are in the main branch, but their original commits go away.",
                     "\(squashed) fueron fusionadas con squash: sus cambios ya están en la principal, pero sus commits originales dejan de existir."))
        }
        return message
    }

    private var branchCount: String {
        let count = git.selectedBranches.count
        return count == 1 ? tr("1 branch", "1 branch", "1 rama")
                          : tr("\(count) branches", "\(count) branches", "\(count) ramas")
    }

    private var worktreeCount: String {
        let count = git.chosenWorktrees.count
        return count == 1 ? "1 worktree" : "\(count) worktrees"
    }

    private var worktreeConfirmButton: String {
        Removal.isPermanent
            ? tr("Apagar para sempre", "Delete for good", "Borrar para siempre")
            : tr("Mover à Lixeira", "Move to the Trash", "Mover a la Papelera")
    }

    private var worktreeConfirmMessage: String {
        var message = Removal.confirmMessage + " "
            + tr("O git esquece cada worktree depois.", "git forgets each worktree afterwards.",
                 "git olvida cada worktree después.")
        if git.chosenWorktrees.contains(where: \.dirty) {
            message += " " + tr("Algumas têm mudanças que não estão em nenhum commit.",
                                "Some have changes that aren't in any commit.",
                                "Algunos tienen cambios que no están en ningún commit.")
        }
        return message
    }
}

/// A repository's name over its folder.
private struct RepoHeader: View {
    let path: String

    var body: some View {
        HStack(spacing: Space.s) {
            Image(systemName: "folder")
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            Text(URL(fileURLWithPath: path).lastPathComponent)
                .font(.callout.weight(.semibold))
                .foregroundStyle(.primary)
            Text(Fmt.tildePath(path))
                .font(.caption.monospaced())
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
        }
        .padding(.vertical, 2)
    }
}

private struct BranchRow: View {
    let branch: Engine.Branch
    let isOn: Bool
    let canToggle: Bool
    let refusal: String?
    let toggle: () -> Void

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: Binding(get: { isOn }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!canToggle && !isOn)
                .help(canToggle ? "" : tr("Só dá para apagar branches mescladas que ninguém está usando.",
                                          "Only merged branches nobody is using can be deleted.",
                                          "Solo se pueden borrar ramas fusionadas que nadie usa."))
                .accessibilityLabel(Text(branch.name))
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: Space.s) {
                    Text(branch.name)
                        .font(.body.monospaced().weight(.medium))
                        .lineLimit(1)
                        .truncationMode(.middle)
                    badges
                }
                Text(summary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if let refusal {
                    Text(refusal)
                        .font(.caption.monospaced())
                        .foregroundStyle(.red)
                        .lineLimit(3)
                        .textSelection(.enabled)
                }
            }
            Spacer(minLength: Space.s)
        }
        .padding(.vertical, Space.xs)
    }

    @ViewBuilder
    private var badges: some View {
        if branch.isCurrent {
            StateBadge(text: tr("Atual", "Current", "Actual"), tint: .brand)
        } else if branch.checkedOut {
            StateBadge(text: tr("Aberta numa worktree", "Open in a worktree", "Abierta en un worktree"), tint: .brand)
        }
        if branch.merged {
            StateBadge(text: tr("Mesclada", "Merged", "Fusionada"), tint: .green)
        } else if branch.isSquashMerged {
            StateBadge(text: tr("Mesclada por squash", "Squash merged", "Fusionada con squash"), tint: .green)
        } else {
            StateBadge(text: notMergedText, tint: .orange)
        }
        if branch.upstreamGone {
            StateBadge(text: tr("Remota apagada", "Remote gone", "Remota borrada"), tint: .purple)
        }
    }

    private var notMergedText: String {
        if let ahead = branch.ahead, ahead > 0 {
            return tr("Não mesclada · \(ahead) commits só nela", "Not merged · \(ahead) commits only here",
                      "No fusionada · \(ahead) commits solo aquí")
        }
        return tr("Não mesclada", "Not merged", "No fusionada")
    }

    /// The last commit's subject and when it was made.
    private var summary: String {
        let when = branch.lastCommit.map { Fmt.relative(Date(timeIntervalSince1970: $0)) }
        return [branch.subject.isEmpty ? nil : branch.subject, when].compactMap { $0 }.joined(separator: " · ")
    }
}

private struct WorktreeRow: View {
    let worktree: Engine.LinkedWorktree
    let isOn: Bool
    let canToggle: Bool
    let toggle: () -> Void
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: Space.m) {
            Toggle("", isOn: Binding(get: { isOn }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!canToggle && !isOn)
                .accessibilityLabel(Text(Fmt.tildePath(worktree.path)))
            summary
                .togglesOnClick(toggle)
        }
        .padding(.vertical, Space.xs)
        .contextMenu {
            if !worktree.prunable {
                Button(tr("Mostrar no Finder", "Show in Finder", "Mostrar en el Finder")) {
                    model.revealInFinder(URL(fileURLWithPath: worktree.path))
                }
            }
        }
    }

    /// The icon, the folder and its details: a click anywhere here ticks the box too.
    private var summary: some View {
        HStack(spacing: Space.m) {
            Image(systemName: "folder.badge.gearshape")
                .font(.system(size: 18))
                .foregroundStyle(.secondary)
                .frame(width: 24, height: 24)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: Space.s) {
                    Text(Fmt.tildePath(worktree.path))
                        .font(.callout.monospaced().weight(.medium))
                        .lineLimit(1)
                        .truncationMode(.middle)
                    if worktree.prunable {
                        StateBadge(text: tr("Pasta já apagada", "Folder already gone", "Carpeta ya borrada"))
                    } else if worktree.dirty {
                        StateBadge(text: tr("Com mudanças", "Has changes", "Con cambios"), tint: .orange)
                    }
                }
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: Space.s)
        }
    }

    /// The branch, the repository and how old the last commit is.
    private var detail: String {
        let repo = URL(fileURLWithPath: worktree.repo).lastPathComponent
        let branch = worktree.branch.map { tr("branch \($0)", "branch \($0)", "rama \($0)") }
        let age = worktree.lastCommit.map { seconds -> String in
            let when = Fmt.relative(Date(timeIntervalSince1970: seconds))
            return tr("último commit \(when)", "last commit \(when)", "último commit \(when)")
        }
        return [repo, branch, age].compactMap { $0 }.joined(separator: " · ")
    }
}
