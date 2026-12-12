import AppKit
import SwiftUI

/// The Settings window (⌘,): one tab per topic.
struct SettingsView: View {
    enum Tab: Hashable { case general, protection, updates, about }

    @Binding var tab: Tab

    var body: some View {
        TabView(selection: $tab) {
            GeneralSettings()
                .tabItem { Label(tr("Geral", "General", "General"), systemImage: "gearshape") }
                .tag(Tab.general)
            ProtectionSettings()
                .tabItem { Label(tr("Nunca apagar", "Never delete", "Nunca borrar"), systemImage: "lock.shield") }
                .tag(Tab.protection)
            UpdateSettings()
                .tabItem { Label(tr("Atualizações", "Updates", "Actualizaciones"), systemImage: "arrow.down.circle") }
                .tag(Tab.updates)
            AboutView()
                .tabItem { Label(tr("Sobre", "About", "Acerca de"), systemImage: "info.circle") }
                .tag(Tab.about)
        }
        .frame(width: 640, height: 560)
    }
}

struct GeneralSettings: View {
    @EnvironmentObject private var settings: SettingsStore

    var body: some View {
        Form {
            Section(tr("Aparência", "Appearance", "Apariencia")) {
                Picker(tr("Tema", "Theme", "Tema"), selection: $settings.appearance) {
                    ForEach(Appearance.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
            }
            Section {
                Picker(tr("Idioma do app", "App language", "Idioma de la app"), selection: $settings.language) {
                    ForEach(AppLanguage.allCases) { Text($0.title).tag($0) }
                }
                .pickerStyle(.segmented)
            } header: {
                Text(tr("Idioma", "Language", "Idioma"))
            } footer: {
                Text(tr("Os itens já encontrados trocam de idioma na próxima análise.",
                        "Items already found switch language on the next scan.",
                        "Los elementos ya encontrados cambian de idioma en el próximo análisis."))
            }
            Section {
                Toggle(tr("Avisar quando uma análise ou limpeza terminar",
                          "Notify me when a scan or cleanup finishes",
                          "Avisarme cuando termine un análisis o una limpieza"),
                       isOn: $settings.notifyWhenDone)
            } header: {
                Text(tr("Avisos", "Notifications", "Avisos"))
            } footer: {
                Text(tr("O aviso aparece só quando o AllClean está em segundo plano.",
                        "The notification only shows when AllClean is in the background.",
                        "El aviso solo aparece cuando AllClean está en segundo plano."))
            }
            Section {
                Toggle(tr("Mostrar na barra de menus", "Show in the menu bar", "Mostrar en la barra de menús"),
                       isOn: $settings.showMenuBar)
                Toggle(tr("Mostrar o total no ícone do Dock", "Show the total on the Dock icon",
                          "Mostrar el total en el icono del Dock"),
                       isOn: $settings.showDockBadge)
                Toggle(tr("Mostrar no notch", "Show in the notch", "Mostrar en el notch"), isOn: $settings.showInNotch)
                    .disabled(!NotchController.anyScreenHasNotch)
            } header: {
                Text(tr("Onde o AllClean aparece", "Where AllClean shows up", "Dónde aparece AllClean"))
            } footer: {
                Text(NotchController.anyScreenHasNotch
                     ? tr("No notch, passe o mouse sobre o total para ver os atalhos.",
                          "In the notch, hover over the total to see shortcuts.",
                          "En el notch, pasa el puntero sobre el total para ver los atajos.")
                     : tr("Esta tela não tem notch.", "This screen has no notch.", "Esta pantalla no tiene notch."))
            }
        }
        .formStyle(.grouped)
    }
}

/// The "never delete" list and the automatic protections. Shown in Settings and in the main window.
struct ProtectionSettings: View {
    @EnvironmentObject private var settings: SettingsStore
    @State private var newPattern = ""

    var body: some View {
        Form {
            Section {
                ForEach(settings.rules) { rule in
                    HStack(spacing: 12) {
                        Image(systemName: rule.kind == .path ? "folder" : "textformat.abc")
                            .foregroundStyle(.secondary)
                            .frame(width: 20)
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
                        Text(rule.isDefault ? tr("Padrão", "Default", "Predeterminado")
                                            : (rule.kind == .path ? tr("Pasta", "Folder", "Carpeta")
                                                                  : tr("Padrão de nome", "Name pattern", "Patrón de nombre")))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        Button {
                            settings.rules.removeAll { $0.id == rule.id }
                        } label: {
                            Image(systemName: "xmark")
                        }
                        .buttonStyle(.borderless)
                        .help(tr("Tirar da lista", "Remove from list", "Quitar de la lista"))
                        .accessibilityLabel(Text(tr("Tirar \(rule.value) da lista", "Remove \(rule.value) from list",
                                                    "Quitar \(rule.value) de la lista")))
                    }
                }
                HStack {
                    Button(tr("Adicionar pasta ou arquivo…", "Add folder or file…", "Añadir carpeta o archivo…")) {
                        addPaths()
                    }
                    Spacer()
                    Button(tr("Restaurar padrões", "Restore defaults", "Restaurar predeterminados")) {
                        settings.restoreDefaultRules()
                    }
                        .buttonStyle(.link)
                }
                HStack {
                    TextField(tr("Padrão de nome, ex.: *.fcpbundle", "Name pattern, e.g. *.fcpbundle",
                                 "Patrón de nombre, p. ej.: *.fcpbundle"), text: $newPattern)
                        .onSubmit(addPattern)
                    Button(tr("Adicionar", "Add", "Añadir"), action: addPattern)
                        .disabled(newPattern.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            } header: {
                Text(tr("Nunca apagar", "Never delete", "Nunca borrar"))
            } footer: {
                Text(tr("O AllClean pula tudo que estiver aqui e também se recusa a mover esses itens para a Lixeira.",
                        "AllClean skips everything listed here and also refuses to move these items to the Trash.",
                        "AllClean omite todo lo que esté aquí y también se niega a mover estos elementos a la Papelera."))
            }

            Section(tr("Proteções automáticas", "Automatic protections", "Protecciones automáticas")) {
                Stepper(value: $settings.skipRecentDays, in: 0...90) {
                    Text(tr("Pular o que mudou nos últimos \(settings.skipRecentDays) dias",
                            "Skip anything changed in the last \(settings.skipRecentDays) days",
                            "Omitir lo que cambió en los últimos \(settings.skipRecentDays) días"))
                }
                Toggle(tr("Pular worktrees com mudanças não salvas no git",
                          "Skip worktrees with uncommitted git changes",
                          "Omitir worktrees con cambios sin confirmar en git"), isOn: $settings.skipDirtyWorktrees)
                Toggle(tr("Pular caches de apps abertos agora", "Skip caches of apps that are open",
                          "Omitir cachés de apps abiertas ahora"),
                       isOn: $settings.skipRunningApps)
                LabeledContent(tr("Ao limpar", "When cleaning", "Al limpiar")) {
                    Text(tr("Sempre vai para a Lixeira", "Always goes to the Trash", "Siempre va a la Papelera"))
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
                        .accessibilityLabel(Text(tr("Tirar \(root)", "Remove \(root)", "Quitar \(root)")))
                    }
                }
                Button(tr("Adicionar pasta de projetos…", "Add projects folder…", "Añadir carpeta de proyectos…")) {
                    addDevRoot()
                }
            } header: {
                Text(tr("Pastas de projetos", "Project folders", "Carpetas de proyectos"))
            } footer: {
                Text(tr("Onde procurar worktrees velhas e node_modules parados. Pastas que não existem são ignoradas.",
                        "Where to look for stale worktrees and idle node_modules. Missing folders are ignored.",
                        "Dónde buscar worktrees viejos y node_modules sin uso. Las carpetas que no existen se omiten."))
            }
        }
        .formStyle(.grouped)
    }

    private func addPaths() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = tr("Proteger", "Protect", "Proteger")
        guard panel.runModal() == .OK else { return }
        let date = Fmt.day(Date())
        for url in panel.urls {
            settings.protect(path: url.path, note: tr("Adicionado por você em \(date)", "Added by you on \(date)",
                                                      "Añadido por ti el \(date)"))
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

// MARK: - Pages in the main window

/// "Never delete" as a page of the main window.
struct ProtectionPage: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: "lock.shield", title: tr("Nunca apagar", "Never delete", "Nunca borrar"),
                       detail: tr("Pastas, arquivos e padrões de nome que o AllClean nunca mostra nem move.",
                                  "Folders, files and name patterns AllClean never shows or moves.",
                                  "Carpetas, archivos y patrones de nombre que AllClean nunca muestra ni mueve."))
            ProtectionSettings()
        }
        .navigationTitle(tr("Nunca apagar", "Never delete", "Nunca borrar"))
    }
}

/// The settings as a page of the main window, so they're one click away in the sidebar. The
/// Settings window (⌘,) shows the same sections.
struct SettingsPage: View {
    enum Part: Hashable { case general, updates, about }

    @State private var part = Part.general

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(symbol: "gearshape", title: tr("Ajustes", "Settings", "Ajustes"),
                       detail: tr("Tema, idioma, avisos, onde o AllClean aparece e atualizações.",
                                  "Theme, language, notifications, where AllClean shows up and updates.",
                                  "Tema, idioma, avisos, dónde aparece AllClean y actualizaciones.")) {
                Picker(tr("Seção", "Section", "Sección"), selection: $part) {
                    Text(tr("Geral", "General", "General")).tag(Part.general)
                    Text(tr("Atualizações", "Updates", "Actualizaciones")).tag(Part.updates)
                    Text(tr("Sobre", "About", "Acerca de")).tag(Part.about)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(maxWidth: 420)
            }
            switch part {
            case .general:
                GeneralSettings()
            case .updates:
                UpdateSettings()
            case .about:
                ScrollView {
                    AboutView()
                        .frame(maxWidth: 480)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, Space.xl)
                }
            }
        }
        .navigationTitle(tr("Ajustes", "Settings", "Ajustes"))
    }
}
