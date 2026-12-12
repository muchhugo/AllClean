import SwiftUI

enum CleanCategory: String, CaseIterable, Identifiable, Codable, Hashable {
    case system, browsers, ai, orphans, developer, oldFiles

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return tr("Lixo do sistema", "System junk", "Basura del sistema")
        case .browsers: return tr("Navegadores", "Browsers", "Navegadores")
        case .ai: return tr("Ferramentas de IA", "AI tools", "Herramientas de IA")
        case .orphans: return tr("Apps removidos", "Removed apps", "Apps eliminadas")
        case .developer: return tr("Desenvolvimento", "Developer", "Desarrollo")
        case .oldFiles: return tr("Arquivos antigos", "Old files", "Archivos antiguos")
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
    let size: Int64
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

    var displayPath: String { Fmt.tildePath(url.path) }
}

enum Tool: String, CaseIterable, Identifiable, Hashable {
    case uninstaller, largeFiles, diskMap, duplicates, trashes, loginItems, branches

    var id: String { rawValue }

    var title: String {
        switch self {
        case .uninstaller: return tr("Desinstalar apps", "Uninstall apps", "Desinstalar apps")
        case .largeFiles: return tr("Arquivos grandes", "Large files", "Archivos grandes")
        case .diskMap: return tr("Mapa do disco", "Disk map", "Mapa del disco")
        case .duplicates: return tr("Duplicados", "Duplicates", "Duplicados")
        case .trashes: return tr("Lixeiras", "Trash bins", "Papeleras")
        case .loginItems: return tr("Itens de login", "Login items", "Elementos de inicio")
        case .branches: return tr("Branches e worktrees", "Branches and worktrees", "Ramas y worktrees")
        }
    }

    var symbol: String {
        switch self {
        case .uninstaller: return "app.badge.checkmark"
        case .largeFiles: return "doc.zipper"
        case .diskMap: return "square.split.2x2"
        case .duplicates: return "doc.on.doc"
        case .trashes: return "xmark.bin"
        case .loginItems: return "power"
        case .branches: return "arrow.triangle.branch"
        }
    }
}
