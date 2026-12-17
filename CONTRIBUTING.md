Português: [CONTRIBUTING.pt-BR.md](CONTRIBUTING.pt-BR.md)

# Contributing to AllClean

Thanks for wanting to help. This guide explains how the project is built, how to build each version and how to send a change.

## Issues

- **Bugs:** open an issue with the [bug template](https://github.com/muchhugo/AllClean/issues/new?template=bug.md). Tell us what you did, what you expected and what happened, with your AllClean version, your system (macOS, Windows or Linux) and its version. If the app quit or froze, attach the log or crash report (see [where to find them](#logs-and-crash-reports)).
- **Ideas:** open an issue with the [idea template](https://github.com/muchhugo/AllClean/issues/new?template=feature_request.md). For a new folder worth cleaning, include the system, the path, which app creates it and whether the app recreates it on its own.
- **Security problems:** don't post the details in a public issue. See the [security policy](SECURITY.md).

You can write in English, Portuguese or Spanish.

### Logs and crash reports

| System | Where to look |
|---|---|
| macOS | `~/Library/Logs/DiagnosticReports/AllClean-….ips` and the **Console** app (search for `AllClean`). For a hang, a process sample from **Activity Monitor** |
| Windows | `%LOCALAPPDATA%\AllClean\logs\allclean.log` and **Event Viewer › Windows Logs › Application** |
| Linux | `~/.local/share/AllClean/logs/allclean.log`, or run `allclean` from a terminal |

Logs hold warnings and the place in the code where something failed, not the list of what a scan found. Still, look them over before you attach them.

## How the project is built

- **Rust engine** (`engine/`): the scanning, each system's list of known places (`catalog.rs`), the "never delete" rules, the Mac uninstaller, the large file finder, git worktrees and moving things to the Trash. It knows nothing about screens, and the same code runs on Mac, Windows and Linux.
- **Mac app in SwiftUI** (`Sources/AllClean`): the screens, the menu bar, the notch and the Dock. It calls the engine through the C functions in `engine/include/allclean_engine.h`, exchanging JSON.
- **Windows and Linux app in GPUI** (`desktop/`): the same screens, in the same order and with the same texts, plus the tray icon. It uses the engine directly as a Rust library.
- **Design** (`design/tokens.json`): colors, sizes and corner radii used by both apps. `python3 design/generate.py` writes `Sources/AllClean/Design/Tokens.swift` for the Mac, and the Windows and Linux app reads the same file. Edit the JSON, not the generated file.
- **The guard** (`engine/src/guard.rs`): the last check before any item goes to the Trash. Every change that moves files goes through it.
- **Installers** (`packaging/`): the DMG window, the Inno Setup script for Windows and the .deb and AppImage files.

## Build

### Engine only (any system)

You need Rust (`rustup`, stable). The command line tool only reads, it doesn't delete anything:

```bash
cd engine
cargo test
cargo run --bin allclean -- scan
```

### Mac

You need a Mac with Xcode 26 (or Swift 6.2) and Rust.

```bash
./scripts/build-app.sh 0.1.1
open "build/$(uname -m)/AllClean.app"
```

The script builds the engine for Apple silicon and Intel, builds one app for each chip and makes one DMG for each in `build/`. For the drag-to-Applications window, install `dmgbuild` first: `pip install dmgbuild==1.6.7`. Without it, you get a plain DMG.

### Windows

You need stable Rust (1.100 or newer) with the MSVC target, and Visual Studio Build Tools with "Desktop development with C++".

```powershell
cd desktop
cargo run --release
```

To build the installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run this from the repository root:

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /DAppVersion=0.1.1 packaging\windows\allclean.iss
```

The installer ends up in `build\AllClean-0.1.1-windows-x64-setup.exe`.

### Linux

You need stable Rust (1.100 or newer) and these libraries (Ubuntu and Debian names):

```bash
sudo apt install libgtk-3-dev libayatana-appindicator3-dev libxdo-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
  libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype-dev
cd desktop
cargo run --release
```

To build the packages, after `cargo build --release` in `desktop/`:

```bash
# .deb
cargo install cargo-deb --locked --version 3.8.0
cd desktop && cargo deb --no-build --deb-version 0.1.1 -o ../build/AllClean-0.1.1-linux-amd64.deb && cd ..

# AppImage (download appimagetool from github.com/AppImage/appimagetool)
packaging/linux/build-appimage.sh 0.1.1 desktop/target/release/allclean build ./appimagetool-x86_64.AppImage
```

## Before you open a pull request

1. If the change is big, open an issue first so we can agree on the approach.
2. Run these and make them pass for whatever you changed:
   ```bash
   # engine
   cd engine && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   # Windows and Linux app
   cd desktop && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   # design tokens
   python3 design/generate.py --check
   ```
3. Every new folder AllClean cleans needs a test and must not loosen the guard. Say which system it's for.
4. Screen changes go to both apps: the Mac app and the Windows and Linux app have the same screens, texts and colors.
5. Use [Conventional Commits](https://www.conventionalcommits.org/), with one change per commit. Example: `feat(engine): adicionar cache do Zed`.
6. In the pull request description, say what changes for people using the app and which systems you tested on.

GitHub Actions builds and tests the engine on Mac, Windows and Linux, builds the Mac app and opens it on a virtual screen, and builds and opens the Windows and Linux installers on every pull request.

## Releases

A new version goes out when the number in the `VERSION` file changes on `main`. GitHub Actions builds everything and publishes the release with both DMGs (Apple silicon and Intel), the Windows installer, the .deb, the AppImage and `SHA256SUMS.txt`. If the release is deleted, run the Build workflow on `main` from the Actions tab (Run workflow) to publish it again.
