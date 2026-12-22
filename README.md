Português: [README.pt-BR.md](README.pt-BR.md)

<p align="center">
  <img src="docs/assets/icon.png" width="128" height="128" alt="AllClean icon">
</p>

<h1 align="center">AllClean</h1>

<p align="center">
  A simple, open source cleaner for Mac, Windows and Linux.<br>
  It finds what you could delete, shows the size and lets you choose. The default is to move selected files to the Trash.
</p>

<p align="center">
  <a href="https://github.com/muchhugo/AllClean/releases/latest"><img alt="Version" src="https://img.shields.io/github/v/release/muchhugo/AllClean?label=version&color=2463EB"></a>
  <img alt="macOS 14 or later" src="https://img.shields.io/badge/macOS-14%2B-2463EB">
  <img alt="Windows 10 or later" src="https://img.shields.io/badge/Windows-10%2B-2463EB">
  <img alt="Linux x86_64" src="https://img.shields.io/badge/Linux-x86__64-2463EB">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-2463EB"></a>
  <a href="https://github.com/muchhugo/AllClean/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/muchhugo/AllClean/build.yml?branch=main&label=build"></a>
</p>

<p align="center">
  <a href="https://github.com/muchhugo/AllClean/releases/latest"><b>Download</b></a> •
  <a href="https://github.com/muchhugo/AllClean/releases"><b>What's new</b></a> •
  <a href="https://github.com/muchhugo/AllClean/issues/new?template=bug.md"><b>Report a bug</b></a> •
  <a href="https://github.com/muchhugo/AllClean/issues/new?template=feature_request.md"><b>Suggest an idea</b></a> •
  <a href="CONTRIBUTING.md"><b>Contribute</b></a>
</p>

---

## Contents

- [Install](#install)
- [What it cleans](#what-it-cleans)
- [Tools](#tools)
- [How it keeps you safe](#how-it-keeps-you-safe)
- [Menu bar, notch and tray](#menu-bar-notch-and-tray)
- [Languages](#languages)
- [Updates](#updates)
- [Logs and crash reports](#logs-and-crash-reports)
- [Contributing](#contributing)
- [License](#license)

## Install

All the files are on the [Releases page](https://github.com/muchhugo/AllClean/releases/latest). On every system, AllClean opens without scanning anything. The scan starts when you click **Scan**, and you can cancel it any time.

| System | File |
|---|---|
| Mac with Apple silicon (M1 or newer) | `AllClean-x.y.z-apple-silicon.dmg` |
| Mac with Intel | `AllClean-x.y.z-intel.dmg` |
| Windows 10 or 11 (64-bit) | `AllClean-x.y.z-windows-x64-setup.exe` |
| Ubuntu, Debian, Mint and similar | `AllClean-x.y.z-linux-amd64.deb` |
| Other Linux distributions | `AllClean-x.y.z-x86_64.AppImage` |

### macOS

1. Download the DMG for your Mac. Not sure which one? Apple menu › **About This Mac** shows the chip.
2. Double-click the DMG and drag **AllClean** into the **Applications** folder in the window that opens.
3. The first time, macOS says it can't verify the developer, because the app isn't signed with a paid Apple account. Try to open it once and close the warning. Then go to **System Settings › Privacy & Security**, scroll to the bottom and click **Open Anyway**.
4. To find everything (Safari's cache and folders from removed apps), turn on **Full Disk Access** in **Privacy & Security**. The app shows a button that opens the right screen.

Works on macOS 14 or later.

### Windows

1. Download `AllClean-x.y.z-windows-x64-setup.exe` and double-click it.
2. The installer isn't signed, so Windows may show the blue SmartScreen window. Click **More info**, then **Run anyway**.
3. Follow the installer. It installs for your user only, with no admin password, unless you choose to install for all users.

To uninstall, use **Settings › Apps › AllClean › Uninstall**. Works on Windows 10 and 11, 64-bit.

### Linux

**.deb** (Ubuntu, Debian, Mint, Pop!_OS):

```bash
sudo apt install ./AllClean-x.y.z-linux-amd64.deb
```

AllClean shows up in your apps menu. To remove it: `sudo apt remove allclean`.

**AppImage** (any distribution):

```bash
chmod +x AllClean-x.y.z-x86_64.AppImage
./AllClean-x.y.z-x86_64.AppImage
```

If it doesn't open and mentions FUSE, install `libfuse2` (on Ubuntu 24.04 the package is called `libfuse2t64`).

The tray icon needs the AppIndicator library (`libayatana-appindicator3-1`) and, on GNOME, the AppIndicator extension. Without them the app works normally, just without the icon. Works on Linux x86_64 with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later).

### First launch

AllClean isn't signed with a paid Apple Developer ID or a Windows code signing certificate. Those cost money every year, and this is a free project. So the first time, your system warns that it doesn't know the developer. That warning is about the missing paid certificate, not about anything found in the file. To make sure the file is the one built here, see [Verify your download](#verify-your-download).

- **macOS:** on macOS 14, right-click **AllClean** in Applications and choose **Open**, then **Open** again. On macOS 15 and later, try to open it once and close the warning, then go to **System Settings › Privacy & Security**, scroll down and click **Open Anyway**. The app has an ad-hoc signature with the hardened runtime on, so macOS still protects it from other programs injecting code.
- **Windows:** if the blue SmartScreen window shows up, click **More info**, then **Run anyway**. SmartScreen warns about programs it hasn't seen many times yet.

You do this once for each version you download.

### Verify your download

Each release comes with `SHA256SUMS.txt`, a list of the files and their SHA-256 checksums.

1. **Checksum.** Compare the file you downloaded with the list:
   - macOS: `grep apple-silicon SHA256SUMS.txt | shasum -a 256 -c` (or `intel` for an Intel Mac)
   - Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`
   - Windows (PowerShell): `Get-FileHash AllClean-x.y.z-windows-x64-setup.exe` and compare the hash with the line in `SHA256SUMS.txt`.
2. **Signature.** When the release has `SHA256SUMS.txt.minisig2`, it is a [minisign](https://jedisct1.github.io/minisign/) signature of `SHA256SUMS.txt` made with the project's key. That one signature covers every installer, because `SHA256SUMS.txt` holds the checksum of each one: check the signature, then the checksum (step 1). You need minisign 2.0 or newer, because the key is a post-quantum (SLH-DSA) key and minisign 0.12 and earlier can't check it. Install it with `brew install minisign`, or take the Linux or Windows build from its site (some Linux distributions still ship an older version), and run this in the folder with the downloaded files:

   ```bash
   minisign -Vm SHA256SUMS.txt -P U0xuRHcB/D0JuEc0EpNeroBjD2JZIC4vzWhGtjIOFXylk/YNSHhQGxlU
   ```

   The key above is AllClean's public key (key ID `B8093DFC0177446E`).
   It must say `Signature and comment signature verified`. The general form is `minisign -Vm <file> -P <key>`.
3. **Provenance.** Once the repository is public, each release file also has a GitHub build attestation, which shows that it was built by this repository's workflow. With the [GitHub CLI](https://cli.github.com):

   ```bash
   gh attestation verify AllClean-x.y.z-linux-amd64.deb --repo muchhugo/AllClean
   ```

## What it cleans

Each system has its own list of known places. The main ones:

| Category | Mac | Windows | Linux |
|---|---|---|---|
| **System junk** | App caches, shared caches, logs, Quick Look thumbnails and temp files untouched for a day | Temp folders (yours and Windows'), thumbnail and internet caches, shader caches (DirectX, NVIDIA, AMD, Intel), error reports and caches of Electron apps, Steam and Spotify. To review: Prefetch, Windows Update downloads, crash dumps and update logs | Everything in `~/.cache`, your files in `/tmp` untouched for a day, thumbnails, shader caches (Mesa, NVIDIA) and caches of Electron apps and Steam. To review: `/var/tmp`, APT, DNF and pacman packages and crash reports |
| **Browsers** | Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi and Dia, every profile | Chrome, Edge, Brave, Opera, Vivaldi and Firefox, every profile | Chrome, Chromium, Firefox, Brave, Edge, Opera and Vivaldi, every profile |
| **AI tools** | Ollama, LM Studio, Hugging Face, PyTorch, Whisper, Cursor, Windsurf, Claude, ChatGPT, Claude Code and Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code and Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code and Codex |
| **Possible leftovers from removed apps** | Folders in `~/Library` | Folders in AppData; shared ProgramData findings are read-only | Folders in `~/.config`, `~/.cache` and `~/.local/share` |
| **Developer** | Git worktrees, idle `node_modules`, Xcode DerivedData and caches for npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo and Go | Git worktrees, idle `node_modules` and caches for VS Code, npm, Yarn, pnpm, Bun, pip, uv, NuGet, Maven, Gradle, Cargo, Go, Electron and Playwright | Git worktrees, idle `node_modules` and caches for VS Code, JetBrains, npm, Yarn, pnpm, Bun, node-gyp, pip, uv, Maven, Gradle, Cargo, Go, Electron and Playwright |
| **Old files** | Forgotten `.dmg` and `.pkg` files in Downloads | Forgotten `.exe`, `.msi` and `.iso` files in Downloads | Forgotten `.deb`, `.rpm`, `.AppImage` and `.iso` files in Downloads |

Places marked to review (like Windows Prefetch, which makes apps open slower for a few days) say why on the list, are never pre-checked and never join the one-click clean. Places only an administrator can change show a lock. On Windows and Linux the system ones (Windows Update downloads, Windows' own Temp, crash dumps, the journal, package caches) can be chosen too: the clean then asks for the administrator password once and deletes them for good. Temp folders lose only what nothing touched for a day, and files in use are skipped.

Review leftover folders before removing them: a match is an estimate, and these folders can contain settings and other app data.

Browser bookmarks, passwords and history stay. So do worktrees with uncommitted changes and `node_modules` folders used in the last 60 days.

**Privacy** is an extra category, off until you turn on **Show privacy cleanup** in Settings. It lists, per browser profile, the history and the cookies of Chrome, Edge, Brave, Vivaldi, Opera, Chromium and Arc (Mac), Firefox's cookies and cache, Safari's history (Mac, with Full Disk Access) and the system's lists of recent items. Nothing in it comes checked, an open browser's items can't be chosen, and clearing cookies signs you out of every site in that browser, which the question before cleaning says by name. Saved passwords, bookmarks, extensions and autofill never go. Firefox keeps its history in the same file as the bookmarks, so only Firefox itself can clear it.

## Tools

| Tool | macOS | Windows | Linux |
|---|---|---|---|
| Quick, full or custom scan | Yes | Yes | Yes |
| Large files, disk map and duplicates | Yes | Yes | Yes |
| Trash viewer and startup items | Yes | Yes | Yes |
| Git branches and worktrees | Yes | Yes | Yes |
| Uninstall installed apps and review their files | Yes | Yes | Yes |

- **Scan:** the quick scan looks for caches and junk. The full scan (the default) also looks for large files, duplicates and old Git branches. A custom scan lets you choose which extra searches to run. macOS also suggests apps to review for removal. Extra results stay outside the one-click cache clean.
- **Large files:** choose a minimum size from 100 MB to 5 GB, a location, and filters for age and type. Files above 5 GB can also appear.
- **Uninstall apps (Mac only):** review an installed app's size and related folders, including some folders outside `~/Library`. Files matched only by name start unchecked, and shared app data is not offered. AllClean removes the app first and handles selected related files only if that succeeds. Items an app left outside your home folder, like launch daemons, helper tools and install receipts, are listed apart and start unchecked: removing them asks for the administrator password once and deletes them for good. Close the app before uninstalling.
- **Uninstall apps (Windows and Linux):** AllClean starts the app's own uninstaller (on Windows, the one listed in Settings; on Linux, `flatpak uninstall` or `snap remove`) and waits for it, then offers what was left behind: the install folder, folders named exactly like the app in AppData, ProgramData, `~/.config`, `~/.local/share` and `~/.cache`, and its Start menu shortcuts. AppImages go like any cleaned item. Apps from the distro's package manager are never removed by AllClean: it shows the exact `apt`, `dnf`, `zypper` or `pacman` command to run in a terminal. Leftovers found only by name start unchecked, folders that another installed app could use are never offered, and folders for all users are only shown. Registry entries are not touched.

## How it keeps you safe

- By default, cleanup moves files to the system's **Trash** (**Recycle Bin** on Windows). You can restore them while they are still there. Moving files to the Trash does not, by itself, free disk space.
- If you explicitly enable permanent deletion in **Settings**, selected files bypass the Trash after confirmation. **Empty Trash** also removes files permanently. Neither action can be undone from the Trash.
- Nothing goes without your choice. Only caches that apps recreate on their own come pre-checked.
- The **Never delete** list starts with Documents, Desktop, Pictures, Videos and Music, plus each system's own: iCloud Drive, Mail, Messages and keychains on the Mac; OneDrive and saved credentials on Windows; keyrings and `pass` on Linux. You can add folders, files or name patterns like `*.fcpbundle`. A pattern also protects matching files inside a folder: that folder is never deleted as a whole. A pattern with a `/` is matched against the whole path: `~/` stands for your home folder, and `art/*.psd` matches in any folder named `art`.
- Skips anything changed in the last 7 days (you can change this), worktrees with uncommitted changes in git and caches of apps that are open.
- Before moving anything, AllClean checks every item again. It refuses anything outside the places it cleans, the main folders in your home folder and anything on **Never delete**. SSH and GPG keys, saved passwords, mail, browser profiles and synced folders (iCloud, OneDrive) never go, even if you remove them from the list.

## Menu bar, notch and tray

- **Mac:** the menu bar icon shows the total and has a button that cleans only the safe caches, after you confirm. On Macs with a notch, the total shows next to the notch, and the same shortcuts open when you hover over it. The Dock icon shows the total found.
- **Windows and Linux:** an icon in the system tray opens AllClean and shows the total. With it on, closing the window keeps the app running in the tray.

You can turn each one on or off in **Settings › General**.

## Languages

AllClean speaks English, Spanish and Portuguese. It follows your system's language, and you can choose another one in **Settings**.

## Updates

AllClean looks at this repository's [Releases](https://github.com/muchhugo/AllClean/releases) and tells you when a new version is out. It doesn't download or install anything: the button opens the release page. You can turn this off in **Settings › Updates**.

## Logs and crash reports

If something goes wrong, these files help find the cause. Look them over before you attach them to an issue.

| System | Where to look |
|---|---|
| macOS | Crash reports in `~/Library/Logs/DiagnosticReports`, named `AllClean-….ips` (in the Finder, use **Go › Go to Folder**). App messages in the **Console** app, searching for `AllClean`, or in Terminal: `log show --last 30m --predicate 'process == "AllClean"'`. If the app hangs with the spinning wheel, open **Activity Monitor**, pick AllClean and use **⋯ › Sample Process** while it's stuck. That file shows where it stopped. |
| Windows | The app log at `%LOCALAPPDATA%\AllClean\logs\allclean.log` (paste the path into the File Explorer address bar). Crashes also show in **Event Viewer › Windows Logs › Application** as an "Application Error" for `allclean.exe`. |
| Linux | The app log at `~/.local/share/AllClean/logs/allclean.log`. To see messages live, open it from a terminal: `allclean` (.deb package) or `./AllClean-x.y.z-x86_64.AppImage`. |

Settings are stored in `~/Library/Preferences/io.github.muchhugo.allclean.plist` on the Mac, `%APPDATA%\AllClean\settings.json` on Windows and `~/.config/AllClean/settings.json` on Linux.

## Contributing

AllClean is open source, and all help is welcome.

- Found a bug? [Open an issue](https://github.com/muchhugo/AllClean/issues/new?template=bug.md) and tell us what happened, your system and the version. The log helps a lot.
- Have an idea, or know a folder worth cleaning on any system? [Suggest it here](https://github.com/muchhugo/AllClean/issues/new?template=feature_request.md).
- Want to send code? The [contributing guide](CONTRIBUTING.md) explains how the project is built, how to build each version and how to open a pull request.
- Found a security problem? See the [security policy](SECURITY.md).

## License

[MIT](LICENSE). Made by [Hugo Masuk](https://github.com/muchhugo). The Windows and Linux version uses [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) by Zed Industries under the Apache License 2.0 (see [`desktop/NOTICE`](desktop/NOTICE)).
