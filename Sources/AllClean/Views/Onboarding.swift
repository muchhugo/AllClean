import SwiftUI

// MARK: - First-launch tour

/// Shows the tour over the main window until the person finishes or skips it.
/// Settings › About can show it again. The build's smoke test skips it, unless the tour
/// is one of the pages it was asked to open.
struct OnboardingPresenter: ViewModifier {
    @ObservedObject var settings: SettingsStore
    @ObservedObject private var trigger = OnboardingTrigger.shared
    /// The tour waits for the entrance to finish, so the two don't play at once.
    @State private var entranceDone = false

    private var underTest: Bool {
        ProcessInfo.processInfo.environment["ALLCLEAN_TEST_SAMPLES"] != nil
    }

    private var showing: Binding<Bool> {
        Binding(get: { (entranceDone && !settings.onboardingDone && !underTest) || trigger.shownByTest },
                set: { shown in
                    if !shown {
                        settings.onboardingDone = true
                        trigger.shownByTest = false
                    }
                })
    }

    func body(content: Content) -> some View {
        content
            .task {
                try? await Task.sleep(for: .milliseconds(1100))
                entranceDone = true
            }
            .sheet(isPresented: showing) {
                OnboardingView {
                    settings.onboardingDone = true
                    trigger.shownByTest = false
                }
            }
    }
}

/// Lets the smoke test open the tour on purpose, to take its picture.
@MainActor
final class OnboardingTrigger: ObservableObject {
    static let shared = OnboardingTrigger()
    @Published var shownByTest = false
    private init() {}
}

/// Five short steps: what AllClean does, how a cleanup goes, where things go, Full Disk Access
/// with its live status, and the tools. The last step has the "open when the Mac starts" switch.
/// Skippable at any step.
struct OnboardingView: View {
    let done: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var settings = SettingsStore.shared
    @ObservedObject private var login = LaunchAtLogin.shared
    @State private var step = 0
    @State private var forward = true

    private var steps: [OnboardingStep] { OnboardingStep.all }

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                OnboardingStepView(step: steps[step]) {
                    extras(for: step)
                }
                .id(step)
                .transition(slide)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipped()

            footer
        }
        .frame(width: 560, height: 470)
        .onAppear { login.refresh() }
    }

    private var slide: AnyTransition {
        if reduceMotion { return .opacity }
        return .asymmetric(insertion: .move(edge: forward ? .trailing : .leading).combined(with: .opacity),
                           removal: .move(edge: forward ? .leading : .trailing).combined(with: .opacity))
    }

    @ViewBuilder
    private func extras(for index: Int) -> some View {
        if steps[index].showsDiskAccess {
            DiskAccessStatus()
        } else if index == steps.count - 1 {
            lastStepExtras
        }
    }

    private var lastStepExtras: some View {
        Toggle(tr("Abrir o AllClean quando o Mac ligar", "Open AllClean when the Mac starts",
                  "Abrir AllClean al encender el Mac"),
               isOn: Binding(get: { login.isEnabled }, set: { login.set($0) }))
            .toggleStyle(.switch)
            .disabled(login.isChanging)
            .padding(.horizontal, Space.l)
            .padding(.vertical, Space.m)
            .panel()
            .frame(maxWidth: 380)
    }

    private var footer: some View {
        HStack(spacing: Space.m) {
            if step < steps.count - 1 {
                Button(tr("Pular", "Skip", "Omitir"), action: done)
                    .buttonStyle(.link)
                    .keyboardShortcut(.cancelAction)
            }
            Spacer()
            PageDots(count: steps.count, current: step)
            Spacer()
            if step > 0 {
                Button(tr("Voltar", "Back", "Atrás")) { go(to: step - 1) }
                    .secondaryButton()
            }
            Button(step == steps.count - 1 ? tr("Começar", "Get started", "Empezar")
                                           : tr("Continuar", "Continue", "Continuar")) {
                if step == steps.count - 1 { done() } else { go(to: step + 1) }
            }
            .primaryButton()
            .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .background(.bar)
    }

    private func go(to next: Int) {
        forward = next > step
        withAnimation(reduceMotion ? .easeOut(duration: 0.15) : .spring(response: 0.42, dampingFraction: 0.86)) {
            step = next
        }
    }
}

struct OnboardingStep {
    var symbol: String?
    var tint: Color
    var title: String
    var detail: String
    var points: [(symbol: String, text: String)]
    /// Shows whether Full Disk Access is on, with a button to System Settings.
    var showsDiskAccess = false

    @MainActor
    static var all: [OnboardingStep] {
        [
            OnboardingStep(symbol: nil, tint: .brand,
                           title: tr("Boas-vindas ao AllClean", "Welcome to AllClean", "Te damos la bienvenida a AllClean"),
                           detail: tr("Ele acha o que ocupa espaço à toa no seu Mac. Nada sai sem você ver antes.",
                                      "It finds what takes up space for nothing on your Mac. Nothing goes before you see it.",
                                      "Encuentra lo que ocupa espacio sin motivo en tu Mac. Nada se va sin que lo veas antes."),
                           points: []),
            OnboardingStep(symbol: "magnifyingglass", tint: .brand,
                           title: tr("Analise quando quiser", "Scan whenever you like", "Analiza cuando quieras"),
                           detail: tr("A análise rápida leva segundos. A completa também procura arquivos grandes, duplicados, apps parados e branches velhas. Clique em Analisar ou use ⌘R.",
                                      "The quick scan takes seconds. The full one also looks for large files, duplicates, idle apps and old branches. Click Scan or press ⌘R.",
                                      "El análisis rápido tarda segundos. El completo también busca archivos grandes, duplicados, apps sin uso y ramas viejas. Haz clic en Analizar o usa ⌘R."),
                           points: [
                               ("shippingbox", tr("Caches de apps, navegadores e IA", "App, browser and AI caches",
                                                  "Cachés de apps, navegadores e IA")),
                               ("app.dashed", tr("Restos de apps que você já apagou", "Leftovers of apps you deleted",
                                                 "Restos de apps que ya borraste")),
                               ("hammer", tr("Pastas de projetos paradas", "Idle project folders",
                                             "Carpetas de proyectos sin uso")),
                           ]),
            OnboardingStep(symbol: "trash", tint: .orange,
                           title: tr("Você decide o que sai", "You decide what goes", "Tú decides qué se va"),
                           detail: tr("Por padrão, tudo vai para a Lixeira e dá para restaurar. Nos Ajustes você pode trocar para apagar para sempre.",
                                      "By default everything goes to the Trash and can be restored. In Settings you can switch to deleting for good.",
                                      "Por defecto, todo va a la Papelera y se puede restaurar. En Ajustes puedes cambiar a borrar para siempre."),
                           points: [
                               ("lock.shield", tr("O que está em Nunca apagar fica sempre de fora",
                                                  "Anything in Never delete is always left out",
                                                  "Lo que está en Nunca borrar siempre queda fuera")),
                               ("clock", tr("O que mudou nos últimos dias é pulado", "Anything changed in the last few days is skipped",
                                            "Lo que cambió en los últimos días se omite")),
                           ]),
            OnboardingStep(symbol: "lock.open", tint: .brand,
                           title: tr("Acesso Total ao Disco", "Full Disk Access", "Acceso total al disco"),
                           detail: tr("Sem ele, o AllClean não vê os caches do Safari, do Mail e de alguns apps. Libere o AllClean em Ajustes do Sistema › Privacidade e Segurança › Acesso Total ao Disco e volte aqui.",
                                      "Without it, AllClean can't see Safari, Mail and some app caches. Allow AllClean in System Settings › Privacy & Security › Full Disk Access, then come back here.",
                                      "Sin él, AllClean no ve las cachés de Safari, de Mail ni de algunas apps. Permite AllClean en Ajustes del Sistema › Privacidad y seguridad › Acceso total al disco y vuelve aquí."),
                           points: [], showsDiskAccess: true),
            OnboardingStep(symbol: "wrench.and.screwdriver", tint: .teal,
                           title: tr("Ferramentas para ir além", "Tools to go further", "Herramientas para ir más allá"),
                           detail: tr("Na barra lateral: desinstalar apps, mapa do disco, lixeiras e itens de login. O que a análise acha fica em Limpeza.",
                                      "In the sidebar: uninstall apps, disk map, trash bins and login items. What a scan finds is under Cleanup.",
                                      "En la barra lateral: desinstalar apps, mapa del disco, papeleras y elementos de inicio. Lo que encuentra el análisis está en Limpieza."),
                           points: []),
        ]
    }
}

private struct OnboardingStepView<Extras: View>: View {
    let step: OnboardingStep
    @ViewBuilder let extras: () -> Extras

    var body: some View {
        VStack(spacing: Space.l) {
            Spacer(minLength: Space.l)
            if let symbol = step.symbol {
                IconTile(symbol: symbol, tint: step.tint, size: 64)
            } else {
                BrandTile(size: 88)
                    .shadow(color: Color.brand.opacity(0.22), radius: 16, y: 6)
            }
            VStack(spacing: Space.s) {
                Text(step.title)
                    .font(.system(size: Tokens.Typography.title, weight: .semibold))
                    .multilineTextAlignment(.center)
                    .accessibilityAddTraits(.isHeader)
                Text(step.detail)
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 420)
            }
            if !step.points.isEmpty {
                VStack(alignment: .leading, spacing: Space.s) {
                    ForEach(step.points.indices, id: \.self) { index in
                        Label(step.points[index].text, systemImage: step.points[index].symbol)
                            .font(.callout)
                    }
                }
                .padding(.top, Space.xs)
            }
            extras()
            Spacer(minLength: Space.l)
        }
        .padding(.horizontal, Space.xxl)
    }
}

/// The tour's Full Disk Access status. It reads the access again when it shows, and AllClean
/// reads it each time it comes back to the front, so it turns on while the step is open.
private struct DiskAccessStatus: View {
    @ObservedObject private var model = AppModel.shared

    var body: some View {
        HStack(spacing: Space.m) {
            Image(systemName: model.hasFullDiskAccess ? "checkmark.circle.fill" : "lock")
                .foregroundStyle(model.hasFullDiskAccess ? Color.brand : Color.secondary)
                .accessibilityHidden(true)
            Text(model.hasFullDiskAccess
                 ? tr("O AllClean já tem Acesso Total ao Disco.", "AllClean has Full Disk Access.",
                      "AllClean ya tiene acceso total al disco.")
                 : tr("O AllClean ainda não tem Acesso Total ao Disco.", "AllClean doesn't have Full Disk Access yet.",
                      "AllClean aún no tiene acceso total al disco."))
                .font(.callout)
                .frame(maxWidth: .infinity, alignment: .leading)
            if !model.hasFullDiskAccess {
                Button(tr("Abrir Ajustes", "Open Settings", "Abrir Ajustes")) {
                    model.openFullDiskAccessSettings()
                }
                .secondaryButton()
                .fixedSize()
            }
        }
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.m)
        .panel()
        .frame(maxWidth: 420)
        .onAppear { model.refreshFullDiskAccess() }
    }
}

/// Small dots that show which step of the tour is open.
private struct PageDots: View {
    let count: Int
    let current: Int

    var body: some View {
        HStack(spacing: 6) {
            ForEach(0..<count, id: \.self) { index in
                Capsule()
                    .fill(index == current ? Color.brand : Color.secondary.opacity(0.3))
                    .frame(width: index == current ? 18 : 6, height: 6)
            }
        }
        .animation(.easeOut(duration: 0.2), value: current)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(tr("Passo \(current + 1) de \(count)", "Step \(current + 1) of \(count)",
                                    "Paso \(current + 1) de \(count)")))
    }
}
