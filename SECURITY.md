Português: [SECURITY.pt-BR.md](SECURITY.pt-BR.md)

# Security

AllClean moves files to the Trash, so a flaw that makes it touch something outside the places it cleans is taken seriously.

## Supported versions

Only the latest version gets fixes. Update from the [latest release](https://github.com/muchhugo/AllClean/releases/latest).

## How to report

Don't post the details in a public issue. Open an [issue](https://github.com/muchhugo/AllClean/issues/new) saying only that you found a security problem and on which system (macOS, Windows or Linux), and we'll agree on a private way to talk.

It helps a lot to know:

- the AllClean version and the system version;
- what happens and what should happen;
- the steps to reproduce it, ideally with test folders rather than your real files.

## What counts as a security problem

- AllClean moving something the guard (`engine/src/guard.rs`) should refuse, such as SSH or GPG keys, saved passwords, mail, synced folders or anything on **Never delete**.
- A crafted path (symlink, Windows junction, odd name) that makes an item leave the places AllClean cleans.
- The app downloading or running anything on its own. It only reads the newest version number from GitHub.
- An installer asking for more permission than it needs.

## Hardening

What protects you, in plain words, and where it lives.

### The app never runs what it finds

- **No links, file types or URL schemes.** None of the apps registers a custom URL scheme, a file type, a deep link or a MIME type (Info.plist on the Mac, the `.desktop` file on Linux, the installer's registry entries on Windows). No web page or file can start AllClean or hand it data.
- **Git is run as safely as git allows** (`engine/src/git.rs`). AllClean asks git about the repositories it finds, and a repository on your disk may come from anywhere, such as a downloaded archive. Every git command runs with the repository's own power to start programs turned off: hooks, `core.fsmonitor`, clean/smudge/process filters, signature checks in `git log`, garbage collection and every network transport (so no lazy fetch, ssh command or credential helper). Git's own check of who owns a repository stays on. The `GIT_*` variables AllClean was started with are dropped, and git never climbs to a parent folder when the one it was given stopped being a repository. A worktree with submodules is treated as having changes and left alone, because checking it would run git again under each submodule's config. Branch names are checked before they reach git, and `--` keeps them from being read as options.
- **Other programs are called by full path, without a shell:** `/bin/launchctl` (start-up items on the Mac, with the item's label checked first), `/usr/bin/sample` and `/usr/sbin/screencapture` (only in the build's automated tests on the Mac). Git is looked up only in absolute folders of `PATH` (on the Mac, only in the usual Homebrew and Xcode places). On Linux, `fc-match` and `gsettings` are looked up through `PATH` to read the desktop's font and animation settings.
- **The engine doesn't crash the app on bad input.** Every engine function that takes input from the apps goes through one guard that turns a panic into an error message, and reads its input as JSON with `serde_json`'s depth limit.

### Cleaning as administrator (Windows and Linux)

Some system places only an administrator can clean: on Windows, `Temp`, `Prefetch`, the Windows Update downloads, the Delivery Optimization cache, the CBS logs and the crash dumps inside the Windows folder; on Linux, the journal, `/var/tmp` and the APT, DNF and pacman package caches. When you choose one, AllClean asks for the administrator password once per clean (the UAC prompt on Windows, `pkexec` on Linux) and runs its own program again in a small helper mode (`engine/src/elevated/`). Closing the prompt cleans nothing.

- The app writes what it wants cleaned to a file in a new folder only you can open. The helper reads only such a file (on Linux it must belong to you and its folder must be closed to everyone else), at most 64 KB, in an exact format.
- The helper trusts nothing in the file. Each place must be exactly one of a short list written into the program, checked again on disk as administrator: no `..`, no link or junction in the place or any folder above it. On Windows the list is rooted at the Windows folder the system reports, never an environment variable.
- What is inside goes without following links: a link goes as a link, and folders are removed through open folder handles, so swapping one for a link during the clean can't send it elsewhere. Your **Never delete** list still applies.
- Package caches and the journal are cleaned by the system's own tools where they exist (`apt-get clean`, `dnf clean packages`, `paccache -rk2`, `journalctl --vacuum-time=7d`), looked up only in `/usr/bin`, `/usr/sbin`, `/bin` and `/sbin`, owned by root, with an empty environment. `/var/tmp` loses only what nothing touched for 30 days. The Windows Update downloads go only while its service is stopped; AllClean stops it and starts it again, or leaves the folder alone if it won't stop.
- The program that gets administrator rights is the one you run. With a per-user install on Windows your own user can change that file, so anything already running as you could too; installing for all users keeps it where only administrators can change it. From an AppImage the helper can't start (root can't open its files), so nothing is cleaned and the app says so.

### Updates

- The update check reads one HTTPS address, `api.github.com/repos/muchhugo/AllClean/releases/latest`, with redirects off on Windows and Linux and a 2 MB limit on the answer.
- It never downloads or installs anything. It only offers a button that opens the release page in your browser, and only a page under `https://github.com/muchhugo/AllClean/releases/` is ever opened (no other host, user name, port, `..` or encoded characters).
- Drafts, pre-releases, tags that aren't plain `x.y.z` and versions that aren't newer than the one you have are ignored, so the check can't suggest a downgrade.

### Installers and packages

- **Windows:** the installer runs without administrator rights and installs for your user, in `%LOCALAPPDATA%\Programs\AllClean`. If you choose all users, it asks for administrator rights and installs to `Program Files`, which only administrators can change. The app it offers to open at the end runs as you, never with the installer's rights. It adds no service, scheduled task or file association; "Start with Windows" is one value under your user's `Run` key, removed on uninstall. Inno Setup protects the installer itself against loading DLLs from the Downloads folder.
- **Linux:** the `.deb` has no maintainer scripts, so installing it runs nothing of AllClean's as root (CI checks this). Files are owned by root, programs are `755` and everything else `644`, with nothing setuid. The AppImage's start script runs the program and nothing else: it sets no `LD_LIBRARY_PATH`, so no library is loaded from the AppImage or from the folder you start it in. The tray library is looked up by name in the system's library folders only.
- **Mac:** the app has an ad-hoc signature with the hardened runtime on and no entitlements. That keeps other programs from injecting code into AllClean (for example with `DYLD_INSERT_LIBRARIES` or a debugger) and borrowing the Full Disk Access you gave it, and it keeps library validation on. The engine is linked in statically, and the app loads no library from inside its bundle or from a relative path.

### Checking what you downloaded

Without paid certificates, this is how you can tell a file came from this repository:

- `SHA256SUMS.txt` in every release lists each file's SHA-256 checksum.
- When the maintainer's key is set up, every file and `SHA256SUMS.txt` has a [minisign](https://jedisct1.github.io/minisign/) signature (`.minisig`), and the public key is in the [README](README.md#verify-your-download). See [docs/signing.md](docs/signing.md).
- When the repository is public, each file also has a GitHub build attestation, checked with `gh attestation verify <file> --repo muchhugo/AllClean`.

### The build

- Releases are built only by GitHub Actions from `main`. Only the release job can write to the repository, and every other job reads it with `persist-credentials: false`.
- Rust dependencies are locked (`--locked`). The AppImage tools are pinned releases checked against SHA-256 hashes kept in the workflow, minisign comes from Ubuntu's signed package archive, and the build provenance action is pinned to a full commit.

### Known limits

- The Windows and Linux app finds `fc-match` and `gsettings` through `PATH`. Someone who can change your `PATH` can already run programs as you, so this doesn't give them more, but a full path would be tidier.
- On Windows, the app itself doesn't restrict where Windows looks for the system DLLs it uses. The per-user install folder can only be changed by your own user, and the all-users one only by administrators.
- A git command has no time limit. A repository crafted to make git wait forever can stall the scan or the branch list that asked about it.
