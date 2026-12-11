import Foundation

/// A well-known place on disk that is often worth cleaning.
struct KnownLocation {
    let name: String
    let path: String
    let category: CleanCategory
    /// Recreated by its app on demand, so removing it is safe.
    let isCache: Bool
    /// Apps or tools that own this folder. Empty means "nothing to check".
    let apps: [String]

    init(_ name: String, _ path: String, _ category: CleanCategory, cache: Bool, apps: [String] = []) {
        self.name = name
        self.path = path
        self.category = category
        self.isCache = cache
        self.apps = apps
    }
}

enum Catalog {
    private static let chrome = ["com.google.Chrome", "Google Chrome"]
    private static let cursor = ["Cursor", "com.todesktop.230313mzl4w4u92"]
    private static let lmStudio = ["LM Studio", "ai.elementlabs.lmstudio"]
    private static let vscode = ["Visual Studio Code", "com.microsoft.VSCode"]
    private static let claudeApp = ["Claude", "com.anthropic.claudefordesktop"]

    static let locations: [KnownLocation] = [
        // Browsers
        KnownLocation("Google Chrome", "~/Library/Caches/Google/Chrome", .browsers, cache: true, apps: chrome),
        KnownLocation(tr("Chrome: cache de service workers", "Chrome: service worker cache"),
                      "~/Library/Application Support/Google/Chrome/Default/Service Worker/CacheStorage", .browsers, cache: true, apps: chrome),
        KnownLocation(tr("Chrome: cache de código", "Chrome: code cache"),
                      "~/Library/Application Support/Google/Chrome/Default/Code Cache", .browsers, cache: true, apps: chrome),
        KnownLocation("Safari", "~/Library/Caches/com.apple.Safari", .browsers, cache: true),
        KnownLocation("Firefox", "~/Library/Caches/Firefox", .browsers, cache: true, apps: ["org.mozilla.firefox", "Firefox"]),
        KnownLocation("Brave", "~/Library/Caches/BraveSoftware", .browsers, cache: true, apps: ["com.brave.Browser", "Brave Browser"]),
        KnownLocation("Arc", "~/Library/Caches/Arc", .browsers, cache: true, apps: ["company.thebrowser.Browser", "Arc"]),
        KnownLocation(tr("Arc: cache de páginas", "Arc: page cache"), "~/Library/Caches/company.thebrowser.Browser", .browsers,
                      cache: true, apps: ["company.thebrowser.Browser", "Arc"]),
        KnownLocation("Microsoft Edge", "~/Library/Caches/Microsoft Edge", .browsers, cache: true, apps: ["com.microsoft.edgemac", "Microsoft Edge"]),
        KnownLocation("Opera", "~/Library/Caches/com.operasoftware.Opera", .browsers, cache: true, apps: ["com.operasoftware.Opera", "Opera"]),
        KnownLocation("Vivaldi", "~/Library/Caches/Vivaldi", .browsers, cache: true, apps: ["com.vivaldi.Vivaldi", "Vivaldi"]),
        KnownLocation("Dia", "~/Library/Caches/company.thebrowser.dia", .browsers, cache: true, apps: ["company.thebrowser.dia", "Dia"]),

        // AI tools
        KnownLocation(tr("Modelos do Ollama", "Ollama models"), "~/.ollama/models", .ai, cache: false,
                      apps: ["Ollama", "bin:ollama", "com.electron.ollama"]),
        KnownLocation(tr("Ollama: cache do app", "Ollama: app cache"), "~/Library/Caches/com.electron.ollama", .ai, cache: true,
                      apps: ["Ollama", "com.electron.ollama"]),
        KnownLocation(tr("Cache do Hugging Face", "Hugging Face cache"), "~/.cache/huggingface", .ai, cache: false),
        KnownLocation(tr("Modelos do LM Studio", "LM Studio models"), "~/.lmstudio/models", .ai, cache: false, apps: lmStudio),
        KnownLocation(tr("LM Studio: dados", "LM Studio: data"), "~/Library/Application Support/LM Studio", .ai, cache: false, apps: lmStudio),
        KnownLocation(tr("LM Studio: cache", "LM Studio: cache"), "~/.cache/lm-studio", .ai, cache: false, apps: lmStudio),
        KnownLocation(tr("Cursor: cache", "Cursor: cache"), "~/Library/Application Support/Cursor/Cache", .ai, cache: true, apps: cursor),
        KnownLocation(tr("Cursor: dados em cache", "Cursor: cached data"), "~/Library/Application Support/Cursor/CachedData", .ai, cache: true, apps: cursor),
        KnownLocation(tr("Cursor: extensões", "Cursor: extensions"), "~/.cursor/extensions", .ai, cache: false, apps: cursor),
        KnownLocation(tr("Claude Code: conversas antigas", "Claude Code: old conversations"), "~/.claude/projects", .ai, cache: false,
                      apps: ["bin:claude", "Claude"]),
        KnownLocation(tr("Claude (app): cache", "Claude (app): cache"), "~/Library/Application Support/Claude/Cache", .ai, cache: true, apps: claudeApp),
        KnownLocation(tr("Claude (app): cache de código", "Claude (app): code cache"), "~/Library/Application Support/Claude/Code Cache", .ai,
                      cache: true, apps: claudeApp),
        KnownLocation(tr("ChatGPT (app): cache", "ChatGPT (app): cache"), "~/Library/Caches/com.openai.chat", .ai, cache: true,
                      apps: ["ChatGPT", "com.openai.chat"]),
        KnownLocation(tr("Sessões do Codex", "Codex sessions"), "~/.codex/sessions", .ai, cache: false, apps: ["bin:codex", "Codex"]),
        KnownLocation(tr("Windsurf: cache", "Windsurf: cache"), "~/Library/Application Support/Windsurf/Cache", .ai, cache: true, apps: ["Windsurf"]),
        KnownLocation(tr("Windsurf: dados em cache", "Windsurf: cached data"), "~/Library/Application Support/Windsurf/CachedData", .ai,
                      cache: true, apps: ["Windsurf"]),
        KnownLocation(tr("Gemini CLI: temporários", "Gemini CLI: temp files"), "~/.gemini/tmp", .ai, cache: true, apps: ["bin:gemini"]),
        KnownLocation(tr("Cache do PyTorch", "PyTorch cache"), "~/.cache/torch", .ai, cache: false),
        KnownLocation(tr("Modelos do Whisper", "Whisper models"), "~/.cache/whisper", .ai, cache: false),
        KnownLocation("DiffusionBee", "~/.diffusionbee", .ai, cache: false, apps: ["DiffusionBee"]),

        // Developer
        KnownLocation("Xcode: DerivedData", "~/Library/Developer/Xcode/DerivedData", .developer, cache: true),
        KnownLocation(tr("Xcode: suporte a iPhone antigo", "Xcode: old iOS device support"), "~/Library/Developer/Xcode/iOS DeviceSupport",
                      .developer, cache: false),
        KnownLocation(tr("Xcode: builds arquivados", "Xcode: archives"), "~/Library/Developer/Xcode/Archives", .developer, cache: false),
        KnownLocation(tr("Simuladores: caches", "Simulators: caches"), "~/Library/Developer/CoreSimulator/Caches", .developer, cache: true),
        KnownLocation(tr("VS Code: cache", "VS Code: cache"), "~/Library/Application Support/Code/Cache", .developer, cache: true, apps: vscode),
        KnownLocation(tr("VS Code: dados em cache", "VS Code: cached data"), "~/Library/Application Support/Code/CachedData", .developer,
                      cache: true, apps: vscode),
        KnownLocation(tr("Cache do npm", "npm cache"), "~/.npm/_cacache", .developer, cache: true),
        KnownLocation(tr("Cache do Yarn", "Yarn cache"), "~/Library/Caches/Yarn", .developer, cache: true),
        KnownLocation(tr("Loja do pnpm", "pnpm store"), "~/Library/pnpm/store", .developer, cache: true),
        KnownLocation(tr("Cache do Bun", "Bun cache"), "~/.bun/install/cache", .developer, cache: true),
        KnownLocation(tr("Cache do pip", "pip cache"), "~/Library/Caches/pip", .developer, cache: true),
        KnownLocation(tr("Cache do uv", "uv cache"), "~/.cache/uv", .developer, cache: true),
        KnownLocation(tr("Cache do Homebrew", "Homebrew cache"), "~/Library/Caches/Homebrew", .developer, cache: true),
        KnownLocation(tr("Cache do CocoaPods", "CocoaPods cache"), "~/Library/Caches/CocoaPods", .developer, cache: true),
        KnownLocation(tr("Cache do Gradle", "Gradle cache"), "~/.gradle/caches", .developer, cache: true),
        KnownLocation(tr("Cache do Cargo", "Cargo cache"), "~/.cargo/registry/cache", .developer, cache: true),
        KnownLocation(tr("Cache de build do Go", "Go build cache"), "~/Library/Caches/go-build", .developer, cache: true),
        KnownLocation(tr("Cache do node-gyp", "node-gyp cache"), "~/Library/Caches/node-gyp", .developer, cache: true),
        KnownLocation(tr("Navegadores do Playwright", "Playwright browsers"), "~/Library/Caches/ms-playwright", .developer, cache: false),
        KnownLocation(tr("Cache do Electron", "Electron cache"), "~/Library/Caches/electron", .developer, cache: true),

        // System
        KnownLocation(tr("Relatórios de falhas", "Crash reports"), "~/Library/Logs/DiagnosticReports", .system, cache: true),
        KnownLocation(tr("Relatórios de falhas antigos", "Old crash reports"), "~/Library/Application Support/CrashReporter", .system, cache: true),
    ]

    /// Plain-named folders in Application Support that belong to a known app.
    static let appSupportOwners: [String: [String]] = [
        "Slack": ["Slack", "com.tinyspeck.slackmacgap"],
        "discord": ["Discord", "com.hnc.Discord"],
        "Spotify": ["Spotify", "com.spotify.client"],
        "zoom.us": ["zoom.us", "us.zoom.xos"],
        "Figma": ["Figma", "com.figma.Desktop"],
        "Notion": ["Notion", "notion.id"],
        "Telegram Desktop": ["Telegram", "Telegram Desktop"],
        "WhatsApp": ["WhatsApp", "net.whatsapp.WhatsApp"],
        "Microsoft Teams": ["Microsoft Teams"],
        "Steam": ["Steam"],
        "Postman": ["Postman"],
        "Insomnia": ["Insomnia"],
        "GitHub Desktop": ["GitHub Desktop"],
        "Signal": ["Signal"],
        "obs-studio": ["OBS"],
        "CapCut": ["CapCut"],
        "Obsidian": ["Obsidian", "md.obsidian"],
        "Linear": ["Linear"],
        "Loom": ["Loom"],
        "Cursor": ["Cursor"],
        "Windsurf": ["Windsurf"],
        "Code": ["Visual Studio Code"],
        "Claude": ["Claude"],
        "LM Studio": ["LM Studio"],
        "Ollama": ["Ollama"],
        "Arc": ["Arc"],
        "BraveSoftware": ["Brave Browser"],
        "Firefox": ["Firefox"],
        "Microsoft Edge": ["Microsoft Edge"],
        "Google": ["Google Chrome", "Google Drive"],
    ]
}
