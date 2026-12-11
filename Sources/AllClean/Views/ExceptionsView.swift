import AppKit
import SwiftUI

struct ExceptionsView: View {
    @EnvironmentObject private var settings: SettingsStore
    @State private var newPattern = ""

    var body: some View {
        Form {
            Section {
                ForEach(settings.rules) { rule in
                    HStack(spacing: 12) {
                        Image(systemName: rule.kind == .path ? "checkmark.shield" : "textformat.abc")
                            .foregroundStyle(Color.brandDeep)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(rule.value)
                                .font(.body.monospaced())
                                .lineLimit(1)
                                .truncationMode(.middle)
                            Text(rule.note)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text(rule.isDefault ? tr("Padrão", "Default")
                                            : (rule.kind == .path ? tr("Pasta", "Folder") : tr("Padrão de nome", "Name pattern")))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        Button {
                            settings.rules.removeAll { $0.id == rule.id }
                        } label: {
                            Image(systemName: "xmark")
                        }
                        .buttonStyle(.borderless)
                        .help(tr("Tirar da lista", "Remove from list"))
                        .accessibilityLabel(Text(tr("Tirar \(rule.value) da lista", "Remove \(rule.value) from list")))
                    }
                }
                HStack {
                    Button(tr("Adicionar pasta ou arquivo…", "Add folder or file…")) { addPaths() }
                    Spacer()
                    Button(tr("Restaurar padrões", "Restore defaults")) { settings.restoreDefaultRules() }
                        .buttonStyle(.link)
                }
                HStack {
                    TextField(tr("Padrão de nome, ex.: *.fcpbundle", "Name pattern, e.g. *.fcpbundle"), text: $newPattern)
                        .onSubmit(addPattern)
                    Button(tr("Adicionar", "Add"), action: addPattern)
                        .disabled(newPattern.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            } header: {
                Text(tr("Nunca apagar", "Never delete"))
            } footer: {
                Text(tr("O AllClean pula tudo que estiver aqui. Nem aparece na busca.",
                        "AllClean skips everything listed here. It won't even show up."))
            }

            Section(tr("Proteções automáticas", "Automatic protections")) {
                Stepper(value: $settings.skipRecentDays, in: 0...90) {
                    Text(tr("Pular o que mudou nos últimos \(settings.skipRecentDays) dias",
                            "Skip anything changed in the last \(settings.skipRecentDays) days"))
                }
                Toggle(tr("Pular worktrees com mudanças não salvas no git",
                          "Skip worktrees with uncommitted git changes"), isOn: $settings.skipDirtyWorktrees)
                Toggle(tr("Pular caches de apps abertos agora", "Skip caches of apps that are open"),
                       isOn: $settings.skipRunningApps)
                LabeledContent(tr("Ao limpar", "When cleaning")) {
                    Text(tr("Sempre vai para a Lixeira", "Always goes to the Trash"))
                }
            }

            Section {
                ForEach(settings.devRoots, id: \.self) { root in
                    HStack {
                        Text(root).font(.body.monospaced())
                        Spacer()
                        Button {
                            settings.devRoots.removeAll { $0 == root }
                        } label: {
                            Image(systemName: "xmark")
                        }
                        .buttonStyle(.borderless)
                        .accessibilityLabel(Text(tr("Tirar \(root)", "Remove \(root)")))
                    }
                }
                Button(tr("Adicionar pasta de projetos…", "Add projects folder…")) { addDevRoot() }
            } header: {
                Text(tr("Pastas de projetos", "Project folders"))
            } footer: {
                Text(tr("Onde procurar worktrees velhas e node_modules parados. Pastas que não existem são ignoradas.",
                        "Where to look for stale worktrees and idle node_modules. Missing folders are ignored."))
            }

            Section(tr("Aparência", "Appearance")) {
                Picker(tr("Tema", "Theme"), selection: $settings.appearance) {
                    ForEach(Appearance.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
                Toggle(tr("Mostrar na barra de menus", "Show in the menu bar"), isOn: $settings.showMenuBar)
                Toggle(tr("Mostrar o total no ícone do Dock", "Show the total on the Dock icon"),
                       isOn: $settings.showDockBadge)
            }
        }
        .formStyle(.grouped)
        .navigationTitle(tr("Nunca apagar", "Never delete"))
    }

    private func addPaths() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = tr("Proteger", "Protect")
        guard panel.runModal() == .OK else { return }
        let date = Date().formatted(date: .abbreviated, time: .omitted)
        for url in panel.urls {
            settings.protect(path: url.path, note: tr("Adicionado por você em \(date)", "Added by you on \(date)"))
        }
    }

    private func addPattern() {
        settings.protect(pattern: newPattern)
        newPattern = ""
    }

    private func addDevRoot() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK else { return }
        for url in panel.urls {
            let value = Fmt.tildePath(url.path)
            if !settings.devRoots.contains(value) { settings.devRoots.append(value) }
        }
    }
}
