<p align="center">
  <img src="docs/assets/icon.png" width="128" height="128" alt="Ícone do AllClean">
</p>

<h1 align="center">AllClean</h1>

<p align="center">
  Um limpador simples e de código aberto para Mac, Windows e Linux.<br>
  Ele acha o que dá pra apagar, mostra o tamanho e deixa você escolher. Tudo vai para a Lixeira.
</p>

<p align="center">
  <a href="https://github.com/muchhugo/AllClean/releases/latest"><img alt="Versão" src="https://img.shields.io/github/v/release/muchhugo/AllClean?label=vers%C3%A3o&color=2463EB"></a>
  <img alt="macOS 14 ou mais novo" src="https://img.shields.io/badge/macOS-14%2B-2463EB">
  <img alt="Windows 10 ou mais novo" src="https://img.shields.io/badge/Windows-10%2B-2463EB">
  <img alt="Linux x86_64" src="https://img.shields.io/badge/Linux-x86__64-2463EB">
  <a href="LICENSE"><img alt="Licença MIT" src="https://img.shields.io/badge/licen%C3%A7a-MIT-2463EB"></a>
  <a href="https://github.com/muchhugo/AllClean/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/muchhugo/AllClean/build.yml?branch=main&label=build"></a>
</p>

<p align="center">
  <a href="https://github.com/muchhugo/AllClean/releases/latest"><b>Baixar</b></a> •
  <a href="https://github.com/muchhugo/AllClean/releases"><b>Novidades</b></a> •
  <a href="https://github.com/muchhugo/AllClean/issues/new?template=bug.md"><b>Reportar um problema</b></a> •
  <a href="https://github.com/muchhugo/AllClean/issues/new?template=ideia.md"><b>Sugerir uma ideia</b></a> •
  <a href="CONTRIBUTING.md"><b>Contribuir</b></a>
</p>

<p align="center"><a href="#english">Read in English</a></p>

---

## Índice

- [Instalar](#instalar)
- [O que ele limpa](#o-que-ele-limpa)
- [Ferramentas](#ferramentas)
- [Como ele protege você](#como-ele-protege-você)
- [Barra de menus, notch e bandeja](#barra-de-menus-notch-e-bandeja)
- [Atualizações](#atualizações)
- [Logs e relatórios de crash](#logs-e-relatórios-de-crash)
- [Contribuir](#contribuir)
- [Licença](#licença)

## Instalar

Todos os arquivos ficam na [página de Releases](https://github.com/muchhugo/AllClean/releases/latest). Em qualquer sistema, o AllClean abre sem analisar nada: a análise começa quando você clica em **Analisar**, e dá pra cancelar a qualquer momento.

| Sistema | Arquivo |
|---|---|
| Mac com Apple silicon (M1 ou mais novo) | `AllClean-x.y.z-apple-silicon.dmg` |
| Mac com Intel | `AllClean-x.y.z-intel.dmg` |
| Windows 10 ou 11 (64 bits) | `AllClean-x.y.z-windows-x64-setup.exe` |
| Ubuntu, Debian, Mint e parecidos | `AllClean-x.y.z-linux-amd64.deb` |
| Outras distribuições Linux | `AllClean-x.y.z-x86_64.AppImage` |

### macOS

1. Baixe o DMG do seu Mac. Não sabe qual é? O menu Apple › **Sobre Este Mac** mostra o chip.
2. Clique duas vezes no DMG e arraste o **AllClean** para a pasta **Aplicativos** na janela que abre.
3. Na primeira vez, o macOS avisa que não consegue verificar o desenvolvedor, porque o app não é assinado com uma conta paga da Apple. Tente abrir uma vez, feche o aviso, vá em **Ajustes do Sistema › Privacidade e Segurança**, role até o fim e clique em **Abrir Mesmo Assim**.
4. Para achar tudo (cache do Safari e pastas de apps removidos), libere o **Acesso Total ao Disco** em **Privacidade e Segurança**. O app mostra um botão que abre a tela certa.

Funciona no macOS 14 ou mais novo.

### Windows

1. Baixe o `AllClean-x.y.z-windows-x64-setup.exe` e clique duas vezes.
2. O instalador não é assinado, então o Windows pode mostrar a tela azul do SmartScreen. Clique em **Mais informações** e depois em **Executar assim mesmo**.
3. Siga o instalador. Ele instala só para o seu usuário, sem pedir senha de administrador, a menos que você escolha instalar para todos.

Para desinstalar, use **Configurações › Aplicativos › AllClean › Desinstalar**. Funciona no Windows 10 e 11, 64 bits.

### Linux

**.deb** (Ubuntu, Debian, Mint, Pop!_OS):

```bash
sudo apt install ./AllClean-x.y.z-linux-amd64.deb
```

O AllClean aparece no menu de aplicativos. Para remover: `sudo apt remove allclean`.

**AppImage** (qualquer distribuição):

```bash
chmod +x AllClean-x.y.z-x86_64.AppImage
./AllClean-x.y.z-x86_64.AppImage
```

Se ele não abrir e falar de FUSE, instale o `libfuse2` (no Ubuntu 24.04 o pacote se chama `libfuse2t64`).

O ícone na bandeja precisa da biblioteca AppIndicator (`libayatana-appindicator3-1`) e, no GNOME, da extensão AppIndicator. Sem elas, o app funciona normalmente, só sem o ícone. Funciona em Linux x86_64 com glibc 2.35 ou mais nova (Ubuntu 22.04, Debian 12, Fedora 36 e mais novos).

### Conferir o download

Cada release traz um `SHA256SUMS.txt`. Compare com:

- macOS: `shasum -a 256 AllClean-x.y.z-apple-silicon.dmg`
- Windows (PowerShell): `Get-FileHash AllClean-x.y.z-windows-x64-setup.exe`
- Linux: `sha256sum AllClean-x.y.z-linux-amd64.deb`

## O que ele limpa

Cada sistema tem a sua lista de lugares conhecidos. Os principais:

| Categoria | Mac | Windows | Linux |
|---|---|---|---|
| **Lixo do sistema** | Caches de apps, logs e temporários parados há dias | Cache de internet, caches de shader (DirectX, NVIDIA, AMD), relatórios de erro arquivados e caches do Discord, Slack e Spotify | Miniaturas, caches de shader (Mesa, NVIDIA) e caches do Discord, Slack e Spotify |
| **Navegadores** | Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi e Dia | Chrome, Edge, Brave, Opera e Vivaldi | Chrome, Chromium, Firefox, Brave, Edge, Opera e Vivaldi |
| **Ferramentas de IA** | Ollama, LM Studio, Hugging Face, PyTorch, Whisper, Cursor, Windsurf, Claude, ChatGPT, Claude Code e Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code e Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code e Codex |
| **Apps removidos** | Pastas em `~/Library` de apps que não estão mais instalados | | |
| **Desenvolvimento** | Worktrees do git, `node_modules` parados, DerivedData do Xcode e caches de npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo e Go | Worktrees do git, `node_modules` parados e caches de VS Code, npm, Yarn, pnpm, Bun, pip, uv, NuGet, Maven, Gradle, Cargo, Go, Electron e Playwright | Worktrees do git, `node_modules` parados e caches de VS Code, JetBrains, npm, Yarn, pnpm, Bun, node-gyp, pip, uv, Maven, Gradle, Cargo, Go, Electron e Playwright |
| **Arquivos antigos** | `.dmg` e `.pkg` esquecidos em Downloads | `.exe`, `.msi` e `.iso` esquecidos em Downloads | `.deb`, `.rpm`, `.AppImage` e `.iso` esquecidos em Downloads |

Favoritos, senhas e histórico dos navegadores ficam. Worktrees com mudanças não salvas e `node_modules` usados nos últimos 60 dias também.

## Ferramentas

- **Arquivos grandes** (todos os sistemas): acha arquivos de 100 MB até 5 GB na sua pasta pessoal, com tipo e idade, para você escolher o que sai.
- **Desinstalar apps** (só no Mac): lista os apps instalados com o tamanho e os arquivos que cada um deixa em `~/Library`. O app vai para a Lixeira primeiro, e os arquivos dele só vão junto se o app sair. Apps abertos não podem ser desinstalados.

## Como ele protege você

- Tudo vai para a **Lixeira** do sistema, e dá pra restaurar de lá.
- Nada sai sem você escolher. Só os caches que os apps recriam sozinhos vêm marcados.
- A lista **Nunca apagar** já vem com Documentos, Mesa, Imagens, Vídeos e Música, mais o que é de cada sistema: iCloud Drive, Mail, Mensagens e chaves no Mac; OneDrive e senhas salvas no Windows; chaveiros e o `pass` no Linux. Você pode adicionar pastas, arquivos ou padrões de nome como `*.fcpbundle`.
- Pula o que mudou nos últimos 7 dias (dá pra ajustar), worktrees com mudanças não salvas no git e caches de apps abertos.
- Antes de mover, o AllClean confere cada item de novo. Ele recusa o que estiver fora dos lugares que limpa, as pastas principais da sua pasta pessoal e o que estiver em **Nunca apagar**. Chaves SSH e GPG, senhas salvas, e-mail, perfis de navegador e pastas sincronizadas (iCloud, OneDrive) nunca saem, mesmo se você tirar da lista.

## Barra de menus, notch e bandeja

- **Mac:** o ícone na barra de menus mostra o total e tem um botão para limpar só os caches seguros, com confirmação. Em Macs com notch, o total aparece ao lado do notch e os mesmos atalhos abrem quando você passa o mouse. O ícone do Dock mostra o total encontrado.
- **Windows e Linux:** um ícone na bandeja do sistema abre o AllClean e mostra o total. Com ele ligado, fechar a janela deixa o app rodando na bandeja.

Dá pra ligar ou desligar cada um em **Ajustes › Geral**.

## Atualizações

O AllClean olha os [Releases](https://github.com/muchhugo/AllClean/releases) deste repositório e avisa quando sai uma versão nova. Ele não baixa nem instala nada: o botão abre a página do release. Dá pra desligar em **Ajustes › Atualizações**.

## Logs e relatórios de crash

Se algo der errado, estes arquivos ajudam a achar a causa. Dê uma olhada neles antes de anexar numa issue.

| Sistema | Onde olhar |
|---|---|
| macOS | Relatórios de crash em `~/Library/Logs/DiagnosticReports`, com nome `AllClean-….ips` (no Finder, **Ir › Ir para a Pasta**). Mensagens do app no app **Console**, buscando por `AllClean`, ou no Terminal: `log show --last 30m --predicate 'process == "AllClean"'`. Se o app travar com a roda girando, abra o **Monitor de Atividade**, escolha AllClean e use **⋯ › Amostrar processo** enquanto ele está travado; esse arquivo mostra onde ele parou. |
| Windows | Log do app em `%LOCALAPPDATA%\AllClean\logs\allclean.log` (cole o caminho na barra de endereço do Explorador de Arquivos). Crashes também aparecem no **Visualizador de Eventos › Logs do Windows › Aplicativo**, como "Erro de Aplicativo" do `allclean.exe`. |
| Linux | Log do app em `~/.local/share/AllClean/logs/allclean.log`. Para ver as mensagens ao vivo, abra pelo terminal: `allclean` (pacote .deb) ou `./AllClean-x.y.z-x86_64.AppImage`. |

Os ajustes ficam em `~/Library/Preferences/io.github.muchhugo.allclean.plist` no Mac, em `%APPDATA%\AllClean\settings.json` no Windows e em `~/.config/AllClean/settings.json` no Linux.

## Contribuir

O AllClean é de código aberto, e toda ajuda é bem-vinda.

- Achou um problema? [Abra uma issue](https://github.com/muchhugo/AllClean/issues/new?template=bug.md) contando o que aconteceu, o sistema e a versão. O log ajuda muito.
- Tem uma ideia, ou conhece uma pasta que vale limpar em qualquer sistema? [Sugira aqui](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md).
- Quer mandar código? O [guia de contribuição](CONTRIBUTING.md) explica como o projeto é feito, como compilar cada versão e como enviar um pull request.
- Achou uma falha de segurança? Veja a [política de segurança](SECURITY.md).

## Licença

[MIT](LICENSE). Feito por [Hugo Masuk](https://github.com/muchhugo). A versão de Windows e Linux usa o [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), da Zed Industries, sob a licença Apache 2.0 (veja [`desktop/NOTICE`](desktop/NOTICE)).

---

<h2 id="english">English</h2>

AllClean is a simple, open source cleaner for Mac, Windows and Linux. It finds what you could delete, shows the size and lets you choose. Everything goes to the Trash.

### Install

Everything is on the [Releases page](https://github.com/muchhugo/AllClean/releases/latest). On every system AllClean opens without scanning: the scan starts when you click **Scan**, and you can cancel it any time.

| System | File |
|---|---|
| Mac with Apple silicon (M1 or newer) | `AllClean-x.y.z-apple-silicon.dmg` |
| Mac with Intel | `AllClean-x.y.z-intel.dmg` |
| Windows 10 or 11 (64-bit) | `AllClean-x.y.z-windows-x64-setup.exe` |
| Ubuntu, Debian, Mint and similar | `AllClean-x.y.z-linux-amd64.deb` |
| Other Linux distributions | `AllClean-x.y.z-x86_64.AppImage` |

**macOS 14 or later.** Double-click the DMG and drag **AllClean** into **Applications**. The first time, macOS can't verify the developer, because the app isn't signed with a paid Apple account: try to open it once, then go to **System Settings › Privacy & Security** and click **Open Anyway**. Give AllClean **Full Disk Access** there to find Safari's cache and removed apps' folders.

**Windows 10 or 11, 64-bit.** Double-click the setup file. It isn't signed, so SmartScreen may show a blue screen: click **More info**, then **Run anyway**. It installs for your user only, with no admin prompt, unless you choose all users. Uninstall from **Settings › Apps › AllClean**.

**Linux x86_64, glibc 2.35 or newer** (Ubuntu 22.04, Debian 12, Fedora 36 and later). For the .deb, run `sudo apt install ./AllClean-x.y.z-linux-amd64.deb`. For the AppImage, `chmod +x` it and run it; if it mentions FUSE, install `libfuse2` (`libfuse2t64` on Ubuntu 24.04). The tray icon needs `libayatana-appindicator3-1`, and on GNOME the AppIndicator extension; without them the app works, just without the icon.

**Check the download** against `SHA256SUMS.txt` with `shasum -a 256` on macOS, `Get-FileHash` in PowerShell or `sha256sum` on Linux.

### What it cleans

Each system has its own list of known places:

- **System junk:** app caches, logs and temp files on the Mac; internet cache, shader caches, archived error reports and Discord, Slack and Spotify caches on Windows; thumbnails, shader caches and Discord, Slack and Spotify caches on Linux.
- **Browsers:** Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi and Dia on the Mac; Chrome, Edge, Brave, Opera and Vivaldi on Windows; Chrome, Chromium, Firefox, Brave, Edge, Opera and Vivaldi on Linux. Bookmarks, passwords and history stay.
- **AI tools:** Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code and Codex everywhere, plus Whisper, Windsurf, Claude and ChatGPT on the Mac.
- **Removed apps** (Mac): folders in `~/Library` from apps that are no longer installed.
- **Developer:** stale git worktrees, idle `node_modules` and package manager and editor caches (npm, Yarn, pnpm, Bun, pip, uv, Gradle, Cargo, Go and more, plus Xcode on the Mac, NuGet on Windows and JetBrains on Linux).
- **Old files:** forgotten installers in Downloads (`.dmg` and `.pkg`, `.exe` and `.msi`, or `.deb`, `.rpm` and `.AppImage`).

### Tools

- **Large files** (all systems): finds files from 100 MB up to 5 GB in your home folder, with type and age, so you pick what goes.
- **Uninstall apps** (Mac only): lists installed apps with their size and the files each keeps in `~/Library`. The app goes to the Trash first, and its files follow only if the app was moved.

### How it keeps you safe

- Everything goes to the system's **Trash** (the **Recycle Bin** on Windows), so you can restore it.
- Nothing goes without your choice. Only caches that apps recreate on their own come pre-checked.
- **Never delete** starts with Documents, Desktop, Pictures, Videos and Music, plus each system's own: iCloud Drive, Mail, Messages and keychains on the Mac; OneDrive and saved credentials on Windows; keyrings and `pass` on Linux. Add folders, files or name patterns.
- Skips anything changed in the last 7 days (adjustable), worktrees with uncommitted changes and caches of apps that are open.
- Before moving anything, AllClean checks every item again. SSH and GPG keys, saved passwords, mail, browser profiles and synced folders (iCloud, OneDrive) never go, even if you remove them from the list.

### Menu bar, notch and tray

On the Mac, the menu bar icon shows the total and can clean only the safe caches, the notch shows the total on Macs that have one, and so does the Dock icon. On Windows and Linux a tray icon opens AllClean and shows the total; with it on, closing the window keeps the app in the tray. Turn each one on or off in **Settings › General**.

### Updates

AllClean looks at this repository's [Releases](https://github.com/muchhugo/AllClean/releases) and tells you when a new version is out. It doesn't download or install anything: the button opens the release page. Turn it off in **Settings › Updates**.

### Logs and crash reports

Please look these over before attaching them to an issue.

- **macOS:** crash reports in `~/Library/Logs/DiagnosticReports` named `AllClean-….ips`; app messages in the **Console** app (search for `AllClean`) or with `log show --last 30m --predicate 'process == "AllClean"'`. If the app hangs with the spinning wheel, open **Activity Monitor**, pick AllClean and use **⋯ › Sample Process** while it hangs; that file shows where it stopped.
- **Windows:** the app log at `%LOCALAPPDATA%\AllClean\logs\allclean.log`; crashes also show in **Event Viewer › Windows Logs › Application** as an "Application Error" for `allclean.exe`.
- **Linux:** the app log at `~/.local/share/AllClean/logs/allclean.log`; run `allclean` (or the AppImage) from a terminal to see messages live.

Settings live in `~/Library/Preferences/io.github.muchhugo.allclean.plist` on the Mac, `%APPDATA%\AllClean\settings.json` on Windows and `~/.config/AllClean/settings.json` on Linux.

### Contributing

Found a bug or have an idea? [Open an issue](https://github.com/muchhugo/AllClean/issues/new/choose). Want to send code? The [contributing guide](CONTRIBUTING.md) explains how each version is built and how to open a pull request. For security issues, see [SECURITY.md](SECURITY.md).

### License

[MIT](LICENSE). Made by [Hugo Masuk](https://github.com/muchhugo). The Windows and Linux version uses [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) by Zed Industries under the Apache License 2.0 (see [`desktop/NOTICE`](desktop/NOTICE)).
