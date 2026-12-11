<p align="center">
  <img src="docs/assets/icon.png" width="128" height="128" alt="Ícone do AllClean">
</p>

<h1 align="center">AllClean</h1>

<p align="center">
  Um limpador de Mac simples e de código aberto.<br>
  Ele acha o que dá pra apagar, mostra o tamanho e deixa você escolher. Tudo vai para a Lixeira.
</p>

<p align="center">
  <a href="https://github.com/muchhugo/AllClean/releases/latest"><img alt="Versão" src="https://img.shields.io/github/v/release/muchhugo/AllClean?label=vers%C3%A3o&color=2463EB"></a>
  <img alt="macOS 14 ou mais novo" src="https://img.shields.io/badge/macOS-14%2B-2463EB">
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

- [O que ele limpa](#o-que-ele-limpa)
- [Ferramentas](#ferramentas)
- [Como ele protege você](#como-ele-protege-você)
- [Barra de menus, notch e Dock](#barra-de-menus-notch-e-dock)
- [Instalar](#instalar)
- [Atualizações](#atualizações)
- [Contribuir](#contribuir)
- [Licença](#licença)

## O que ele limpa

| Categoria | O que entra |
|---|---|
| **Lixo do sistema** | Caches de apps, logs e arquivos temporários parados há dias. |
| **Navegadores** | Cache do Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi e Dia. Favoritos, senhas e histórico ficam. |
| **Ferramentas de IA** | Modelos do Ollama e do LM Studio, caches do Hugging Face, PyTorch, Whisper, Cursor, Windsurf, Claude e ChatGPT, conversas antigas do Claude Code e sessões do Codex. |
| **Apps removidos** | Pastas em `~/Library` de apps que não estão mais instalados. |
| **Desenvolvimento** | Git worktrees velhas, `node_modules` parados há 60+ dias, DerivedData do Xcode e caches de npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo e Go. |
| **Arquivos antigos** | Instaladores `.dmg` e `.pkg` esquecidos em Downloads e arquivos grandes parados há meses. |

## Ferramentas

- **Desinstalar apps:** lista os apps instalados com o tamanho e os arquivos que cada um deixa em `~/Library`. O app vai para a Lixeira primeiro, e os arquivos dele só vão junto se o app sair. Apps abertos não podem ser desinstalados.
- **Arquivos grandes:** acha arquivos de 100 MB até 5 GB na sua pasta pessoal, com tipo e idade, para você escolher o que sai.

## Como ele protege você

- Tudo vai para a **Lixeira**. Dá pra usar "Pôr de Volta" no Finder.
- Nada sai sem você escolher. Só os caches que os apps recriam sozinhos vêm marcados.
- A lista **Nunca apagar** já vem com Documentos, Mesa, Fotos, Filmes, Música, iCloud Drive, Mail, Mensagens, chaves e backups do iPhone. Você pode adicionar pastas, arquivos ou padrões de nome como `*.fcpbundle`.
- Pula o que mudou nos últimos 7 dias (dá pra ajustar), worktrees com mudanças não salvas no git e caches de apps abertos.
- Antes de mover, o AllClean confere cada item de novo. Ele recusa o que estiver fora dos lugares que limpa, as pastas principais da sua pasta pessoal e o que estiver em **Nunca apagar**. Chaves SSH e GPG, Chaves e senhas, Mail, Mensagens e iCloud nunca saem, mesmo se você tirar da lista.

## Barra de menus, notch e Dock

O ícone na barra de menus mostra o total e tem um botão para limpar só os caches seguros, com confirmação. Em Macs com notch, o total aparece ao lado do notch e os mesmos atalhos abrem quando você passa o mouse. O ícone do Dock mostra o total encontrado. Dá pra ligar ou desligar cada um em **Ajustes › Geral**.

## Instalar

1. Na [página de Releases](https://github.com/muchhugo/AllClean/releases/latest), baixe o DMG do seu Mac:
   - `AllClean-x.y.z-apple-silicon.dmg` para Macs com chip M1 ou mais novo.
   - `AllClean-x.y.z-intel.dmg` para Macs com Intel.

   Não sabe qual é o seu? O menu Apple › **Sobre Este Mac** mostra o chip.
2. Clique duas vezes no DMG e arraste o **AllClean** para a pasta **Aplicativos** na janela que abre.
3. Na primeira vez, o macOS avisa que não consegue verificar o desenvolvedor, porque o app não é assinado com uma conta paga da Apple. Para liberar:
   - Tente abrir uma vez e feche o aviso.
   - Vá em **Ajustes do Sistema › Privacidade e Segurança**, role até o fim e clique em **Abrir Mesmo Assim**.
4. O AllClean abre sem analisar nada. A análise começa quando você clica em **Analisar o Mac**, e dá pra cancelar a qualquer momento.
5. Para achar tudo (cache do Safari e pastas de apps removidos), libere o **Acesso Total ao Disco** em **Privacidade e Segurança**. O app mostra um botão que abre a tela certa.

Funciona no macOS 14 ou mais novo, em Macs com Apple silicon ou Intel.

## Atualizações

O AllClean olha os [Releases](https://github.com/muchhugo/AllClean/releases) deste repositório e avisa quando sai uma versão nova. Ele não baixa nem instala nada: o botão abre a página do release. Dá pra desligar em **Ajustes › Atualizações**.

Cada release traz um `SHA256SUMS.txt`. Para conferir o download, rode `shasum -a 256 AllClean-x.y.z-apple-silicon.dmg` (ou `-intel.dmg`) no Terminal e compare.

## Contribuir

O AllClean é de código aberto, e toda ajuda é bem-vinda.

- Achou um problema? [Abra uma issue](https://github.com/muchhugo/AllClean/issues/new?template=bug.md) contando o que aconteceu e a versão do macOS.
- Tem uma ideia, ou conhece uma pasta que vale limpar? [Sugira aqui](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md).
- Quer mandar código? O [guia de contribuição](CONTRIBUTING.md) explica como o projeto é feito, como compilar e como enviar um pull request.

## Licença

[MIT](LICENSE). Feito por [Hugo Masuk](https://github.com/muchhugo).

---

<h2 id="english">English</h2>

AllClean is a simple, open source cleaner for the Mac. It finds what you could delete, shows the size and lets you choose. Everything goes to the Trash.

### What it cleans

- **System junk:** app caches, logs and temporary files untouched for days.
- **Browsers:** Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi and Dia caches. Bookmarks, passwords and history stay.
- **AI tools:** Ollama and LM Studio models, Hugging Face, PyTorch, Whisper, Cursor, Windsurf, Claude and ChatGPT caches, old Claude Code conversations and Codex sessions.
- **Removed apps:** folders in `~/Library` from apps that are no longer installed.
- **Developer:** stale git worktrees, `node_modules` idle for 60+ days, Xcode DerivedData and npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo and Go caches.
- **Old files:** forgotten `.dmg` and `.pkg` installers in Downloads and big files untouched for months.

### Tools

- **Uninstall apps:** lists installed apps with their size and the files each keeps in `~/Library`. The app goes to the Trash first, and its files follow only if the app was moved. Open apps can't be uninstalled.
- **Large files:** finds files from 100 MB up to 5 GB in your home folder, with type and age, so you pick what goes.

### How it keeps you safe

- Everything goes to the **Trash**, so Finder's "Put Back" works.
- Nothing goes without your choice. Only caches that apps recreate on their own come pre-checked.
- The **Never delete** list starts with Documents, Desktop, Pictures, Movies, Music, iCloud Drive, Mail, Messages, keychains and iPhone backups. Add folders, files or name patterns like `*.fcpbundle`.
- Skips anything changed in the last 7 days (adjustable), worktrees with uncommitted git changes and caches of apps that are open.
- Before moving anything, AllClean checks every item again. It refuses anything outside the places it cleans, your main home folders and anything on **Never delete**. SSH and GPG keys, keychains, Mail, Messages and iCloud never go, even if you remove them from the list.

### Menu bar, notch and Dock

The menu bar icon shows the total and has a button to clean only the safe caches, with a confirmation. On Macs with a notch, the total sits next to the notch and the same shortcuts open when you hover. The Dock icon shows the total found. Turn each one on or off in **Settings › General**.

### Install

1. From the [Releases page](https://github.com/muchhugo/AllClean/releases/latest), download the DMG for your Mac: `AllClean-x.y.z-apple-silicon.dmg` for M1 or newer, `AllClean-x.y.z-intel.dmg` for Intel. The Apple menu › **About This Mac** shows your chip.
2. Double-click the DMG and drag **AllClean** into **Applications** in the window that opens.
3. The first time, macOS can't verify the developer, because the app isn't signed with a paid Apple account. Try to open it once, then go to **System Settings › Privacy & Security** and click **Open Anyway**.
4. AllClean opens without scanning. The scan starts when you click **Scan this Mac**, and you can cancel it any time.
5. To find everything (Safari's cache and removed apps' folders), give AllClean **Full Disk Access** in **Privacy & Security**.

Runs on macOS 14 or later, on Apple silicon and Intel Macs.

### Updates

AllClean looks at this repository's [Releases](https://github.com/muchhugo/AllClean/releases) and tells you when a new version is out. It doesn't download or install anything: the button opens the release page. Turn it off in **Settings › Updates**. Each release has a `SHA256SUMS.txt`, so you can check the download with `shasum -a 256 AllClean-x.y.z-apple-silicon.dmg` (or `-intel.dmg`).

### Contributing

Found a bug or have an idea? [Open an issue](https://github.com/muchhugo/AllClean/issues/new/choose). Want to send code? The [contributing guide](CONTRIBUTING.md) explains how the project is built and how to open a pull request.

### License

[MIT](LICENSE). Made by [Hugo Masuk](https://github.com/muchhugo).
