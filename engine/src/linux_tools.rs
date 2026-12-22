//! Space held by Linux package tools that only those tools should free: old Snap revisions,
//! Flatpak runtimes no app uses any more, and what Docker could prune.
//!
//! These are listed for the person to review, with the exact command that frees them, and
//! never moved: removing a Snap revision needs root, and Flatpak and Docker keep their own
//! books, which a file moved behind their back would break. Only reads: each tool is asked
//! in a way that changes nothing.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::fsutil;
use crate::l10n::Lang;
use crate::model::{Category, Item, TagKind};

/// A tool that hasn't answered by then is left out: a stuck Docker daemon mustn't hold the scan.
const TOOL_TIMEOUT: Duration = Duration::from_secs(5);

/// Runs a tool and gives back what it printed, or None when it isn't there, failed, or
/// took too long. Tests pass their own.
pub type Runner<'a> = &'a dyn Fn(&str, &[&str]) -> Option<String>;

/// Where the tools keep their files on this computer.
#[derive(Clone, Debug)]
pub struct Places {
    /// Snap's packages, one `name_revision.snap` file each.
    pub snap_files: PathBuf,
    /// Flatpak's per-user installation.
    pub flatpak_user: PathBuf,
}

impl Places {
    pub fn of_this_system(home: &Path) -> Places {
        Places {
            snap_files: PathBuf::from("/var/lib/snapd/snaps"),
            flatpak_user: home.join(".local/share/flatpak"),
        }
    }
}

/// Everything this module lists, for the scan.
pub fn items(run: Runner, places: &Places, lang: Lang) -> Vec<Item> {
    let mut found = snap_revisions(run, places, lang);
    found.extend(flatpak_unused(run, places, lang));
    found.extend(docker_reclaimable(run, lang));
    found
}

/// Runs `program` from the PATH with nothing to read, in the C locale, for at most
/// [`TOOL_TIMEOUT`].
pub fn run_tool(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Read on the side, so a long answer can't fill the pipe and stall the tool.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).ok().map(|_| text)
    });
    let deadline = Instant::now() + TOOL_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text = reader.join().ok().flatten();
    status.filter(|s| s.success()).and(text)
}

fn read_only_item(
    path: &Path,
    name: &str,
    category: Category,
    size: u64,
    note: &str,
    lang: Lang,
) -> Option<Item> {
    Some(Item {
        path: fsutil::utf8_path(path)?,
        name: name.to_string(),
        category,
        size,
        modified: None,
        age_days: 0,
        tag: lang.tr("Revisar", "Review", "Revisar").to_string(),
        tag_kind: TagKind::Info,
        safe_cache: false,
        preselect: false,
        git_repo: None,
        app_icon: None,
        read_only: true,
        note: Some(note.to_string()),
        privacy: None,
    })
}

// Snap

/// Snap keeps old revisions of each package, disabled, to go back to. `snap list --all`
/// marks them "disabled" in its last column.
pub fn parse_snap_disabled(text: &str) -> Vec<(String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (name, rev, notes) = (fields.first()?, fields.get(2)?, fields.get(5)?);
            let disabled = notes.split(',').any(|n| n == "disabled");
            let plain = |s: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            (disabled && plain(name) && plain(rev)).then(|| (name.to_string(), rev.to_string()))
        })
        .collect()
}

fn snap_revisions(run: Runner, places: &Places, lang: Lang) -> Vec<Item> {
    let Some(text) = run("snap", &["list", "--all"]) else {
        return Vec::new();
    };
    parse_snap_disabled(&text)
        .into_iter()
        .filter_map(|(name, rev)| {
            let file = places.snap_files.join(format!("{name}_{rev}.snap"));
            let size = std::fs::metadata(&file).map(|m| m.len()).ok()?;
            let command = format!("sudo snap remove {name} --revision={rev}");
            read_only_item(
                &file,
                lang.tr(
                    &format!("Snap: {name}, revisão antiga {rev}"),
                    &format!("Snap: {name}, old revision {rev}"),
                    &format!("Snap: {name}, revisión antigua {rev}"),
                ),
                Category::System,
                size,
                lang.tr(
                    &format!("Para remover, com senha de administrador: {command}. É uma revisão desativada, guardada para voltar atrás."),
                    &format!("To remove it, as an administrator: {command}. A disabled revision, kept to roll back to."),
                    &format!("Para quitarla, con contraseña de administrador: {command}. Es una revisión desactivada, guardada para volver atrás."),
                ),
                lang,
            )
        })
        .collect()
}

// Flatpak

/// Asked with nothing to read and no terminal, `flatpak uninstall --unused` lists what it
/// would remove and then takes the missing answer as "no": nothing is removed. Its list is
/// numbered: `1.  org.gnome.Platform  43  r`.
pub fn parse_flatpak_unused(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace().peekable();
            let number = fields.next()?;
            let numbered = number.len() > 1
                && number.ends_with('.')
                && number[..number.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit());
            if !numbered {
                return None;
            }
            // Newer versions add a mark like "[-]" before the id.
            if fields.peek().is_some_and(|f| f.starts_with('[')) {
                fields.next();
            }
            let id = fields.next()?;
            let branch = fields.next()?;
            let id_ok = id.contains('.')
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
            let branch_ok = branch
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
            (id_ok && branch_ok).then(|| (id.to_string(), branch.to_string()))
        })
        .collect()
}

/// Where a runtime lives in the installation: `runtime/<id>/<arch>/<branch>`.
fn runtime_folder(installation: &Path, id: &str, branch: &str) -> Option<PathBuf> {
    fsutil::children(&installation.join("runtime").join(id))
        .into_iter()
        .map(|arch| arch.join(branch))
        .find(|p| fsutil::is_real_dir(p))
}

fn flatpak_unused(run: Runner, places: &Places, lang: Lang) -> Vec<Item> {
    let Some(text) = run("flatpak", &["uninstall", "--unused", "--user"]) else {
        return Vec::new();
    };
    let command = "flatpak uninstall --unused --user";
    parse_flatpak_unused(&text)
        .into_iter()
        .filter_map(|(id, branch)| {
            let folder = runtime_folder(&places.flatpak_user, &id, &branch)?;
            let (size, _) = fsutil::measure(&folder);
            read_only_item(
                &folder,
                lang.tr(
                    &format!("Flatpak sem uso: {id} {branch}"),
                    &format!("Unused Flatpak: {id} {branch}"),
                    &format!("Flatpak sin uso: {id} {branch}"),
                ),
                Category::System,
                size,
                lang.tr(
                    &format!("Para remover todos os sem uso, sem senha: {command}. Nenhum app instalado usa mais este runtime, e parte do espaço pode ser dividida com outros."),
                    &format!("To remove every unused one, no password needed: {command}. No installed app uses this runtime any more, and some of its space may be shared with others."),
                    &format!("Para quitar todos los que no se usan, sin contraseña: {command}. Ninguna app instalada usa ya este runtime, y parte del espacio puede compartirse con otros."),
                ),
                lang,
            )
        })
        .collect()
}

// Docker

/// Bytes from Docker's sizes, like "1.2GB", "512.5kB" or "0B". Docker counts in thousands.
pub fn parse_docker_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number.trim().parse().ok()?;
    let scale = match unit.trim().to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "PB" => 1e15,
        _ => return None,
    };
    (number >= 0.0).then(|| (number * scale).round() as u64)
}

/// What Docker could prune, from `docker system df --format '{{json .}}'`: one JSON line per
/// kind, with "Reclaimable" like "1.2GB (50%)". Volumes are left out: they hold data.
pub fn parse_docker_reclaimable(text: &str) -> u64 {
    text.lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|row| {
            matches!(
                row["Type"].as_str(),
                Some("Images" | "Containers" | "Build Cache")
            )
        })
        .filter_map(|row| {
            let reclaimable = row["Reclaimable"].as_str()?;
            parse_docker_size(reclaimable.split('(').next()?)
        })
        .fold(0, u64::saturating_add)
}

fn docker_reclaimable(run: Runner, lang: Lang) -> Option<Item> {
    let text = run("docker", &["system", "df", "--format", "{{json .}}"])?;
    let size = parse_docker_reclaimable(&text);
    let root = run("docker", &["info", "--format", "{{.DockerRootDir}}"])
        .map(|t| t.trim().to_string())
        .filter(|t| t.starts_with('/'))
        .unwrap_or_else(|| "/var/lib/docker".to_string());
    read_only_item(
        Path::new(&root),
        lang.tr(
            "Docker: imagens, contêineres parados e cache de build",
            "Docker: images, stopped containers and build cache",
            "Docker: imágenes, contenedores detenidos y caché de compilación",
        ),
        Category::Developer,
        size,
        lang.tr(
            "Para liberar, revise e rode: docker system prune. Com -a, sai também toda imagem sem contêiner. Volumes ficam de fora, e o AllClean nunca roda isso sozinho.",
            "To free it, review and run: docker system prune. With -a, every image without a container goes too. Volumes are left out, and AllClean never runs this itself.",
            "Para liberarlo, revisa y ejecuta: docker system prune. Con -a, también se va toda imagen sin contenedor. Los volúmenes quedan fuera, y AllClean nunca lo ejecuta por sí solo.",
        ),
        lang,
    )
    .filter(|item| item.size > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAP_LIST: &str = "\
Name      Version          Rev    Tracking         Publisher   Notes
core20    20230207         1828   latest/stable    canonical✓  base,disabled
core20    20230308         1852   latest/stable    canonical✓  base
firefox   111.0-2          2356   latest/stable/…  mozilla✓    disabled
firefox   112.0-1          2432   latest/stable/…  mozilla✓    -
snapd     2.58.3           18596  latest/stable    canonical✓  snapd
";

    const FLATPAK_UNUSED: &str = "\
These runtimes in installation 'user' are no longer used by any application and could be removed:

        ID                                         Branch        Op
 1.     org.gnome.Platform                         43            r
 2. [-] org.freedesktop.Platform.GL.default        22.08         r

Proceed with these changes to the user installation? [Y/n]: n
";

    const DOCKER_DF: &str = r#"{"Active":"2","Reclaimable":"1.2GB (50%)","Size":"2.4GB","TotalCount":"5","Type":"Images"}
{"Active":"1","Reclaimable":"10.5MB (90%)","Size":"11.6MB","TotalCount":"3","Type":"Containers"}
{"Active":"0","Reclaimable":"3GB (100%)","Size":"3GB","TotalCount":"2","Type":"Local Volumes"}
{"Active":"0","Reclaimable":"512.5kB","Size":"512.5kB","TotalCount":"7","Type":"Build Cache"}
"#;

    #[test]
    fn disabled_snap_revisions_are_found() {
        assert_eq!(
            parse_snap_disabled(SNAP_LIST),
            vec![
                ("core20".to_string(), "1828".to_string()),
                ("firefox".to_string(), "2356".to_string())
            ]
        );
        assert!(parse_snap_disabled("error: snap not found").is_empty());
    }

    #[test]
    fn unused_flatpak_runtimes_are_found() {
        assert_eq!(
            parse_flatpak_unused(FLATPAK_UNUSED),
            vec![
                ("org.gnome.Platform".to_string(), "43".to_string()),
                (
                    "org.freedesktop.Platform.GL.default".to_string(),
                    "22.08".to_string()
                )
            ]
        );
        assert!(parse_flatpak_unused("Nothing unused to uninstall\n").is_empty());
    }

    #[test]
    fn docker_sizes_count_in_thousands_and_leave_volumes_out() {
        assert_eq!(parse_docker_size("1.2GB"), Some(1_200_000_000));
        assert_eq!(parse_docker_size("512.5kB"), Some(512_500));
        assert_eq!(parse_docker_size("0B"), Some(0));
        assert_eq!(parse_docker_size("lots"), None);
        assert_eq!(
            parse_docker_reclaimable(DOCKER_DF),
            1_200_000_000 + 10_500_000 + 512_500
        );
    }

    /// A fake set of tools, answering from the fixtures above.
    fn fake(program: &str, args: &[&str]) -> Option<String> {
        match (program, args.first().copied()) {
            ("snap", _) => Some(SNAP_LIST.to_string()),
            ("flatpak", _) => Some(FLATPAK_UNUSED.to_string()),
            ("docker", Some("system")) => Some(DOCKER_DF.to_string()),
            ("docker", Some("info")) => Some("/var/lib/docker\n".to_string()),
            _ => None,
        }
    }

    #[test]
    fn everything_found_is_listed_read_only_with_its_command() {
        let base =
            std::env::temp_dir().join(format!("allclean-linux-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let places = Places {
            snap_files: base.join("snaps"),
            flatpak_user: base.join("flatpak"),
        };
        std::fs::create_dir_all(&places.snap_files).unwrap();
        std::fs::write(places.snap_files.join("core20_1828.snap"), vec![0u8; 2048]).unwrap();
        // firefox_2356.snap is missing: nothing to measure, so not listed.
        let runtime = places
            .flatpak_user
            .join("runtime/org.gnome.Platform/x86_64/43");
        std::fs::create_dir_all(&runtime).unwrap();
        std::fs::write(runtime.join("files.bin"), vec![0u8; 4096]).unwrap();

        let found = items(&fake, &places, Lang::En);
        let names: Vec<&str> = found.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(
            found
                .iter()
                .all(|i| i.read_only && !i.preselect && !i.safe_cache)
        );
        let snap = &found[0];
        assert!(snap.name.contains("core20") && snap.size == 2048);
        assert!(
            snap.note
                .as_deref()
                .unwrap()
                .contains("sudo snap remove core20 --revision=1828")
        );
        let flatpak = &found[1];
        assert!(flatpak.path.ends_with("org.gnome.Platform/x86_64/43"));
        assert!(
            flatpak
                .note
                .as_deref()
                .unwrap()
                .contains("flatpak uninstall --unused --user")
        );
        let docker = &found[2];
        assert_eq!(docker.category, Category::Developer);
        assert_eq!(docker.size, 1_200_000_000 + 10_500_000 + 512_500);
        assert!(
            docker
                .note
                .as_deref()
                .unwrap()
                .contains("docker system prune")
        );
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn missing_tools_list_nothing() {
        let places = Places::of_this_system(Path::new("/nonexistent-home"));
        assert!(items(&|_, _| None, &places, Lang::En).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_hangs_is_given_up_on() {
        let started = Instant::now();
        assert_eq!(run_tool("sleep", &["30"]), None);
        assert!(started.elapsed() < Duration::from_secs(15));
        assert_eq!(run_tool("allclean-no-such-tool", &[]), None);
    }
}
