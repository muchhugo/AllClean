import AppKit
import ServiceManagement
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

/// Where cleaned things go: the Trash (the default) or deleted at once. Turning on "delete for
/// good" asks first; turning it off doesn't. The same choice as "When cleaning" on Windows and Linux.
struct CleanupModeSection: View {
    @EnvironmentObject private var settings: SettingsStore
    @State private var askingDeleteForGood = false

    private var deleteMode: Binding<Bool> {
        Binding(get: { settings.deleteForGood },
                set: { wanted in
                    if wanted { askingDeleteForGood = true } else { settings.deleteForGood = false }
                })
    }

    var body: some View {
        Section {
            Picker(tr("Ao limpar", "When cleaning", "Al limpiar"), selection: deleteMode) {
                Text(tr("Mandar para a Lixeira", "Move to the Trash", "Mover a la Papelera")).tag(false)
                Text(tr("Apagar para sempre", "Delete for good", "Borrar para siempre")).tag(true)
            }
            .pickerStyle(.radioGroup)
            .labelsHidden()
        } header: {
            Text(tr("Ao limpar", "When cleaning", "Al limpiar"))
        } footer: {
            Text(settings.deleteForGood
                 ? tr("Libera o espaço na hora, mas não dá para desfazer. O que está em Nunca apagar continua protegido.",
                      "Frees the space right away, but it can't be undone. Everything in Never delete stays protected.",
                      "Libera el espacio al momento, pero no se puede deshacer. Lo que está en Nunca borrar sigue protegido.")
                 : tr("Dá para restaurar tudo pelo Finder. O espaço volta quando você esvaziar a Lixeira.",
                      "You can restore everything from the Finder. The space comes back when you empty the Trash.",
                      "Puedes restaurarlo todo desde el Finder. El espacio vuelve cuando vacías la Papelera."))
        }
        .alert(tr("Apagar para sempre ao limpar?", "Delete for good when cleaning?", "¿Borrar para siempre al limpiar?"),
               isPresented: $askingDeleteForGood) {
            Button(tr("Apagar para sempre", "Delete for good", "Borrar para siempre"), role: .destructive) {
                settings.deleteForGood = true
            }
            Button(tr("Cancelar", "Cancel", "Cancelar"), role: .cancel) {}
        } message: {
            Text(tr("Daqui em diante, o que você limpar não passa pela Lixeira e não dá para desfazer. Cada limpeza ainda pede confirmação.",
                    "From now on, what you clean skips the Trash and can't be undone. Every cleanup still asks first.",
                    "A partir de ahora, lo que limpies no pasa por la Papelera y no se puede deshacer. Cada limpieza sigue pidiendo confirmación."))
        }
    }
}

/// The switch for the Privacy category, off unless turned on, with what it removes said
/// before it is on. The same switch as on Windows and Linux.
struct PrivacySection: View {
    @EnvironmentObject private var settings: SettingsStore

    var body: some View {
        Section {
            Toggle(tr("Mostrar limpeza de privacidade", "Show privacy cleanup", "Mostrar limpieza de privacidad"),
                   isOn: $settings.showPrivacyCleanup)
        } header: {
            Text(tr("Privacidade", "Privacy", "Privacidad"))
        } footer: {
            Text(tr("Mostra uma categoria com o histórico e os cookies dos navegadores e as listas de itens recentes. Limpar os cookies tira você de todos os sites naquele navegador. Nada vem marcado, só dá para limpar com o navegador fechado, e senhas salvas, favoritos, extensões e preenchimento automático nunca saem. No Firefox, o histórico fica junto com os favoritos, então ele só pode ser apagado pelo próprio Firefox. O histórico do Safari só aparece com o Acesso Total ao Disco.",
                    "Shows a category with the browsers' history and cookies and the lists of recent items. Clearing cookies signs you out of every site in that browser. Nothing comes ticked, a browser must be closed to be cleaned, and saved passwords, bookmarks, extensions and autofill never go. Firefox keeps its history together with the bookmarks, so only Firefox itself can clear it. Safari's history only shows with Full Disk Access.",
                    "Muestra una categoría con el historial y las cookies de los navegadores y las listas de elementos recientes. Borrar las cookies cierra tu sesión en todos los sitios de ese navegador. Nada viene marcado, el navegador tiene que estar cerrado para limpiarlo, y las contraseñas guardadas, los marcadores, las extensiones y el autocompletado nunca se borran. Firefox guarda su historial junto con los marcadores, así que solo Firefox puede borrarlo. El historial de Safari solo aparece con el Acceso total al disco."))
        }
    }
}

/// Opening AllClean when the Mac starts. The same switch as on Windows and Linux.
struct StartAtLoginSection: View {
    @ObservedObject private var login = LaunchAtLogin.shared

    private var enabled: Binding<Bool> {
        Binding(get: { login.isEnabled }, set: { login.set($0) })
    }

    var body: some View {
        Section {
            Toggle(tr("Abrir o AllClean quando o Mac ligar", "Open AllClean when the Mac starts",
                      "Abrir AllClean al encender el Mac"), isOn: enabled)
                .disabled(login.isChanging)
            if login.needsApproval {
                Button(tr("Permitir em Ajustes do Sistema…", "Allow in System Settings…",
                          "Permitir en Ajustes del Sistema…")) {
                    SMAppService.openSystemSettingsLoginItems()
                }
            }
        } header: {
            Text(tr("Início", "Startup", "Inicio"))
        } footer: {
            Text(login.needsApproval
                 ? tr("O macOS pede que você permita o AllClean em Itens de Início.",
                      "macOS asks you to allow AllClean in Login Items.",
                      "macOS te pide permitir AllClean en Ítems de inicio.")
                 : tr("Ele entra nos Itens de Início do macOS, onde você também pode tirar.",
                      "It goes into macOS Login Items, where you can also turn it off.",
                      "Entra en los Ítems de inicio de macOS, donde también puedes quitarlo."))
        }
        .onAppear { login.refresh() }
    }
}

struct GeneralSettings: View {
    @EnvironmentObject private var settings: SettingsStore

    var body: some View {
        Form {
            CleanupModeSection()
            PrivacySection()
            StartAtLoginSection()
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
                Text(tr("O AllClean pula tudo que estiver aqui e se recusa a remover esses itens.",
                        "AllClean skips everything listed here and refuses to remove these items.",
                        "AllClean omite todo lo que esté aquí y se niega a quitar estos elementos."))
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
            Divider()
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
                       detail: tr("Para onde vai o que você limpa, início com o Mac, tema, idioma, avisos e atualizações.",
                                  "Where cleaned files go, opening at login, theme, language, notifications and updates.",
                                  "A dónde va lo que limpias, inicio con el Mac, tema, idioma, avisos y actualizaciones.")) {
                Picker(tr("Seção", "Section", "Sección"), selection: $part) {
                    Text(tr("Geral", "General", "General")).tag(Part.general)
                    Text(tr("Atualizações", "Updates", "Actualizaciones")).tag(Part.updates)
                    Text(tr("Sobre", "About", "Acerca de")).tag(Part.about)
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .frame(maxWidth: 420)
            }
            Divider()
            switch part {
            case .general:
                GeneralSettings()
            case .updates:
                UpdateSettings()
            case .about:
                ScrollView {
                    VStack(spacing: Space.l) {
                        AboutView()
                        Button(tr("Ver o tour de novo", "Show the tour again", "Ver el recorrido otra vez")) {
                            SettingsStore.shared.onboardingDone = false
                        }
                        .secondaryButton()
                    }
                    .frame(maxWidth: 480)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, Space.xl)
                }
            }
        }
        .navigationTitle(tr("Ajustes", "Settings", "Ajustes"))
    }
}
