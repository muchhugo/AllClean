import SwiftUI

struct UpdateSettings: View {
    @EnvironmentObject private var settings: SettingsStore
    @EnvironmentObject private var updater: Updater

    var body: some View {
        Form {
            Section {
                LabeledContent(tr("Versão instalada", "Installed version", "Versión instalada"),
                               value: Updater.currentVersion)
                LabeledContent(tr("Situação", "Status", "Estado")) {
                    UpdateStatus()
                }
                HStack {
                    Button(tr("Procurar agora", "Check now", "Buscar ahora")) {
                        Task { await updater.check() }
                    }
                    .disabled(updater.state == .checking)
                    if let last = updater.lastCheck {
                        Text(tr("Última vez \(Fmt.relative(last))", "Last checked \(Fmt.relative(last))",
                                "Última comprobación \(Fmt.relative(last))"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            }
            Section {
                Toggle(tr("Procurar novas versões sozinho", "Check for new versions automatically",
                          "Buscar versiones nuevas automáticamente"),
                       isOn: $settings.checkForUpdates)
            } footer: {
                Text(tr("O AllClean olha os releases de github.com/muchhugo/AllClean e avisa quando sai uma versão nova. Ele não baixa nem instala nada: o botão abre a página do release no navegador.",
                        "AllClean looks at the releases on github.com/muchhugo/AllClean and tells you when a new version is out. It doesn't download or install anything: the button opens the release page in your browser.",
                        "AllClean revisa las versiones publicadas en github.com/muchhugo/AllClean y te avisa cuando sale una nueva. No descarga ni instala nada: el botón abre la página de la versión en tu navegador."))
            }
        }
        .formStyle(.grouped)
    }
}

/// One line with the update state and the next step, if any.
struct UpdateStatus: View {
    @EnvironmentObject private var updater: Updater

    var body: some View {
        HStack(spacing: Space.s) {
            switch updater.state {
            case .idle:
                Text(tr("Ainda não verificado", "Not checked yet", "Aún no comprobado")).foregroundStyle(.secondary)
            case .checking:
                ProgressView().controlSize(.small)
                Text(tr("Procurando…", "Checking…", "Buscando…")).foregroundStyle(.secondary)
            case .upToDate:
                Text(tr("Você está na versão mais nova", "You're on the latest version",
                        "Tienes la versión más reciente")).foregroundStyle(.secondary)
            case .available:
                Text(tr("Versão \(updater.availableRelease?.version ?? "") disponível",
                        "Version \(updater.availableRelease?.version ?? "") available",
                        "Versión \(updater.availableRelease?.version ?? "") disponible"))
                Button(tr("Baixar no GitHub", "Download from GitHub", "Descargar en GitHub")) {
                    updater.openReleasePage()
                }
            case .failed:
                Text(tr("Não deu para falar com o GitHub agora.", "Couldn't reach GitHub right now.",
                        "No se pudo conectar con GitHub ahora."))
                    .foregroundStyle(.secondary)
            }
        }
    }
}

/// Shown above the main window's content when a new version exists.
struct UpdateBanner: View {
    let release: Release
    @EnvironmentObject private var updater: Updater

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: "arrow.down.circle").foregroundStyle(Color.brand)
            Text(tr("O AllClean \(release.version) já saiu.", "AllClean \(release.version) is out.",
                    "Ya salió AllClean \(release.version)."))
                .font(.callout)
            Spacer()
            Button(tr("Baixar no GitHub", "Download from GitHub", "Descargar en GitHub")) { updater.openReleasePage() }
                .controlSize(.small)
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.s)
        .background(Color.brandIce)
        .overlay(alignment: .bottom) { Divider() }
    }
}

struct AboutView: View {
    private static let repository = URL(string: "https://github.com/muchhugo/AllClean")!

    var body: some View {
        VStack(spacing: Space.l) {
            BrandTile(size: 96)
            VStack(spacing: Space.xs) {
                Text("AllClean").font(.title.weight(.semibold))
                Text(tr("Versão \(Updater.currentVersion) · motor \(Engine.version)",
                        "Version \(Updater.currentVersion) · engine \(Engine.version)",
                        "Versión \(Updater.currentVersion) · motor \(Engine.version)"))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .textSelection(.enabled)
            }
            Text(tr("Limpador de Mac de código aberto. Tudo que sai vai para a Lixeira.",
                    "Open source Mac cleaner. Everything it removes goes to the Trash.",
                    "Limpiador de Mac de código abierto. Todo lo que borra va a la Papelera."))
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
            VStack(spacing: Space.xs) {
                Text(tr("Feito por Hugo Masuk", "Made by Hugo Masuk", "Hecho por Hugo Masuk"))
                    .font(.body.weight(.medium))
                Link("github.com/muchhugo/AllClean", destination: Self.repository)
            }
            Text(tr("Licença MIT", "MIT License", "Licencia MIT"))
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .padding(Space.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
