# Contribuir com o AllClean

Obrigado por querer ajudar. Este guia explica como o projeto é feito, como compilar cada versão e como enviar uma mudança. [English below](#english).

## Issues

- **Problema:** use o modelo [Reportar um problema](https://github.com/muchhugo/AllClean/issues/new?template=bug.md). Conte o que você fez, o que esperava e o que aconteceu, com a versão do AllClean, o sistema (macOS, Windows ou Linux) e a versão dele. Se o app fechou sozinho ou travou, anexe o log ou o relatório de crash (veja [onde achar](#logs-e-relatórios-de-crash)).
- **Ideia:** use o modelo [Sugerir uma ideia](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md). Para uma pasta nova que vale limpar, diga o sistema, o caminho, qual app a cria e se o app recria a pasta sozinho.
- **Falha de segurança:** não conte os detalhes numa issue pública. Veja a [política de segurança](SECURITY.md).

### Logs e relatórios de crash

| Sistema | Onde olhar |
|---|---|
| macOS | `~/Library/Logs/DiagnosticReports/AllClean-….ips` e o app **Console** (busque por `AllClean`). Se travar, a amostra do processo no **Monitor de Atividade** |
| Windows | `%LOCALAPPDATA%\AllClean\logs\allclean.log` e **Visualizador de Eventos › Logs do Windows › Aplicativo** |
| Linux | `~/.local/share/AllClean/logs/allclean.log`, ou abra `allclean` pelo terminal |

Os logs guardam avisos e o ponto do código onde algo falhou, não a lista do que a análise encontrou. Mesmo assim, dê uma olhada antes de anexar.

## Como o projeto é feito

- **Motor em Rust** (`engine/`): a busca, a lista de lugares conhecidos de cada sistema (`catalog.rs`), as regras de "nunca apagar", o desinstalador do Mac, a busca de arquivos grandes, as worktrees do git e o envio para a Lixeira. Ele não sabe nada de tela, e o mesmo código roda no Mac, no Windows e no Linux.
- **App do Mac em SwiftUI** (`Sources/AllClean`): as telas, a barra de menus, o notch e o Dock. Ele chama o motor pelas funções C de `engine/include/allclean_engine.h`, trocando JSON.
- **App de Windows e Linux em GPUI** (`desktop/`): as mesmas telas, na mesma ordem e com os mesmos textos, mais o ícone na bandeja. Ele usa o motor direto como biblioteca Rust.
- **Design** (`design/tokens.json`): cores, medidas e raios usados pelos dois apps. `python3 design/generate.py` gera o `Sources/AllClean/Design/Tokens.swift` para o Mac, e o app de Windows e Linux lê o mesmo arquivo. Mude o JSON, não o arquivo gerado.
- **A trava** (`engine/src/guard.rs`): a última conferência antes de qualquer item ir para a Lixeira. Toda mudança que move arquivos passa por ela.
- **Instaladores** (`packaging/`): a janela do DMG, o script do Inno Setup para o Windows e os arquivos do .deb e do AppImage.

## Compilar

### Só o motor (qualquer sistema)

Precisa de Rust (`rustup`, versão estável). A linha de comando só lê, não apaga nada:

```bash
cd engine
cargo test
cargo run --bin allclean -- scan --pt
```

### Mac

Precisa de um Mac com Xcode 26 (ou Swift 6.2) e Rust.

```bash
./scripts/build-app.sh 0.1.0
open "build/$(uname -m)/AllClean.app"
```

O script compila o motor para Apple silicon e Intel, compila um app para cada chip e monta um DMG para cada um em `build/`. Para a janela de arrastar para Aplicativos, instale o `dmgbuild` antes: `pip install dmgbuild==1.6.7`. Sem ele, sai um DMG simples.

### Windows

Precisa de Rust estável (1.100 ou mais novo) com o alvo MSVC e das Ferramentas de Build do Visual Studio com "Desenvolvimento para desktop com C++".

```powershell
cd desktop
cargo run --release
```

Para gerar o instalador, instale o [Inno Setup 6](https://jrsoftware.org/isinfo.php) e rode, na raiz do repositório:

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /DAppVersion=0.1.0 packaging\windows\allclean.iss
```

O instalador sai em `build\AllClean-0.1.0-windows-x64-setup.exe`.

### Linux

Precisa de Rust estável (1.100 ou mais novo) e destas bibliotecas (nomes do Ubuntu e Debian):

```bash
sudo apt install libgtk-3-dev libayatana-appindicator3-dev libxdo-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
  libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype-dev
cd desktop
cargo run --release
```

Para gerar os pacotes, depois de `cargo build --release` em `desktop/`:

```bash
# .deb
cargo install cargo-deb --locked --version 3.8.0
cd desktop && cargo deb --no-build --deb-version 0.1.0 -o ../build/AllClean-0.1.0-linux-amd64.deb && cd ..

# AppImage (baixe o appimagetool em github.com/AppImage/appimagetool)
packaging/linux/build-appimage.sh 0.1.0 desktop/target/release/allclean build ./appimagetool-x86_64.AppImage
```

## Antes de enviar um pull request

1. Abra uma issue antes, se a mudança for grande, para combinar o caminho.
2. Rode e deixe passando no que você mexeu:
   ```bash
   # motor
   cd engine && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   # app de Windows e Linux
   cd desktop && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   # tokens de design
   python3 design/generate.py --check
   ```
3. Toda pasta nova que o AllClean limpa precisa de um teste e não pode afrouxar a trava. Diga para qual sistema ela vale.
4. Mudança de tela vale para os dois apps: o Mac e o de Windows e Linux têm as mesmas telas, textos e cores.
5. Use [Conventional Commits](https://www.conventionalcommits.org/), com uma mudança por commit. Exemplo: `feat(engine): adicionar cache do Zed`.
6. Na descrição do pull request, conte o que muda para quem usa o app e em quais sistemas você testou.

O GitHub Actions compila e testa o motor no Mac, no Windows e no Linux, compila o app do Mac e abre ele numa tela virtual, e gera e abre os instaladores de Windows e Linux em todo pull request.

## Versões

Uma versão nova sai quando o número no arquivo `VERSION` muda na `main`. O GitHub Actions compila tudo e publica o release com os dois DMGs (Apple silicon e Intel), o instalador do Windows, o .deb, o AppImage e o `SHA256SUMS.txt`. Se o release for apagado, rode o workflow Build na `main` pela aba Actions (Run workflow) para publicar de novo.

---

<h2 id="english">English</h2>

Thanks for helping.

### Issues

- **Bugs:** use the [bug template](https://github.com/muchhugo/AllClean/issues/new?template=bug.md) with your AllClean version and your system (macOS, Windows or Linux) and its version. If the app quit or froze, attach the log or crash report:
  - **macOS:** `~/Library/Logs/DiagnosticReports/AllClean-….ips` and the **Console** app (search for `AllClean`). For a hang, a process sample from **Activity Monitor**.
  - **Windows:** `%LOCALAPPDATA%\AllClean\logs\allclean.log` and **Event Viewer › Windows Logs › Application**.
  - **Linux:** `~/.local/share/AllClean/logs/allclean.log`, or run `allclean` from a terminal.

  Logs hold warnings and the code location of a failure, not the list of what a scan found, but please look them over first.
- **Ideas:** use the [idea template](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md). For a new folder worth cleaning, include the system, its path, which app creates it and whether the app recreates it.
- **Security issues:** don't post the details in a public issue. See [SECURITY.md](SECURITY.md).

### How it's built

- A **Rust engine** in `engine/` does the scanning, each system's list of known places (`catalog.rs`), the "never delete" rules, the Mac uninstaller, the large file finder and moving things to the Trash. The same code runs on all three systems.
- The **Mac app** in `Sources/AllClean` is SwiftUI and calls the engine through the C functions in `engine/include/allclean_engine.h`, exchanging JSON.
- The **Windows and Linux app** in `desktop/` is GPUI, with the same screens, order and texts plus a tray icon. It uses the engine directly as a Rust library.
- **Design tokens** live in `design/tokens.json`. `python3 design/generate.py` writes `Sources/AllClean/Design/Tokens.swift`; the desktop app reads the same JSON. Edit the JSON, not the generated file.
- `engine/src/guard.rs` checks every item one last time before it goes to the Trash.
- `packaging/` holds the DMG window, the Inno Setup script and the .deb and AppImage files.

### Build

- **Engine only** (any system, Rust stable): `cd engine && cargo test && cargo run --bin allclean -- scan`.
- **Mac** (Xcode 26 or Swift 6.2, and Rust): `./scripts/build-app.sh 0.1.0` builds one app and one DMG per chip in `build/`. Install `dmgbuild==1.6.7` with pip for the drag-to-Applications window.
- **Windows** (Rust 1.100+ with MSVC and Visual Studio Build Tools with "Desktop development with C++"): `cd desktop && cargo run --release`. For the installer, install Inno Setup 6 and run `ISCC.exe /DAppVersion=0.1.0 packaging\windows\allclean.iss` from the repository root.
- **Linux** (Rust 1.100+ and the libraries listed above): `cd desktop && cargo run --release`. For packages, use `cargo deb` (cargo-deb 3.8.0) in `desktop/` and `packaging/linux/build-appimage.sh` with appimagetool.

### Before a pull request

Open an issue first for big changes. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` in `engine/` and `desktop/`, and `python3 design/generate.py --check`. Add a test for any new place AllClean cleans and say which system it's for. Screen changes go to both apps. Use [Conventional Commits](https://www.conventionalcommits.org/), and describe what changes for people using the app and which systems you tested on.

### Releases

A new version is published when `VERSION` changes on `main`, with both DMGs, the Windows installer, the .deb, the AppImage and `SHA256SUMS.txt`. If the release is deleted, run the Build workflow on `main` from the Actions tab (Run workflow) to publish it again.
