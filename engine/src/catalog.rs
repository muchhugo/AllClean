//! Well-known places on disk that are often worth cleaning.

use std::path::{Path, PathBuf};

use crate::l10n::Lang;
use crate::model::{Category, Rule, RuleKind};
use crate::sweep::Sweep;

use Category::*;

/// Three translations of one text: Portuguese, English and Spanish.
pub type Text = [&'static str; 3];

#[derive(Debug, Clone)]
pub struct Location {
    pub name_pt: &'static str,
    pub name_en: &'static str,
    pub name_es: &'static str,
    /// Where it is. Starts with one of the roots [`resolve`] knows: `~/` for the home
    /// folder, `$TEMP` for the person's temporary folder, `$WINDIR/` and `$PROGRAMDATA/`
    /// on Windows, `$MAC_USER_CACHE/` for the Mac's per-user cache folder, or `/` for a
    /// folder the whole system shares.
    pub path: &'static str,
    pub category: Category,
    /// Recreated by its app or the system on demand.
    pub cache: bool,
    /// Has a side effect or a reason to keep it, so the person decides: never ticked
    /// on its own and never part of the one-click clean.
    pub review: bool,
    /// Cleaned from the inside: the folder stays, and only the entries the sweep allows go.
    pub sweep: Option<Sweep>,
    /// One line that says what this is and what happens when it goes.
    pub note: Option<Text>,
    /// Listed so the person knows its size, never moved (it needs a tool of its own).
    pub show_only: bool,
    /// Apps or tools that own this folder. Empty means "nothing to check".
    pub apps: &'static [&'static str],
}

impl Location {
    pub fn name(&self, lang: Lang) -> &'static str {
        lang.tr(self.name_pt, self.name_en, self.name_es)
    }

    pub fn note(&self, lang: Lang) -> Option<&'static str> {
        self.note.map(|[pt, en, es]| lang.tr(pt, en, es))
    }

    /// Safe for the one-click clean.
    pub fn is_safe(&self) -> bool {
        self.cache && !self.review && !self.show_only
    }

    /// Shared by every user of the computer, outside the person's own folders.
    pub fn is_system_wide(&self) -> bool {
        is_system_wide(self.path)
    }

    /// Needs a look before it goes; see [`Location::review`].
    fn review(mut self, note: Text) -> Self {
        self.review = true;
        self.note = Some(note);
        self
    }

    fn noted(mut self, note: Text) -> Self {
        self.note = Some(note);
        self
    }

    fn swept(mut self, sweep: Sweep) -> Self {
        self.sweep = Some(sweep);
        self
    }

    fn shown_only(mut self, note: Text) -> Self {
        self.show_only = true;
        self.note = Some(note);
        self
    }
}

const fn l(
    name_pt: &'static str,
    name_en: &'static str,
    name_es: &'static str,
    path: &'static str,
    category: Category,
    cache: bool,
    apps: &'static [&'static str],
) -> Location {
    Location {
        name_pt,
        name_en,
        name_es,
        path,
        category,
        cache,
        review: false,
        sweep: None,
        note: None,
        show_only: false,
        apps,
    }
}

/// The folders the catalog's roots point to on this computer.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub home: PathBuf,
    pub temp: PathBuf,
    /// `%SystemRoot%` (Windows only).
    pub windows: Option<PathBuf>,
    /// `%ProgramData%` (Windows only).
    pub program_data: Option<PathBuf>,
    /// False when scanning a home folder that isn't this computer's (tests, the command
    /// line tool): places shared by the whole system are left out then.
    pub system_wide: bool,
}

impl Roots {
    /// The roots of this computer, with `home` and `temp` as given.
    pub fn of_this_system(home: &Path, temp: &Path, system_wide: bool) -> Roots {
        let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        Roots {
            home: home.to_path_buf(),
            temp: temp.to_path_buf(),
            windows: cfg!(windows).then(|| windows_folder(env("SystemRoot"), env("windir"))),
            program_data: cfg!(windows).then(|| {
                env("ProgramData").map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
            }),
            system_wide,
        }
    }

    /// False when the temporary folder is the home folder or holds it (a TMPDIR set to
    /// `~`): cleaning it from the inside would take the person's own folders.
    fn temp_is_apart_from_home(&self) -> bool {
        !crate::fsutil::real_path(&self.home).starts_with(crate::fsutil::real_path(&self.temp))
    }
}

/// The Windows folder from `%SystemRoot%`, then `%windir%`, then the usual place.
pub fn windows_folder(
    system_root: Option<std::ffi::OsString>,
    windir: Option<std::ffi::OsString>,
) -> PathBuf {
    system_root
        .or(windir)
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

fn is_system_wide(path: &str) -> bool {
    path.starts_with('/') || path.starts_with("$WINDIR") || path.starts_with("$PROGRAMDATA")
}

/// Where a catalog path is on this computer, or `None` when its root doesn't apply here.
pub fn resolve(path: &str, roots: &Roots) -> Option<PathBuf> {
    if is_system_wide(path) && !roots.system_wide {
        return None;
    }
    let under = |root: &Path, rest: &str| {
        let rest = rest.trim_start_matches('/');
        Some(if rest.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rest)
        })
    };
    if let Some(rest) = path.strip_prefix("~/") {
        return under(&roots.home, rest);
    }
    if path.starts_with("$TEMP") || path.starts_with("$MAC_USER_CACHE") {
        roots.temp_is_apart_from_home().then_some(())?;
    }
    if let Some(rest) = path.strip_prefix("$TEMP") {
        return under(&roots.temp, rest);
    }
    if let Some(rest) = path.strip_prefix("$WINDIR") {
        return under(roots.windows.as_deref()?, rest);
    }
    if let Some(rest) = path.strip_prefix("$PROGRAMDATA") {
        return under(roots.program_data.as_deref()?, rest);
    }
    if let Some(rest) = path.strip_prefix("$MAC_USER_CACHE") {
        // The Mac keeps a per-user cache folder `C` next to the temporary folder `T`.
        let temp = &roots.temp;
        if !cfg!(target_os = "macos") || temp.file_name()? != "T" {
            return None;
        }
        return under(&temp.parent()?.join("C"), rest);
    }
    path.starts_with('/').then(|| PathBuf::from(path))
}

/// Places outside the home folder that the catalog cleans, for the last check before
/// anything is moved. `true` means only what is inside may go, never the place itself.
pub fn places_outside_home(roots: &Roots) -> Vec<(PathBuf, bool)> {
    locations()
        .into_iter()
        .filter(|loc| !loc.show_only && !loc.path.starts_with("~/"))
        .filter_map(|loc| resolve(loc.path, roots).map(|p| (p, loc.sweep.is_some())))
        .collect()
}

/// The places cleaned from the inside, with their real path, so a path sent back by the
/// interface can be matched against them.
pub fn swept_places(roots: &Roots) -> Vec<SweptPlace> {
    locations()
        .into_iter()
        .filter(|loc| !loc.show_only)
        .filter_map(|loc| {
            let sweep = loc.sweep?;
            let path = resolve(loc.path, roots)?;
            let real = crate::fsutil::real_path(&path);
            Some(SweptPlace { path, real, sweep })
        })
        .collect()
}

/// A folder the catalog cleans from the inside.
#[derive(Clone, Debug)]
pub struct SweptPlace {
    pub path: PathBuf,
    real: PathBuf,
    pub sweep: Sweep,
}

/// The swept place `path` names, as written or through links.
pub fn swept_place<'a>(places: &'a [SweptPlace], path: &Path) -> Option<&'a SweptPlace> {
    places.iter().find(|p| p.path == path).or_else(|| {
        let real = crate::fsutil::real_path(path);
        places.iter().find(|p| p.real == real)
    })
}

/// The places for the system this was built for.
pub fn locations() -> Vec<Location> {
    if cfg!(target_os = "macos") {
        mac()
    } else if cfg!(windows) {
        windows()
    } else {
        linux()
    }
}

/// The person's temporary folder: what nothing touched for a day. Installers and apps
/// that are running keep their files fresh, and on Linux `/tmp` is shared, so only the
/// person's own entries count.
const USER_TEMP: Sweep = Sweep {
    mine_only: true,
    ..Sweep::new(24)
};

const DUMP_NOTE: Text = [
    "Cópias da memória de quando o Windows travou. Só servem para investigar o erro. Pede administrador.",
    "Copies of memory from when Windows crashed. Only useful to look into the error. Needs an administrator.",
    "Copias de la memoria de cuando Windows falló. Solo sirven para investigar el error. Necesita administrador.",
];

const ADOBE_MEDIA_NOTE: Text = [
    "O Premiere e o After Effects refazem esse cache, mas projetos grandes demoram mais para abrir na próxima vez.",
    "Premiere and After Effects rebuild this cache, but big projects take longer to open next time.",
    "Premiere y After Effects rehacen esta caché, pero los proyectos grandes tardan más en abrir la próxima vez.",
];

const DEVICE_SUPPORT_NOTE: Text = [
    "O Xcode baixa de novo quando você conectar um aparelho com essa versão.",
    "Xcode downloads it again when you connect a device on that version.",
    "Xcode lo vuelve a descargar cuando conectes un dispositivo con esa versión.",
];

const DEVICE_UPDATE_NOTE: Text = [
    "Sistemas de iPhone e iPad baixados para atualizar o aparelho. Baixam de novo se precisar.",
    "iPhone and iPad systems downloaded to update the device. They download again if needed.",
    "Sistemas de iPhone y iPad descargados para actualizar el dispositivo. Se descargan de nuevo si hace falta.",
];

const STEAM_SHADER_NOTE: Text = [
    "Os jogos refazem esses shaders, mas podem engasgar um pouco nas primeiras partidas.",
    "Games rebuild these shaders, but may stutter a bit in the first sessions.",
    "Los juegos rehacen estos sombreadores, pero pueden trabarse un poco en las primeras partidas.",
];

const PACKAGE_CACHE_NOTE: Text = [
    "Pacotes já instalados. O sistema baixa de novo se precisar, mas sem eles não dá para voltar a uma versão antiga offline. Pede administrador.",
    "Packages already installed. The system downloads them again if needed, but without them you can't roll back offline. Needs an administrator.",
    "Paquetes ya instalados. El sistema los vuelve a descargar si hace falta, pero sin ellos no puedes volver a una versión antigua sin conexión. Necesita administrador.",
];

const CHROME: &[&str] = &["com.google.Chrome", "Google Chrome"];
const CURSOR: &[&str] = &["Cursor", "com.todesktop.230313mzl4w4u92"];
const LM_STUDIO: &[&str] = &["LM Studio", "ai.elementlabs.lmstudio"];
const VSCODE: &[&str] = &["Visual Studio Code", "com.microsoft.VSCode"];
const CLAUDE_APP: &[&str] = &["Claude", "com.anthropic.claudefordesktop"];
const ARC: &[&str] = &["company.thebrowser.Browser", "Arc"];

pub fn mac() -> Vec<Location> {
    vec![
        l(
            "Arquivos temporários",
            "Temporary files",
            "Archivos temporales",
            "$TEMP",
            System,
            true,
            &[],
        )
        .swept(USER_TEMP),
        // Browsers
        l(
            "Google Chrome",
            "Google Chrome",
            "Google Chrome",
            "~/Library/Caches/Google/Chrome",
            Browsers,
            true,
            CHROME,
        ),
        l(
            "Chrome: cache de service workers",
            "Chrome: service worker cache",
            "Chrome: caché de service workers",
            "~/Library/Application Support/Google/Chrome/Default/Service Worker/CacheStorage",
            Browsers,
            true,
            CHROME,
        ),
        l(
            "Chrome: cache de código",
            "Chrome: code cache",
            "Chrome: caché de código",
            "~/Library/Application Support/Google/Chrome/Default/Code Cache",
            Browsers,
            true,
            CHROME,
        ),
        l(
            "Safari",
            "Safari",
            "Safari",
            "~/Library/Caches/com.apple.Safari",
            Browsers,
            true,
            &[],
        ),
        l(
            "Firefox",
            "Firefox",
            "Firefox",
            "~/Library/Caches/Firefox",
            Browsers,
            true,
            &["org.mozilla.firefox", "Firefox"],
        ),
        l(
            "Brave",
            "Brave",
            "Brave",
            "~/Library/Caches/BraveSoftware",
            Browsers,
            true,
            &["com.brave.Browser", "Brave Browser"],
        ),
        l(
            "Arc",
            "Arc",
            "Arc",
            "~/Library/Caches/Arc",
            Browsers,
            true,
            ARC,
        ),
        l(
            "Arc: cache de páginas",
            "Arc: page cache",
            "Arc: caché de páginas",
            "~/Library/Caches/company.thebrowser.Browser",
            Browsers,
            true,
            ARC,
        ),
        l(
            "Microsoft Edge",
            "Microsoft Edge",
            "Microsoft Edge",
            "~/Library/Caches/Microsoft Edge",
            Browsers,
            true,
            &["com.microsoft.edgemac", "Microsoft Edge"],
        ),
        l(
            "Opera",
            "Opera",
            "Opera",
            "~/Library/Caches/com.operasoftware.Opera",
            Browsers,
            true,
            &["com.operasoftware.Opera", "Opera"],
        ),
        l(
            "Vivaldi",
            "Vivaldi",
            "Vivaldi",
            "~/Library/Caches/Vivaldi",
            Browsers,
            true,
            &["com.vivaldi.Vivaldi", "Vivaldi"],
        ),
        l(
            "Dia",
            "Dia",
            "Dia",
            "~/Library/Caches/company.thebrowser.dia",
            Browsers,
            true,
            &["company.thebrowser.dia", "Dia"],
        ),
        // AI tools
        l(
            "Modelos do Ollama",
            "Ollama models",
            "Modelos de Ollama",
            "~/.ollama/models",
            Ai,
            false,
            &["Ollama", "bin:ollama", "com.electron.ollama"],
        ),
        l(
            "Ollama: cache do app",
            "Ollama: app cache",
            "Ollama: caché de la app",
            "~/Library/Caches/com.electron.ollama",
            Ai,
            true,
            &["Ollama", "com.electron.ollama"],
        ),
        l(
            "Cache do Hugging Face",
            "Hugging Face cache",
            "Caché de Hugging Face",
            "~/.cache/huggingface",
            Ai,
            false,
            &[],
        ),
        l(
            "Modelos do LM Studio",
            "LM Studio models",
            "Modelos de LM Studio",
            "~/.lmstudio/models",
            Ai,
            false,
            LM_STUDIO,
        ),
        l(
            "LM Studio: dados",
            "LM Studio: data",
            "LM Studio: datos",
            "~/Library/Application Support/LM Studio",
            Ai,
            false,
            LM_STUDIO,
        ),
        l(
            "LM Studio: cache",
            "LM Studio: cache",
            "LM Studio: caché",
            "~/.cache/lm-studio",
            Ai,
            false,
            LM_STUDIO,
        ),
        l(
            "Cursor: cache",
            "Cursor: cache",
            "Cursor: caché",
            "~/Library/Application Support/Cursor/Cache",
            Ai,
            true,
            CURSOR,
        ),
        l(
            "Cursor: dados em cache",
            "Cursor: cached data",
            "Cursor: datos en caché",
            "~/Library/Application Support/Cursor/CachedData",
            Ai,
            true,
            CURSOR,
        ),
        l(
            "Cursor: extensões",
            "Cursor: extensions",
            "Cursor: extensiones",
            "~/.cursor/extensions",
            Ai,
            false,
            CURSOR,
        ),
        l(
            "Claude Code: conversas antigas",
            "Claude Code: old conversations",
            "Claude Code: conversaciones antiguas",
            "~/.claude/projects",
            Ai,
            false,
            &["bin:claude", "Claude"],
        ),
        l(
            "Claude (app): cache",
            "Claude (app): cache",
            "Claude (app): caché",
            "~/Library/Application Support/Claude/Cache",
            Ai,
            true,
            CLAUDE_APP,
        ),
        l(
            "Claude (app): cache de código",
            "Claude (app): code cache",
            "Claude (app): caché de código",
            "~/Library/Application Support/Claude/Code Cache",
            Ai,
            true,
            CLAUDE_APP,
        ),
        l(
            "ChatGPT (app): cache",
            "ChatGPT (app): cache",
            "ChatGPT (app): caché",
            "~/Library/Caches/com.openai.chat",
            Ai,
            true,
            &["ChatGPT", "com.openai.chat"],
        ),
        l(
            "Sessões do Codex",
            "Codex sessions",
            "Sesiones de Codex",
            "~/.codex/sessions",
            Ai,
            false,
            &["bin:codex", "Codex"],
        ),
        l(
            "Windsurf: cache",
            "Windsurf: cache",
            "Windsurf: caché",
            "~/Library/Application Support/Windsurf/Cache",
            Ai,
            true,
            &["Windsurf"],
        ),
        l(
            "Windsurf: dados em cache",
            "Windsurf: cached data",
            "Windsurf: datos en caché",
            "~/Library/Application Support/Windsurf/CachedData",
            Ai,
            true,
            &["Windsurf"],
        ),
        l(
            "Gemini CLI: temporários",
            "Gemini CLI: temp files",
            "Gemini CLI: archivos temporales",
            "~/.gemini/tmp",
            Ai,
            true,
            &["bin:gemini"],
        ),
        l(
            "Cache do PyTorch",
            "PyTorch cache",
            "Caché de PyTorch",
            "~/.cache/torch",
            Ai,
            false,
            &[],
        ),
        l(
            "Modelos do Whisper",
            "Whisper models",
            "Modelos de Whisper",
            "~/.cache/whisper",
            Ai,
            false,
            &[],
        ),
        l(
            "DiffusionBee",
            "DiffusionBee",
            "DiffusionBee",
            "~/.diffusionbee",
            Ai,
            false,
            &["DiffusionBee"],
        ),
        // Developer
        l(
            "Xcode: DerivedData",
            "Xcode: DerivedData",
            "Xcode: DerivedData",
            "~/Library/Developer/Xcode/DerivedData",
            Developer,
            true,
            &[],
        ),
        l(
            "Xcode: suporte a iPhone antigo",
            "Xcode: old iOS device support",
            "Xcode: soporte para iPhone antiguos",
            "~/Library/Developer/Xcode/iOS DeviceSupport",
            Developer,
            false,
            &[],
        )
        .review(DEVICE_SUPPORT_NOTE),
        l(
            "Xcode: builds arquivados",
            "Xcode: archives",
            "Xcode: compilaciones archivadas",
            "~/Library/Developer/Xcode/Archives",
            Developer,
            false,
            &[],
        )
        .review([
            "Apps que você enviou para a App Store. Servem para ler relatórios de falhas dessas versões.",
            "Apps you shipped to the App Store. They are needed to read crash reports from those versions.",
            "Apps que enviaste a la App Store. Sirven para leer informes de fallos de esas versiones.",
        ]),
        l(
            "Simuladores: caches",
            "Simulators: caches",
            "Simuladores: cachés",
            "~/Library/Developer/CoreSimulator/Caches",
            Developer,
            true,
            &[],
        ),
        l(
            "VS Code: cache",
            "VS Code: cache",
            "VS Code: caché",
            "~/Library/Application Support/Code/Cache",
            Developer,
            true,
            VSCODE,
        ),
        l(
            "VS Code: dados em cache",
            "VS Code: cached data",
            "VS Code: datos en caché",
            "~/Library/Application Support/Code/CachedData",
            Developer,
            true,
            VSCODE,
        ),
        l(
            "Cache do npm",
            "npm cache",
            "Caché de npm",
            "~/.npm/_cacache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Yarn",
            "Yarn cache",
            "Caché de Yarn",
            "~/Library/Caches/Yarn",
            Developer,
            true,
            &[],
        ),
        l(
            "Loja do pnpm",
            "pnpm store",
            "Almacén de pnpm",
            "~/Library/pnpm/store",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Bun",
            "Bun cache",
            "Caché de Bun",
            "~/.bun/install/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do pip",
            "pip cache",
            "Caché de pip",
            "~/Library/Caches/pip",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do uv",
            "uv cache",
            "Caché de uv",
            "~/.cache/uv",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Homebrew",
            "Homebrew cache",
            "Caché de Homebrew",
            "~/Library/Caches/Homebrew",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do CocoaPods",
            "CocoaPods cache",
            "Caché de CocoaPods",
            "~/Library/Caches/CocoaPods",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Gradle",
            "Gradle cache",
            "Caché de Gradle",
            "~/.gradle/caches",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Cargo",
            "Cargo cache",
            "Caché de Cargo",
            "~/.cargo/registry/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache de build do Go",
            "Go build cache",
            "Caché de compilación de Go",
            "~/Library/Caches/go-build",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do node-gyp",
            "node-gyp cache",
            "Caché de node-gyp",
            "~/Library/Caches/node-gyp",
            Developer,
            true,
            &[],
        ),
        l(
            "Navegadores do Playwright",
            "Playwright browsers",
            "Navegadores de Playwright",
            "~/Library/Caches/ms-playwright",
            Developer,
            false,
            &[],
        ),
        l(
            "Cache do Electron",
            "Electron cache",
            "Caché de Electron",
            "~/Library/Caches/electron",
            Developer,
            true,
            &[],
        ),
        l(
            "Xcode: suporte a Apple Watch antigo",
            "Xcode: old watchOS device support",
            "Xcode: soporte para Apple Watch antiguos",
            "~/Library/Developer/Xcode/watchOS DeviceSupport",
            Developer,
            false,
            &[],
        )
        .review(DEVICE_SUPPORT_NOTE),
        l(
            "Xcode: suporte a Vision Pro antigo",
            "Xcode: old visionOS device support",
            "Xcode: soporte para Vision Pro antiguos",
            "~/Library/Developer/Xcode/visionOS DeviceSupport",
            Developer,
            false,
            &[],
        )
        .review(DEVICE_SUPPORT_NOTE),
        l(
            "Xcode: prévias do SwiftUI",
            "Xcode: SwiftUI previews",
            "Xcode: previsualizaciones de SwiftUI",
            "~/Library/Developer/Xcode/UserData/Previews",
            Developer,
            true,
            &[],
        ),
        l(
            "Repositório local do Maven",
            "Maven local repository",
            "Repositorio local de Maven",
            "~/.m2/repository",
            Developer,
            true,
            &[],
        ),
        l(
            "Pacotes do Dart e Flutter",
            "Dart and Flutter packages",
            "Paquetes de Dart y Flutter",
            "~/.pub-cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Especificações do CocoaPods",
            "CocoaPods specs",
            "Especificaciones de CocoaPods",
            "~/.cocoapods/repos",
            Developer,
            true,
            &[],
        ),
        l(
            "Pacotes do NuGet",
            "NuGet packages",
            "Paquetes de NuGet",
            "~/.nuget/packages",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do pre-commit",
            "pre-commit cache",
            "Caché de pre-commit",
            "~/.cache/pre-commit",
            Developer,
            true,
            &[],
        ),
        // System
        l(
            "Atualizações antigas de iPhone",
            "Old iPhone updates",
            "Actualizaciones antiguas de iPhone",
            "~/Library/iTunes/iPhone Software Updates",
            System,
            false,
            &[],
        )
        .review(DEVICE_UPDATE_NOTE),
        l(
            "Atualizações antigas de iPad",
            "Old iPad updates",
            "Actualizaciones antiguas de iPad",
            "~/Library/iTunes/iPad Software Updates",
            System,
            false,
            &[],
        )
        .review(DEVICE_UPDATE_NOTE),
        l(
            "Relatórios de falhas",
            "Crash reports",
            "Informes de fallos",
            "~/Library/Logs/DiagnosticReports",
            System,
            true,
            &[],
        ),
        l(
            "Relatórios de falhas antigos",
            "Old crash reports",
            "Informes de fallos antiguos",
            "~/Library/Application Support/CrashReporter",
            System,
            true,
            &[],
        ),
        l(
            "Caches compartilhados",
            "Shared caches",
            "Cachés compartidas",
            "/Library/Caches",
            System,
            true,
            &[],
        )
        .swept(Sweep {
            mine_only: true,
            ..Sweep::new(0)
        }),
        l(
            "Miniaturas do Quick Look",
            "Quick Look thumbnails",
            "Miniaturas de Quick Look",
            "$MAC_USER_CACHE/com.apple.QuickLook.thumbnailcache",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(0)),
        l(
            "Spotify: músicas em cache",
            "Spotify: cached music",
            "Spotify: música en caché",
            "~/Library/Application Support/Spotify/PersistentCache",
            System,
            true,
            &["Spotify", "com.spotify.client"],
        ),
        l(
            "Steam: cache de shaders",
            "Steam: shader cache",
            "Steam: caché de sombreadores",
            "~/Library/Application Support/Steam/steamapps/shadercache",
            System,
            true,
            &[],
        )
        .review(STEAM_SHADER_NOTE),
        l(
            "Adobe: cache de mídia",
            "Adobe: media cache",
            "Adobe: caché de medios",
            "~/Library/Application Support/Adobe/Common/Media Cache Files",
            System,
            true,
            &[],
        )
        .review(ADOBE_MEDIA_NOTE),
        l(
            "Adobe: banco do cache de mídia",
            "Adobe: media cache database",
            "Adobe: base de la caché de medios",
            "~/Library/Application Support/Adobe/Common/Media Cache",
            System,
            true,
            &[],
        )
        .review(ADOBE_MEDIA_NOTE),
        l(
            "Gradle: versões baixadas",
            "Gradle: downloaded versions",
            "Gradle: versiones descargadas",
            "~/.gradle/wrapper/dists",
            Developer,
            true,
            &[],
        ),
        l(
            "Cargo: código das dependências",
            "Cargo: dependency sources",
            "Cargo: código de las dependencias",
            "~/.cargo/registry/src",
            Developer,
            true,
            &[],
        ),
    ]
}

pub fn windows() -> Vec<Location> {
    const EDGE: &[&str] = &["Microsoft Edge", "Edge"];
    vec![
        l(
            "Arquivos temporários",
            "Temporary files",
            "Archivos temporales",
            "$TEMP",
            System,
            true,
            &[],
        )
        .swept(USER_TEMP),
        l(
            "Google Chrome",
            "Google Chrome",
            "Google Chrome",
            "~/AppData/Local/Google/Chrome/User Data/Default/Cache",
            Browsers,
            true,
            &["Google Chrome", "Chrome"],
        ),
        l(
            "Chrome: cache de código",
            "Chrome: code cache",
            "Chrome: caché de código",
            "~/AppData/Local/Google/Chrome/User Data/Default/Code Cache",
            Browsers,
            true,
            &["Google Chrome", "Chrome"],
        ),
        l(
            "Microsoft Edge",
            "Microsoft Edge",
            "Microsoft Edge",
            "~/AppData/Local/Microsoft/Edge/User Data/Default/Cache",
            Browsers,
            true,
            EDGE,
        ),
        l(
            "Edge: cache de código",
            "Edge: code cache",
            "Edge: caché de código",
            "~/AppData/Local/Microsoft/Edge/User Data/Default/Code Cache",
            Browsers,
            true,
            EDGE,
        ),
        l(
            "Brave",
            "Brave",
            "Brave",
            "~/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Cache",
            Browsers,
            true,
            &["Brave", "BraveSoftware"],
        ),
        l(
            "Modelos do Ollama",
            "Ollama models",
            "Modelos de Ollama",
            "~/.ollama/models",
            Ai,
            false,
            &["Ollama", "bin:ollama"],
        ),
        l(
            "Cache do Hugging Face",
            "Hugging Face cache",
            "Caché de Hugging Face",
            "~/.cache/huggingface",
            Ai,
            false,
            &[],
        ),
        l(
            "Modelos do LM Studio",
            "LM Studio models",
            "Modelos de LM Studio",
            "~/.lmstudio/models",
            Ai,
            false,
            &["LM Studio"],
        ),
        l(
            "Cursor: cache",
            "Cursor: cache",
            "Cursor: caché",
            "~/AppData/Roaming/Cursor/Cache",
            Ai,
            true,
            &["Cursor"],
        ),
        l(
            "Cursor: dados em cache",
            "Cursor: cached data",
            "Cursor: datos en caché",
            "~/AppData/Roaming/Cursor/CachedData",
            Ai,
            true,
            &["Cursor"],
        ),
        l(
            "Claude Code: conversas antigas",
            "Claude Code: old conversations",
            "Claude Code: conversaciones antiguas",
            "~/.claude/projects",
            Ai,
            false,
            &["bin:claude", "Claude"],
        ),
        l(
            "Sessões do Codex",
            "Codex sessions",
            "Sesiones de Codex",
            "~/.codex/sessions",
            Ai,
            false,
            &["bin:codex", "Codex"],
        ),
        l(
            "Cache do PyTorch",
            "PyTorch cache",
            "Caché de PyTorch",
            "~/.cache/torch",
            Ai,
            false,
            &[],
        ),
        l(
            "VS Code: cache",
            "VS Code: cache",
            "VS Code: caché",
            "~/AppData/Roaming/Code/Cache",
            Developer,
            true,
            &["Microsoft VS Code"],
        ),
        l(
            "VS Code: dados em cache",
            "VS Code: cached data",
            "VS Code: datos en caché",
            "~/AppData/Roaming/Code/CachedData",
            Developer,
            true,
            &["Microsoft VS Code"],
        ),
        l(
            "Cache do npm",
            "npm cache",
            "Caché de npm",
            "~/AppData/Local/npm-cache/_cacache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Yarn",
            "Yarn cache",
            "Caché de Yarn",
            "~/AppData/Local/Yarn/Cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do pip",
            "pip cache",
            "Caché de pip",
            "~/AppData/Local/pip/Cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do uv",
            "uv cache",
            "Caché de uv",
            "~/AppData/Local/uv/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Gradle",
            "Gradle cache",
            "Caché de Gradle",
            "~/.gradle/caches",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Cargo",
            "Cargo cache",
            "Caché de Cargo",
            "~/.cargo/registry/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache de build do Go",
            "Go build cache",
            "Caché de compilación de Go",
            "~/AppData/Local/go-build",
            Developer,
            true,
            &[],
        ),
        l(
            "Navegadores do Playwright",
            "Playwright browsers",
            "Navegadores de Playwright",
            "~/AppData/Local/ms-playwright",
            Developer,
            false,
            &[],
        ),
        l(
            "Relatórios de falhas",
            "Crash reports",
            "Informes de fallos",
            "~/AppData/Local/CrashDumps",
            System,
            true,
            &[],
        ),
        l(
            "Brave: cache de código",
            "Brave: code cache",
            "Brave: caché de código",
            "~/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Code Cache",
            Browsers,
            true,
            &["BraveSoftware", "Brave-Browser"],
        ),
        l(
            "Vivaldi",
            "Vivaldi",
            "Vivaldi",
            "~/AppData/Local/Vivaldi/User Data/Default/Cache",
            Browsers,
            true,
            &["Vivaldi"],
        ),
        l(
            "Opera",
            "Opera",
            "Opera",
            "~/AppData/Local/Opera Software/Opera Stable/Cache",
            Browsers,
            true,
            &["Opera"],
        ),
        l(
            "Cache da internet do Windows",
            "Windows internet cache",
            "Caché de internet de Windows",
            "~/AppData/Local/Microsoft/Windows/INetCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders do DirectX",
            "DirectX shader cache",
            "Caché de sombreadores de DirectX",
            "~/AppData/Local/D3DSCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders da NVIDIA",
            "NVIDIA shader cache",
            "Caché de sombreadores de NVIDIA",
            "~/AppData/Local/NVIDIA/DXCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache OpenGL da NVIDIA",
            "NVIDIA OpenGL cache",
            "Caché de OpenGL de NVIDIA",
            "~/AppData/Local/NVIDIA/GLCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders da AMD",
            "AMD shader cache",
            "Caché de sombreadores de AMD",
            "~/AppData/Local/AMD/DxCache",
            System,
            true,
            &[],
        ),
        l(
            "Relatórios de erro arquivados",
            "Archived error reports",
            "Informes de errores archivados",
            "~/AppData/Local/Microsoft/Windows/WER/ReportArchive",
            System,
            true,
            &[],
        ),
        l(
            "Discord: cache",
            "Discord: cache",
            "Discord: caché",
            "~/AppData/Roaming/discord/Cache",
            System,
            true,
            &["Discord", "bin:discord"],
        ),
        l(
            "Slack: cache",
            "Slack: cache",
            "Slack: caché",
            "~/AppData/Roaming/Slack/Cache",
            System,
            true,
            &["Slack"],
        ),
        l(
            "Spotify: músicas em cache",
            "Spotify: cached music",
            "Spotify: música en caché",
            "~/AppData/Local/Spotify/Storage",
            System,
            true,
            &["Spotify"],
        ),
        l(
            "Modelos do LM Studio",
            "LM Studio models",
            "Modelos de LM Studio",
            "~/.cache/lm-studio/models",
            Ai,
            false,
            &["LM Studio"],
        ),
        l(
            "Cache do NuGet",
            "NuGet cache",
            "Caché de NuGet",
            "~/AppData/Local/NuGet/v3-cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Pacotes do NuGet",
            "NuGet packages",
            "Paquetes de NuGet",
            "~/.nuget/packages",
            Developer,
            true,
            &[],
        ),
        l(
            "Loja do pnpm",
            "pnpm store",
            "Almacén de pnpm",
            "~/AppData/Local/pnpm/store",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Bun",
            "Bun cache",
            "Caché de Bun",
            "~/.bun/install/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Repositório do Maven",
            "Maven repository",
            "Repositorio de Maven",
            "~/.m2/repository",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Electron",
            "Electron cache",
            "Caché de Electron",
            "~/AppData/Local/electron/Cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Arquivos temporários do Windows",
            "Windows temporary files",
            "Archivos temporales de Windows",
            "$WINDIR/Temp",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(24)),
        l(
            "Prefetch do Windows",
            "Windows Prefetch",
            "Prefetch de Windows",
            "$WINDIR/Prefetch",
            System,
            true,
            &[],
        )
        .review([
            "O Windows recria sozinho, mas apps e a inicialização podem abrir mais devagar por alguns dias. Pede administrador.",
            "Windows rebuilds it, but apps and startup may open slower for a few days. Needs an administrator.",
            "Windows lo vuelve a crear, pero las apps y el arranque pueden abrir más lento unos días. Necesita administrador.",
        ])
        .swept(Sweep {
            keep: &["Layout.ini", "ReadyBoot"],
            ..Sweep::new(0)
        }),
        l(
            "Downloads do Windows Update",
            "Windows Update downloads",
            "Descargas de Windows Update",
            "$WINDIR/SoftwareDistribution/Download",
            System,
            true,
            &[],
        )
        .review([
            "Atualizações já baixadas. O Windows baixa de novo se ainda precisar. Pede administrador.",
            "Updates already downloaded. Windows downloads them again if still needed. Needs an administrator.",
            "Actualizaciones ya descargadas. Windows las vuelve a descargar si aún las necesita. Necesita administrador.",
        ])
        .swept(Sweep::new(24)),
        l(
            "Cache de otimização de entrega",
            "Delivery Optimization cache",
            "Caché de optimización de distribución",
            "$WINDIR/ServiceProfiles/NetworkService/AppData/Local/Microsoft/Windows/DeliveryOptimization/Cache",
            System,
            true,
            &[],
        )
        .review([
            "Pedaços de atualizações que o Windows divide com outros PCs. Ele baixa de novo se precisar. Pede administrador.",
            "Pieces of updates Windows shares with other PCs. It downloads them again if needed. Needs an administrator.",
            "Partes de actualizaciones que Windows comparte con otros PC. Las vuelve a descargar si hace falta. Necesita administrador.",
        ])
        .swept(Sweep::new(24)),
        l(
            "Logs de atualização do Windows",
            "Windows update logs",
            "Registros de actualización de Windows",
            "$WINDIR/Logs/CBS",
            System,
            false,
            &[],
        )
        .review([
            "Registros antigos de instalações de atualizações. Só servem para investigar erros. Pede administrador.",
            "Old logs of update installs. Only useful to look into errors. Needs an administrator.",
            "Registros antiguos de instalaciones de actualizaciones. Solo sirven para investigar errores. Necesita administrador.",
        ])
        .swept(Sweep {
            keep: &["CBS.log"],
            ..Sweep::new(7 * 24)
        }),
        l(
            "Despejos de memória de travamentos",
            "Crash memory dumps",
            "Volcados de memoria de fallos",
            "$WINDIR/Minidump",
            System,
            false,
            &[],
        )
        .review(DUMP_NOTE)
        .swept(Sweep::new(0)),
        l(
            "Despejo de memória completo",
            "Full memory dump",
            "Volcado de memoria completo",
            "$WINDIR/MEMORY.DMP",
            System,
            false,
            &[],
        )
        .review(DUMP_NOTE),
        l(
            "Relatórios do kernel",
            "Kernel reports",
            "Informes del kernel",
            "$WINDIR/LiveKernelReports",
            System,
            false,
            &[],
        )
        .review(DUMP_NOTE)
        .swept(Sweep::new(0)),
        l(
            "Relatórios de erro arquivados (todos os usuários)",
            "Archived error reports (all users)",
            "Informes de errores archivados (todos los usuarios)",
            "$PROGRAMDATA/Microsoft/Windows/WER/ReportArchive",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(0)),
        l(
            "Relatórios de erro na fila (todos os usuários)",
            "Queued error reports (all users)",
            "Informes de errores en cola (todos los usuarios)",
            "$PROGRAMDATA/Microsoft/Windows/WER/ReportQueue",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(0)),
        l(
            "Relatórios de erro na fila",
            "Queued error reports",
            "Informes de errores en cola",
            "~/AppData/Local/Microsoft/Windows/WER/ReportQueue",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(0)),
        l(
            "Cache de miniaturas",
            "Thumbnail cache",
            "Caché de miniaturas",
            "~/AppData/Local/Microsoft/Windows/Explorer",
            System,
            true,
            &[],
        )
        .noted([
            "O Explorador refaz as miniaturas quando você abre as pastas. Os arquivos em uso ficam.",
            "File Explorer makes the thumbnails again as you open folders. Files in use stay.",
            "El Explorador vuelve a hacer las miniaturas al abrir las carpetas. Los archivos en uso se quedan.",
        ])
        .swept(Sweep::new(0)),
        l(
            "Cache de shaders da NVIDIA (todos os usuários)",
            "NVIDIA shader cache (all users)",
            "Caché de sombreadores de NVIDIA (todos los usuarios)",
            "$PROGRAMDATA/NVIDIA Corporation/NV_Cache",
            System,
            true,
            &[],
        )
        .swept(Sweep::new(0)),
        l(
            "Cache de shaders da NVIDIA (DirectX)",
            "NVIDIA shader cache (DirectX)",
            "Caché de sombreadores de NVIDIA (DirectX)",
            "~/AppData/LocalLow/NVIDIA/PerDriverVersion/DXCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders da NVIDIA (antigo)",
            "NVIDIA shader cache (old)",
            "Caché de sombreadores de NVIDIA (antiguo)",
            "~/AppData/Local/NVIDIA Corporation/NV_Cache",
            System,
            true,
            &[],
        ),
        l(
            "Cache OpenGL da AMD",
            "AMD OpenGL cache",
            "Caché de OpenGL de AMD",
            "~/AppData/Local/AMD/GLCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache Vulkan da AMD",
            "AMD Vulkan cache",
            "Caché de Vulkan de AMD",
            "~/AppData/Local/AMD/VkCache",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders da Intel",
            "Intel shader cache",
            "Caché de sombreadores de Intel",
            "~/AppData/LocalLow/Intel/ShaderCache",
            System,
            true,
            &[],
        ),
        l(
            "Steam: cache do navegador",
            "Steam: browser cache",
            "Steam: caché del navegador",
            "~/AppData/Local/Steam/htmlcache",
            System,
            true,
            &["Steam"],
        ),
        l(
            "Spotify: dados em cache",
            "Spotify: cached data",
            "Spotify: datos en caché",
            "~/AppData/Local/Spotify/Data",
            System,
            true,
            &["Spotify"],
        ),
        l(
            "Adobe: cache de mídia",
            "Adobe: media cache",
            "Adobe: caché de medios",
            "~/AppData/Roaming/Adobe/Common/Media Cache Files",
            System,
            true,
            &[],
        )
        .review(ADOBE_MEDIA_NOTE),
        l(
            "Adobe: banco do cache de mídia",
            "Adobe: media cache database",
            "Adobe: base de la caché de medios",
            "~/AppData/Roaming/Adobe/Common/Media Cache",
            System,
            true,
            &[],
        )
        .review(ADOBE_MEDIA_NOTE),
        l(
            "Cache do node-gyp",
            "node-gyp cache",
            "Caché de node-gyp",
            "~/AppData/Local/node-gyp/Cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do IntelliSense de C++",
            "C++ IntelliSense cache",
            "Caché de IntelliSense de C++",
            "~/AppData/Local/Microsoft/vscode-cpptools",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Composer",
            "Composer cache",
            "Caché de Composer",
            "~/AppData/Local/Composer",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Deno",
            "Deno cache",
            "Caché de Deno",
            "~/AppData/Local/deno",
            Developer,
            true,
            &[],
        ),
        l(
            "Gradle: versões baixadas",
            "Gradle: downloaded versions",
            "Gradle: versiones descargadas",
            "~/.gradle/wrapper/dists",
            Developer,
            true,
            &[],
        ),
        l(
            "Cargo: código das dependências",
            "Cargo: dependency sources",
            "Cargo: código de las dependencias",
            "~/.cargo/registry/src",
            Developer,
            true,
            &[],
        ),
    ]
}

pub fn linux() -> Vec<Location> {
    vec![
        l(
            "Arquivos temporários",
            "Temporary files",
            "Archivos temporales",
            "$TEMP",
            System,
            true,
            &[],
        )
        .swept(USER_TEMP),
        l(
            "Google Chrome",
            "Google Chrome",
            "Google Chrome",
            "~/.cache/google-chrome",
            Browsers,
            true,
            &["google-chrome", "bin:google-chrome"],
        ),
        l(
            "Firefox",
            "Firefox",
            "Firefox",
            "~/.cache/mozilla",
            Browsers,
            true,
            &["firefox", "bin:firefox"],
        ),
        l(
            "Modelos do Ollama",
            "Ollama models",
            "Modelos de Ollama",
            "~/.ollama/models",
            Ai,
            false,
            &["bin:ollama"],
        ),
        l(
            "Cache do Hugging Face",
            "Hugging Face cache",
            "Caché de Hugging Face",
            "~/.cache/huggingface",
            Ai,
            false,
            &[],
        ),
        l(
            "Claude Code: conversas antigas",
            "Claude Code: old conversations",
            "Claude Code: conversaciones antiguas",
            "~/.claude/projects",
            Ai,
            false,
            &["bin:claude"],
        ),
        l(
            "Sessões do Codex",
            "Codex sessions",
            "Sesiones de Codex",
            "~/.codex/sessions",
            Ai,
            false,
            &["bin:codex"],
        ),
        l(
            "Cache do PyTorch",
            "PyTorch cache",
            "Caché de PyTorch",
            "~/.cache/torch",
            Ai,
            false,
            &[],
        ),
        l(
            "Cache do npm",
            "npm cache",
            "Caché de npm",
            "~/.npm/_cacache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do pip",
            "pip cache",
            "Caché de pip",
            "~/.cache/pip",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do uv",
            "uv cache",
            "Caché de uv",
            "~/.cache/uv",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Gradle",
            "Gradle cache",
            "Caché de Gradle",
            "~/.gradle/caches",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Cargo",
            "Cargo cache",
            "Caché de Cargo",
            "~/.cargo/registry/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache de build do Go",
            "Go build cache",
            "Caché de compilación de Go",
            "~/.cache/go-build",
            Developer,
            true,
            &[],
        ),
        l(
            "Chromium",
            "Chromium",
            "Chromium",
            "~/.cache/chromium",
            Browsers,
            true,
            &[
                "chromium",
                "chromium-browser",
                "bin:chromium",
                "bin:chromium-browser",
            ],
        ),
        l(
            "Brave",
            "Brave",
            "Brave",
            "~/.cache/BraveSoftware",
            Browsers,
            true,
            &["brave-browser", "bin:brave-browser"],
        ),
        l(
            "Microsoft Edge",
            "Microsoft Edge",
            "Microsoft Edge",
            "~/.cache/microsoft-edge",
            Browsers,
            true,
            &["microsoft-edge", "bin:microsoft-edge"],
        ),
        l(
            "Vivaldi",
            "Vivaldi",
            "Vivaldi",
            "~/.cache/vivaldi",
            Browsers,
            true,
            &["vivaldi-stable", "bin:vivaldi"],
        ),
        l(
            "Opera",
            "Opera",
            "Opera",
            "~/.cache/opera",
            Browsers,
            true,
            &["opera", "bin:opera"],
        ),
        l(
            "Miniaturas",
            "Thumbnails",
            "Miniaturas",
            "~/.cache/thumbnails",
            System,
            true,
            &[],
        ),
        l(
            "Cache de shaders do Mesa",
            "Mesa shader cache",
            "Caché de sombreadores de Mesa",
            "~/.cache/mesa_shader_cache",
            System,
            true,
            &[],
        ),
        l(
            "Cache OpenGL da NVIDIA",
            "NVIDIA OpenGL cache",
            "Caché de OpenGL de NVIDIA",
            "~/.cache/nvidia/GLCache",
            System,
            true,
            &[],
        ),
        l(
            "Discord: cache",
            "Discord: cache",
            "Discord: caché",
            "~/.config/discord/Cache",
            System,
            true,
            &["discord", "bin:discord"],
        ),
        l(
            "Slack: cache",
            "Slack: cache",
            "Slack: caché",
            "~/.config/Slack/Cache",
            System,
            true,
            &["slack", "bin:slack"],
        ),
        l(
            "Spotify: músicas em cache",
            "Spotify: cached music",
            "Spotify: música en caché",
            "~/.cache/spotify",
            System,
            true,
            &["spotify", "bin:spotify"],
        ),
        l(
            "VS Code: cache",
            "VS Code: cache",
            "VS Code: caché",
            "~/.config/Code/Cache",
            Developer,
            true,
            &["code", "bin:code"],
        ),
        l(
            "VS Code: dados em cache",
            "VS Code: cached data",
            "VS Code: datos en caché",
            "~/.config/Code/CachedData",
            Developer,
            true,
            &["code", "bin:code"],
        ),
        l(
            "Cursor: cache",
            "Cursor: cache",
            "Cursor: caché",
            "~/.config/Cursor/Cache",
            Ai,
            true,
            &["cursor", "bin:cursor"],
        ),
        l(
            "Cursor: dados em cache",
            "Cursor: cached data",
            "Cursor: datos en caché",
            "~/.config/Cursor/CachedData",
            Ai,
            true,
            &["cursor", "bin:cursor"],
        ),
        l(
            "Modelos do LM Studio",
            "LM Studio models",
            "Modelos de LM Studio",
            "~/.lmstudio/models",
            Ai,
            false,
            &["lm-studio", "bin:lms"],
        ),
        l(
            "Cache do JetBrains",
            "JetBrains cache",
            "Caché de JetBrains",
            "~/.cache/JetBrains",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Yarn",
            "Yarn cache",
            "Caché de Yarn",
            "~/.cache/yarn",
            Developer,
            true,
            &[],
        ),
        l(
            "Loja do pnpm",
            "pnpm store",
            "Almacén de pnpm",
            "~/.local/share/pnpm/store",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Bun",
            "Bun cache",
            "Caché de Bun",
            "~/.bun/install/cache",
            Developer,
            true,
            &[],
        ),
        l(
            "Repositório do Maven",
            "Maven repository",
            "Repositorio de Maven",
            "~/.m2/repository",
            Developer,
            true,
            &[],
        ),
        l(
            "Navegadores do Playwright",
            "Playwright browsers",
            "Navegadores de Playwright",
            "~/.cache/ms-playwright",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do Electron",
            "Electron cache",
            "Caché de Electron",
            "~/.cache/electron",
            Developer,
            true,
            &[],
        ),
        l(
            "Cache do node-gyp",
            "node-gyp cache",
            "Caché de node-gyp",
            "~/.cache/node-gyp",
            Developer,
            true,
            &[],
        ),
        l(
            "Temporários que ficam entre reinícios",
            "Temporary files kept across restarts",
            "Temporales que quedan entre reinicios",
            "/var/tmp",
            System,
            true,
            &[],
        )
        .review([
            "Só os seus, parados há mais de um dia. Alguns apps guardam coisas aqui por mais tempo de propósito.",
            "Only yours, untouched for over a day. Some apps keep things here longer on purpose.",
            "Solo los tuyos, sin tocar hace más de un día. Algunas apps guardan cosas aquí más tiempo a propósito.",
        ])
        .swept(USER_TEMP),
        l(
            "Pacotes baixados pelo APT",
            "Packages downloaded by APT",
            "Paquetes descargados por APT",
            "/var/cache/apt/archives",
            System,
            true,
            &[],
        )
        .review(PACKAGE_CACHE_NOTE)
        .swept(Sweep {
            keep: &["partial", "lock"],
            ..Sweep::new(0)
        }),
        l(
            "Cache do DNF",
            "DNF cache",
            "Caché de DNF",
            "/var/cache/dnf",
            System,
            true,
            &[],
        )
        .review(PACKAGE_CACHE_NOTE)
        .swept(Sweep::new(0)),
        l(
            "Pacotes baixados pelo pacman",
            "Packages downloaded by pacman",
            "Paquetes descargados por pacman",
            "/var/cache/pacman/pkg",
            System,
            true,
            &[],
        )
        .review(PACKAGE_CACHE_NOTE)
        .swept(Sweep::new(0)),
        l(
            "Relatórios de falhas",
            "Crash reports",
            "Informes de fallos",
            "/var/crash",
            System,
            false,
            &[],
        )
        .review([
            "Só os seus. Servem para relatar o erro; depois disso podem ir.",
            "Only yours. They are for reporting the error; after that they can go.",
            "Solo los tuyos. Sirven para informar del error; después pueden irse.",
        ])
        .swept(Sweep {
            mine_only: true,
            ..Sweep::new(0)
        }),
        l(
            "Logs do sistema (journal)",
            "System logs (journal)",
            "Registros del sistema (journal)",
            "/var/log/journal",
            System,
            false,
            &[],
        )
        .shown_only([
            "Limpar apaga só os registros com mais de 7 dias, pelo próprio journalctl. Pede administrador.",
            "Cleaning deletes only logs older than 7 days, through journalctl itself. Needs an administrator.",
            "Limpiar borra solo los registros de más de 7 días, con el propio journalctl. Necesita administrador.",
        ]),
        l(
            "Steam: cache de shaders",
            "Steam: shader cache",
            "Steam: caché de sombreadores",
            "~/.local/share/Steam/steamapps/shadercache",
            System,
            true,
            &[],
        )
        .review(STEAM_SHADER_NOTE),
        l(
            "Steam: cache do navegador",
            "Steam: browser cache",
            "Steam: caché del navegador",
            "~/.local/share/Steam/config/htmlcache",
            System,
            true,
            &["steam", "bin:steam"],
        ),
        l(
            "Steam: cache de downloads",
            "Steam: download cache",
            "Steam: caché de descargas",
            "~/.local/share/Steam/appcache/httpcache",
            System,
            true,
            &["steam", "bin:steam"],
        ),
        l(
            "Modelos do Whisper",
            "Whisper models",
            "Modelos de Whisper",
            "~/.cache/whisper",
            Ai,
            false,
            &[],
        ),
        l(
            "LM Studio: cache",
            "LM Studio: cache",
            "LM Studio: caché",
            "~/.cache/lm-studio",
            Ai,
            false,
            &["lm-studio", "bin:lms"],
        ),
        l(
            "Modelos do llama.cpp",
            "llama.cpp models",
            "Modelos de llama.cpp",
            "~/.cache/llama.cpp",
            Ai,
            false,
            &[],
        ),
        l(
            "Gradle: versões baixadas",
            "Gradle: downloaded versions",
            "Gradle: versiones descargadas",
            "~/.gradle/wrapper/dists",
            Developer,
            true,
            &[],
        ),
        l(
            "Cargo: código das dependências",
            "Cargo: dependency sources",
            "Cargo: código de las dependencias",
            "~/.cargo/registry/src",
            Developer,
            true,
            &[],
        ),
    ]
}

/// Plain-named folders in ~/Library/Application Support that belong to a known Mac app.
pub const APP_SUPPORT_OWNERS: &[(&str, &[&str])] = &[
    ("Slack", &["Slack", "com.tinyspeck.slackmacgap"]),
    ("discord", &["Discord", "com.hnc.Discord"]),
    ("Spotify", &["Spotify", "com.spotify.client"]),
    ("zoom.us", &["zoom.us", "us.zoom.xos"]),
    ("Figma", &["Figma", "com.figma.Desktop"]),
    ("Notion", &["Notion", "notion.id"]),
    ("Telegram Desktop", &["Telegram", "Telegram Desktop"]),
    ("WhatsApp", &["WhatsApp", "net.whatsapp.WhatsApp"]),
    ("Microsoft Teams", &["Microsoft Teams"]),
    ("Steam", &["Steam"]),
    ("Postman", &["Postman"]),
    ("Insomnia", &["Insomnia"]),
    ("GitHub Desktop", &["GitHub Desktop"]),
    ("Signal", &["Signal"]),
    ("obs-studio", &["OBS"]),
    ("CapCut", &["CapCut"]),
    ("Obsidian", &["Obsidian", "md.obsidian"]),
    ("Linear", &["Linear"]),
    ("Loom", &["Loom"]),
    ("Cursor", &["Cursor"]),
    ("Windsurf", &["Windsurf"]),
    ("Code", &["Visual Studio Code"]),
    ("Claude", &["Claude"]),
    ("LM Studio", &["LM Studio"]),
    ("Ollama", &["Ollama"]),
    ("Arc", &["Arc"]),
    ("BraveSoftware", &["Brave Browser"]),
    ("Firefox", &["Firefox"]),
    ("Microsoft Edge", &["Microsoft Edge"]),
    ("Google", &["Google Chrome", "Google Drive"]),
];

pub fn app_support_owners(name: &str) -> Option<&'static [&'static str]> {
    APP_SUPPORT_OWNERS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, a)| *a)
}

/// File types that are installers, which are usually safe to drop once used.
pub fn installer_extensions() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["dmg", "pkg", "mpkg", "iso", "xip"]
    } else if cfg!(windows) {
        &["exe", "msi", "msix", "msixbundle", "iso"]
    } else {
        &["deb", "rpm", "appimage", "iso"]
    }
}

/// Installer types that are often the app itself, run straight from Downloads: an
/// AppImage on Linux, a portable `.exe` on Windows. Offered, but never ticked on their own.
pub fn installer_may_be_the_app(extension: &str) -> bool {
    ["appimage", "exe"]
        .iter()
        .any(|e| e.eq_ignore_ascii_case(extension))
}

fn rule(value: &str, pt: &str, en: &str, es: &str, lang: Lang) -> Rule {
    Rule {
        kind: RuleKind::Path,
        value: value.into(),
        note: lang.tr(pt, en, es).into(),
    }
}

/// The "never delete" list a new install starts with.
pub fn default_rules(lang: Lang) -> Vec<Rule> {
    let mut list = vec![
        rule(
            "~/Documents",
            "Documentos nunca entram na busca",
            "Documents are never scanned",
            "Los documentos nunca se analizan",
            lang,
        ),
        rule(
            "~/Desktop",
            "Mesa nunca entra na busca",
            "Desktop is never scanned",
            "El escritorio nunca se analiza",
            lang,
        ),
        rule(
            "~/Pictures",
            "Fotos e imagens",
            "Photos and pictures",
            "Fotos e imágenes",
            lang,
        ),
        rule("~/Movies", "Vídeos", "Videos", "Videos", lang),
        rule("~/Music", "Música", "Music", "Música", lang),
    ];
    if cfg!(target_os = "macos") {
        list.extend([
            rule(
                "~/Library/Mobile Documents",
                "iCloud Drive",
                "iCloud Drive",
                "iCloud Drive",
                lang,
            ),
            rule("~/Library/Mail", "Mail", "Mail", "Mail", lang),
            rule(
                "~/Library/Messages",
                "Mensagens",
                "Messages",
                "Mensajes",
                lang,
            ),
            rule(
                "~/Library/Keychains",
                "Chaves e senhas",
                "Keychains",
                "Llaveros",
                lang,
            ),
        ]);
    }
    if cfg!(windows) {
        list.extend([
            rule("~/Videos", "Vídeos", "Videos", "Videos", lang),
            rule("~/OneDrive", "OneDrive", "OneDrive", "OneDrive", lang),
            rule(
                "~/AppData/Roaming/Microsoft/Credentials",
                "Senhas salvas",
                "Saved credentials",
                "Credenciales guardadas",
                lang,
            ),
            rule(
                "~/AppData/Roaming/Microsoft/Protect",
                "Chaves de criptografia do Windows",
                "Windows encryption keys",
                "Claves de cifrado de Windows",
                lang,
            ),
            rule(
                "~/AppData/Roaming/Microsoft/Crypto",
                "Certificados e chaves",
                "Certificates and keys",
                "Certificados y claves",
                lang,
            ),
            rule(
                "~/AppData/Roaming/Thunderbird",
                "E-mails do Thunderbird",
                "Thunderbird mail",
                "Correo de Thunderbird",
                lang,
            ),
            rule(
                "~/AppData/Roaming/Mozilla",
                "Perfis do Firefox",
                "Firefox profiles",
                "Perfiles de Firefox",
                lang,
            ),
        ]);
    }
    if cfg!(all(unix, not(target_os = "macos"))) {
        list.extend([
            rule("~/Videos", "Vídeos", "Videos", "Videos", lang),
            rule(
                "~/.local/share/keyrings",
                "Chaves e senhas",
                "Keyrings",
                "Llaveros",
                lang,
            ),
            rule(
                "~/.password-store",
                "Senhas do pass",
                "pass passwords",
                "Contraseñas de pass",
                lang,
            ),
            rule(
                "~/.thunderbird",
                "E-mails do Thunderbird",
                "Thunderbird mail",
                "Correo de Thunderbird",
                lang,
            ),
            rule(
                "~/.mozilla",
                "Perfis do Firefox",
                "Firefox profiles",
                "Perfiles de Firefox",
                lang,
            ),
        ]);
    }
    list.extend([
        rule("~/.ssh", "Chaves SSH", "SSH keys", "Claves SSH", lang),
        rule("~/.gnupg", "Chaves GPG", "GPG keys", "Claves GPG", lang),
    ]);
    if cfg!(target_os = "macos") {
        list.extend([
            rule(
                "~/Library/Application Support/AddressBook",
                "Contatos",
                "Contacts",
                "Contactos",
                lang,
            ),
            rule(
                "~/Library/Application Support/MobileSync",
                "Backups do iPhone",
                "iPhone backups",
                "Copias de seguridad del iPhone",
                lang,
            ),
            rule(
                "~/Library/Application Support/Firefox",
                "Perfis do Firefox",
                "Firefox profiles",
                "Perfiles de Firefox",
                lang,
            ),
            rule(
                "~/Library/Thunderbird",
                "E-mails do Thunderbird",
                "Thunderbird mail",
                "Correo de Thunderbird",
                lang,
            ),
        ]);
    }
    list
}

/// Folders where people usually keep their projects.
pub fn default_dev_roots() -> Vec<String> {
    let mut list: Vec<&str> = vec![
        "~/Developer",
        "~/Projects",
        "~/projects",
        "~/Projetos",
        "~/projetos",
        "~/Code",
        "~/code",
        "~/src",
        "~/dev",
        "~/GitHub",
        "~/repos",
        "~/workspace",
        "~/Sites",
        "~/conductor/workspaces",
    ];
    if cfg!(windows) {
        list.push("~/source/repos");
    }
    list.into_iter().map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_are_sane() {
        for list in [mac(), windows(), linux()] {
            for loc in list {
                let roots = Roots {
                    home: PathBuf::from("/h/me"),
                    temp: PathBuf::from("/t/T"),
                    windows: Some(PathBuf::from("/w")),
                    program_data: Some(PathBuf::from("/pd")),
                    system_wide: true,
                };
                let known_root = [
                    "~/",
                    "$TEMP",
                    "$WINDIR/",
                    "$PROGRAMDATA/",
                    "$MAC_USER_CACHE/",
                    "/",
                ]
                .iter()
                .any(|r| loc.path.starts_with(r));
                assert!(known_root, "{}", loc.path);
                assert!(
                    resolve(loc.path, &roots).is_some() || loc.path.starts_with("$MAC_USER_CACHE"),
                    "{}",
                    loc.path
                );
                assert!(
                    !loc.name_pt.is_empty() && !loc.name_en.is_empty() && !loc.name_es.is_empty()
                );
                // What needs a look says why, in every language.
                if loc.review || loc.show_only {
                    let [pt, en, es] = loc.note.expect(loc.path);
                    assert!(
                        !pt.is_empty() && !en.is_empty() && !es.is_empty(),
                        "{}",
                        loc.path
                    );
                    assert!(!loc.is_safe(), "{}", loc.path);
                }
                // Shared places are only ever cleaned from the inside, a file at a time,
                // or shown.
                if loc.is_system_wide() {
                    let one_file = Path::new(loc.path).extension().is_some();
                    assert!(
                        loc.sweep.is_some() || loc.show_only || one_file,
                        "{}",
                        loc.path
                    );
                }
            }
        }
        assert!(app_support_owners("Slack").is_some());
        assert!(default_rules(Lang::Pt).iter().any(|r| r.value == "~/.ssh"));
    }

    #[test]
    fn roots_resolve_to_this_computers_folders() {
        let roots = Roots {
            home: PathBuf::from("/home/a"),
            temp: PathBuf::from("/tmp/x"),
            windows: Some(PathBuf::from("/win")),
            program_data: Some(PathBuf::from("/pd")),
            system_wide: true,
        };
        let at = |p: &str| resolve(p, &roots);
        assert_eq!(at("~/.cache/x"), Some(PathBuf::from("/home/a/.cache/x")));
        assert_eq!(at("$TEMP"), Some(PathBuf::from("/tmp/x")));
        assert_eq!(at("$WINDIR/Prefetch"), Some(PathBuf::from("/win/Prefetch")));
        assert_eq!(
            at("$PROGRAMDATA/Microsoft/Windows/WER/ReportQueue"),
            Some(PathBuf::from("/pd/Microsoft/Windows/WER/ReportQueue"))
        );
        assert_eq!(at("/var/tmp"), Some(PathBuf::from("/var/tmp")));
        assert_eq!(at("relative"), None);
        // The Mac's per-user cache sits next to a temporary folder named T.
        assert_eq!(at("$MAC_USER_CACHE/x"), None);
        if cfg!(target_os = "macos") {
            let mac = Roots {
                temp: PathBuf::from("/var/folders/ab/cd/T"),
                ..roots.clone()
            };
            assert_eq!(
                resolve("$MAC_USER_CACHE/q", &mac),
                Some(PathBuf::from("/var/folders/ab/cd/C/q"))
            );
        }

        // Scanning someone else's home folder leaves the shared places out.
        let own = Roots {
            system_wide: false,
            ..roots.clone()
        };
        assert_eq!(resolve("$WINDIR/Temp", &own), None);
        assert_eq!(resolve("/var/tmp", &own), None);
        assert!(resolve("$TEMP", &own).is_some());
        // Without a Windows folder (other systems), its places don't exist.
        let other = Roots {
            windows: None,
            ..roots
        };
        assert_eq!(resolve("$WINDIR/Temp", &other), None);
    }

    #[test]
    fn the_windows_folder_comes_from_the_environment() {
        assert_eq!(
            windows_folder(Some("D:\\WINDOWS".into()), Some("E:\\x".into())),
            PathBuf::from("D:\\WINDOWS")
        );
        assert_eq!(
            windows_folder(None, Some("E:\\Win".into())),
            PathBuf::from("E:\\Win")
        );
        assert_eq!(windows_folder(None, None), PathBuf::from("C:\\Windows"));
    }

    #[test]
    fn places_worth_a_look_are_never_safe() {
        for list in [mac(), windows(), linux()] {
            for loc in list.iter().filter(|l| l.review || l.show_only) {
                assert!(!loc.is_safe(), "{}", loc.path);
            }
            // Every system's temporary folder is swept, and only after a day.
            let temp = list.iter().find(|l| l.path == "$TEMP").expect("temp");
            assert!(temp.is_safe());
            assert_eq!(temp.sweep.map(|s| s.min_age_hours), Some(24));
        }
    }

    #[test]
    fn prefetch_is_never_part_of_the_quick_clean() {
        let prefetch = windows()
            .into_iter()
            .find(|l| l.path == "$WINDIR/Prefetch")
            .expect("prefetch");
        assert!(prefetch.review && !prefetch.is_safe());
        assert!(
            prefetch
                .note(Lang::Pt)
                .is_some_and(|n| n.contains("administrador"))
        );
        let system_temp = windows()
            .into_iter()
            .find(|l| l.path == "$WINDIR/Temp")
            .expect("system temp");
        assert!(system_temp.is_safe());
        assert_eq!(system_temp.sweep.map(|s| s.min_age_hours), Some(24));
    }

    #[test]
    fn no_place_is_listed_twice() {
        for list in [mac(), windows(), linux()] {
            let mut seen = std::collections::HashSet::new();
            for loc in list {
                assert!(seen.insert(loc.path), "listed twice: {}", loc.path);
            }
        }
    }

    #[test]
    fn windows_and_linux_know_the_common_caches() {
        let win: Vec<_> = windows().into_iter().map(|l| l.path).collect();
        for path in [
            "~/AppData/Local/Microsoft/Windows/INetCache",
            "~/AppData/Local/D3DSCache",
            "~/AppData/Local/NuGet/v3-cache",
            "$TEMP",
            "$WINDIR/Temp",
            "$WINDIR/Prefetch",
            "$WINDIR/SoftwareDistribution/Download",
            "~/AppData/Local/Microsoft/Windows/Explorer",
        ] {
            assert!(win.contains(&path), "{path}");
        }
        let lin: Vec<_> = linux().into_iter().map(|l| l.path).collect();
        for path in [
            "~/.cache/thumbnails",
            "~/.cache/chromium",
            "~/.cache/yarn",
            "$TEMP",
            "/var/tmp",
            "/var/cache/apt/archives",
        ] {
            assert!(lin.contains(&path), "{path}");
        }
    }

    #[test]
    fn default_rules_keep_keys_on_each_system() {
        let rules: Vec<_> = default_rules(Lang::En)
            .into_iter()
            .map(|r| r.value)
            .collect();
        if cfg!(windows) {
            assert!(
                rules
                    .iter()
                    .any(|r| r == "~/AppData/Roaming/Microsoft/Protect")
            );
        } else if cfg!(target_os = "macos") {
            assert!(rules.iter().any(|r| r == "~/Library/Keychains"));
        } else {
            assert!(rules.iter().any(|r| r == "~/.local/share/keyrings"));
        }
    }
}
