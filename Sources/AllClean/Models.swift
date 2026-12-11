import SwiftUI

enum CleanCategory: String, CaseIterable, Identifiable, Codable, Hashable {
    case system, browsers, ai, orphans, developer, oldFiles

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return tr("Lixo do sistema", "System junk")
        case .browsers: return tr("Navegadores", "Browsers")
        case .ai: return tr("Ferramentas de IA", "AI tools")
        case .orphans: return tr("Apps removidos", "Removed apps")
        case .developer: return tr("Desenvolvimento", "Developer")
        case .oldFiles: return tr("Arquivos antigos", "Old files")
        }
    }

    var subtitle: String {
        switch self {
        case .system:
            return tr("Caches de apps, logs e arquivos temporários.",
                      "App caches, logs and temporary files.")
        case .browsers:
            return tr("Cache dos navegadores. Favoritos, senhas e histórico ficam.",
                      "Browser caches. Bookmarks, passwords and history stay.")
        case .ai:
            return tr("Modelos, caches e pastas de ferramentas de IA que ficaram para trás.",
                      "Models, caches and folders left behind by AI tools.")
        case .orphans:
            return tr("Pastas de apps que não estão mais instalados.",
                      "Folders from apps that are no longer installed.")
        case .developer:
            return tr("Worktrees velhas, node_modules parados, Xcode e caches de pacotes.",
                      "Stale worktrees, idle node_modules, Xcode and package caches.")
        case .oldFiles:
            return tr("Instaladores e arquivos grandes esquecidos em Downloads.",
                      "Installers and big forgotten files in Downloads.")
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

    var tint: Color {
        switch self {
        case .system: return Color(red: 0.36, green: 0.49, blue: 0.94)
        case .browsers: return Color(red: 0.75, green: 0.36, blue: 0.80)
        case .ai: return .brand
        case .orphans: return Color(red: 0.88, green: 0.36, blue: 0.36)
        case .developer: return Color(red: 0.93, green: 0.58, blue: 0.16)
        case .oldFiles: return Color(red: 0.55, green: 0.58, blue: 0.64)
        }
    }
}

enum TagKind: Hashable {
    case cache, old, gone, info

    var color: Color {
        switch self {
        case .cache: return .secondary
        case .old: return .orange
        case .gone: return .red
        case .info: return .blue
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

    var displayPath: String { Fmt.tildePath(url.path) }
}

extension Color {
    static let brand = Color(red: 0x34 / 255, green: 0xD6 / 255, blue: 0xA6 / 255)
    static let brandDeep = Color(red: 0x1D / 255, green: 0xB9 / 255, blue: 0x8A / 255)
}
