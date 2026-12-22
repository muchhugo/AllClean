import SwiftUI

enum CleanCategory: String, CaseIterable, Identifiable, Codable, Hashable {
    case system, browsers, ai, orphans, developer, oldFiles, privacy

    var id: String { rawValue }

    /// The categories that hold space to free: the overview's chart and cards, the menu bar and
    /// the scan animation. Privacy is about what browsers remember, so it isn't one of them.
    static let spaceCategories: [CleanCategory] = [.system, .browsers, .ai, .orphans, .developer, .oldFiles]

    /// The categories in the sidebar: Privacy only when it is turned on in Settings.
    static func shown(privacy: Bool) -> [CleanCategory] {
        privacy ? spaceCategories + [.privacy] : spaceCategories
    }

    var title: String {
        switch self {
        case .system: return tr("Lixo do sistema", "System junk", "Basura del sistema")
        case .browsers: return tr("Navegadores", "Browsers", "Navegadores")
        case .ai: return tr("Ferramentas de IA", "AI tools", "Herramientas de IA")
        case .orphans: return tr("Apps removidos", "Removed apps", "Apps eliminadas")
        case .developer: return tr("Desenvolvimento", "Developer", "Desarrollo")
        case .oldFiles: return tr("Arquivos antigos", "Old files", "Archivos antiguos")
        case .privacy: return tr("Privacidade", "Privacy", "Privacidad")
        }
    }

    var subtitle: String {
        switch self {
        case .system:
            return tr("Caches de apps, logs e arquivos temporários.",
                      "App caches, logs and temporary files.",
                      "Cachés de apps, registros y archivos temporales.")
        case .browsers:
            return tr("Cache dos navegadores. Favoritos, senhas e histórico ficam.",
                      "Browser caches. Bookmarks, passwords and history stay.",
                      "Cachés de los navegadores. Los marcadores, las contraseñas y el historial se quedan.")
        case .ai:
            return tr("Modelos, caches e pastas de ferramentas de IA que ficaram para trás.",
                      "Models, caches and folders left behind by AI tools.",
                      "Modelos, cachés y carpetas que dejaron atrás las herramientas de IA.")
        case .orphans:
            return tr("Caches, ajustes e dados que apps já desinstalados deixaram na Biblioteca.",
                      "Caches, settings and data left in the Library by apps you already uninstalled.",
                      "Cachés, ajustes y datos que dejaron en la Biblioteca apps ya desinstaladas.")
        case .developer:
            return tr("Worktrees velhas, node_modules parados, Xcode e caches de pacotes.",
                      "Stale worktrees, idle node_modules, Xcode and package caches.",
                      "Worktrees viejos, node_modules sin uso, Xcode y cachés de paquetes.")
        case .oldFiles:
            return tr("Instaladores e arquivos grandes esquecidos em Downloads.",
                      "Installers and big forgotten files in Downloads.",
                      "Instaladores y archivos grandes olvidados en Descargas.")
        case .privacy:
            return tr("Histórico, cookies e itens recentes. Nada vem marcado, e senhas e favoritos sempre ficam.",
                      "History, cookies and recent items. Nothing comes ticked, and passwords and bookmarks always stay.",
                      "Historial, cookies y elementos recientes. Nada viene marcado, y las contraseñas y los marcadores siempre se quedan.")
        }
    }

    var symbol: String {
        switch self {
        case .system: return "trash"
        case .browsers: return "globe"
        case .ai: return "sparkles"
        case .orphans: return "app.dashed"
        case .developer: return "hammer"
        case .oldFiles: return "clock.arrow.circlepath"
        case .privacy: return "eye.slash"
        }
    }
}

enum TagKind: Hashable {
    case cache, old, gone, info

    var color: Color {
        switch self {
        case .cache, .info: return .secondary
        case .old: return .orange
        case .gone: return .brand
        }
    }
}

struct FoundItem: Identifiable, Hashable {
    var id: String { url.path }
    let url: URL
    let name: String
    let category: CleanCategory
    /// Can shrink when part of it is removed from another page.
    var size: Int64
    let lastModified: Date?
    let tag: String
    let tagKind: TagKind
    /// Something the owning app recreates by itself (safe for the one-click clean).
    let isSafeCache: Bool
    let preselect: Bool
    /// For git worktrees: the main repository, so we can run `git worktree prune` afterwards.
    var gitRepo: URL? = nil
    /// The `.app` that owns the item, so the list can show its icon.
    var appIcon: String? = nil
    /// Why a place is worth a look before it goes, shown in place of its path.
    var note: String? = nil
    /// Only shown, never ticked or cleaned: a privacy item whose browser is open.
    var readOnly: Bool = false
    /// For a privacy item: what cleaning it takes away, said before it goes
    /// ("You'll be signed out of every site in Google Chrome").
    var privacyLoss: String? = nil

    var displayPath: String { Fmt.tildePath(url.path) }
}

/// Pages for things to do on demand. What an analysis finds lives in `CleanCategory` and
/// `ReviewGroup` instead.
enum Tool: String, CaseIterable, Identifiable, Hashable {
    case uninstaller, diskMap, trashes, loginItems

    var id: String { rawValue }

    var title: String {
        switch self {
        case .uninstaller: return tr("Desinstalar apps", "Uninstall apps", "Desinstalar apps")
        case .diskMap: return tr("Mapa do disco", "Disk map", "Mapa del disco")
        case .trashes: return tr("Lixeiras", "Trash bins", "Papeleras")
        case .loginItems: return tr("Itens de login", "Login items", "Elementos de inicio")
        }
    }

    var symbol: String {
        switch self {
        case .uninstaller: return "app.badge.checkmark"
        case .diskMap: return "square.split.2x2"
        case .trashes: return "xmark.bin"
        case .loginItems: return "power"
        }
    }
}

/// What a full analysis adds to the quick one. Each group opens its own page, and nothing in
/// it is ever picked for you or cleaned with one click: each needs a look first.
/// The raw values are saved in the custom scan choice and named by the build's smoke test.
enum ReviewGroup: String, CaseIterable, Identifiable, Codable, Hashable {
    case largeFiles, duplicates, suggestedApps, branches

    var id: String { rawValue }

    var title: String {
        switch self {
        case .largeFiles: return tr("Arquivos grandes", "Large files", "Archivos grandes")
        case .duplicates: return tr("Duplicados", "Duplicates", "Duplicados")
        case .suggestedApps: return tr("Apps para revisar", "Apps to review", "Apps para revisar")
        case .branches: return tr("Branches e worktrees", "Branches and worktrees", "Ramas y worktrees")
        }
    }

    var subtitle: String {
        switch self {
        case .largeFiles:
            return tr("Vídeos, imagens de disco e outros arquivos grandes na sua pasta pessoal.",
                      "Videos, disk images and other large files in your home folder.",
                      "Vídeos, imágenes de disco y otros archivos grandes en tu carpeta personal.")
        case .duplicates:
            return tr("Arquivos iguais em mais de um lugar. Uma cópia de cada sempre fica.",
                      "Identical files in more than one place. One copy of each always stays.",
                      "Archivos iguales en más de un lugar. Una copia de cada uno siempre se queda.")
        case .suggestedApps:
            return tr("Apps que você não abre há meses ou que guardam muito cache.",
                      "Apps you haven't opened in months or that keep a lot of cache.",
                      "Apps que no abres desde hace meses o que guardan mucha caché.")
        case .branches:
            return tr("Branches já integradas e worktrees paradas nos seus projetos.",
                      "Merged branches and idle worktrees in your projects.",
                      "Ramas ya integradas y worktrees sin uso en tus proyectos.")
        }
    }

    var symbol: String {
        switch self {
        case .largeFiles: return "doc.zipper"
        case .duplicates: return "doc.on.doc"
        case .suggestedApps: return "app.badge"
        case .branches: return "arrow.triangle.branch"
        }
    }

    /// One system color per group, next to the cleanup categories' colors.
    var tint: Color {
        switch self {
        case .largeFiles: return .indigo
        case .duplicates: return .mint
        case .suggestedApps: return .brown
        case .branches: return .green
        }
    }

    /// The order a full analysis runs them in: the quick ones first, so most of the page
    /// fills in early, and the duplicates, which read whole files, last.
    static let runOrder: [ReviewGroup] = [.branches, .suggestedApps, .largeFiles, .duplicates]

    /// The engine step that lists this group, or nothing for the apps, which come from the
    /// app listing.
    var engineStep: Engine.ReviewStep? {
        switch self {
        case .largeFiles: return .largeFiles
        case .duplicates: return .duplicates
        case .branches: return .branches
        case .suggestedApps: return nil
        }
    }
}

/// How much an analysis looks at. The quick one is the cleanup categories alone; the full one
/// adds every review group after the quick results are on screen; the custom one adds the
/// groups the person ticked.
enum ScanMode: String, CaseIterable, Identifiable, Codable, Hashable {
    case quick, full, custom

    var id: String { rawValue }

    /// The name on the mode picker.
    var title: String {
        switch self {
        case .quick: return tr("Rápida", "Quick", "Rápido")
        case .full: return tr("Completa", "Full", "Completo")
        case .custom: return tr("Personalizada", "Custom", "Personalizado")
        }
    }

    /// The name in a sentence or a menu, like "análise completa".
    var scanName: String {
        switch self {
        case .quick: return tr("análise rápida", "quick scan", "análisis rápido")
        case .full: return tr("análise completa", "full scan", "análisis completo")
        case .custom: return tr("análise personalizada", "custom scan", "análisis personalizado")
        }
    }

    /// The name on its own, like a menu item: "Análise completa".
    var menuTitle: String {
        switch self {
        case .quick: return tr("Análise rápida", "Quick scan", "Análisis rápido")
        case .full: return tr("Análise completa", "Full scan", "Análisis completo")
        case .custom: return tr("Análise personalizada", "Custom scan", "Análisis personalizado")
        }
    }

    /// One line on what the mode looks at.
    var detail: String {
        switch self {
        case .quick:
            return tr("Caches, lixo, restos de apps e Downloads esquecidos. Leva poucos segundos.",
                      "Caches, junk, app leftovers and forgotten Downloads. Takes a few seconds.",
                      "Cachés, basura, restos de apps y Descargas olvidadas. Tarda pocos segundos.")
        case .full:
            return tr("Tudo da rápida, mais arquivos grandes, duplicados, apps e branches. Os primeiros resultados aparecem logo.",
                      "Everything in the quick scan, plus large files, duplicates, apps and branches. The first results show right away.",
                      "Todo lo del rápido, más archivos grandes, duplicados, apps y ramas. Los primeros resultados aparecen enseguida.")
        case .custom:
            return tr("Tudo da rápida, mais os grupos que você marcar.",
                      "Everything in the quick scan, plus the groups you tick.",
                      "Todo lo del rápido, más los grupos que marques.")
        }
    }

    /// The review groups that run after the quick part, in the order they run.
    func groups(custom: Set<ReviewGroup>) -> [ReviewGroup] {
        switch self {
        case .quick: return []
        case .full: return ReviewGroup.runOrder
        case .custom: return ReviewGroup.runOrder.filter { custom.contains($0) }
        }
    }
}
