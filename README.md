# AllClean

Um limpador simples e open source para o Mac. Ele acha o que dá pra apagar, mostra o tamanho e deixa você escolher. Nada é apagado sozinho: o que você marcar vai para a Lixeira.

A simple, open source cleaner for the Mac. It finds what you could delete, shows the size and lets you choose. Nothing is deleted on its own: what you check goes to the Trash. [English below](#english).

---

## Português

### O que ele procura

- **Lixo do sistema:** caches de apps, logs e arquivos temporários parados há dias.
- **Navegadores:** cache do Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi e Dia. Favoritos, senhas e histórico ficam.
- **Ferramentas de IA:** modelos do Ollama e do LM Studio, cache do Hugging Face, PyTorch e Whisper, caches do Cursor, Windsurf, Claude e ChatGPT, conversas antigas do Claude Code e sessões do Codex.
- **Apps removidos:** pastas em `~/Library` de apps que não estão mais instalados.
- **Desenvolvimento:** git worktrees velhas, `node_modules` parados há 60+ dias, DerivedData do Xcode e caches de npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo e Go.
- **Arquivos antigos:** instaladores `.dmg` e `.pkg` esquecidos em Downloads e arquivos grandes parados há meses.

### Como ele protege você

- Tudo vai para a **Lixeira**. Dá pra usar "Pôr de Volta" no Finder.
- A lista **Nunca apagar** já vem com Documentos, Mesa, Fotos, Filmes, Música, iCloud Drive, Mail, Mensagens, chaves e backups do iPhone. Você pode adicionar pastas, arquivos ou padrões de nome como `*.fcpbundle`.
- Pula o que mudou nos últimos 7 dias (dá pra ajustar), worktrees com mudanças não salvas no git e caches de apps abertos.
- Só caches que os apps recriam sozinhos vêm marcados. Modelos de IA e worktrees só vêm marcados quando estão parados há meses.

### Barra de menus e Dock

O ícone na barra de menus mostra o total e tem um botão para limpar só os caches seguros, com confirmação. O ícone do Dock mostra o total encontrado. Os dois podem ser desligados em **Nunca apagar › Aparência**.

### Instalar

1. Baixe o `AllClean-x.y.z.zip` na página de [Releases](../../releases).
2. Abra o zip e arraste o **AllClean** para **Aplicativos**.
3. Na primeira vez, o macOS avisa que não consegue verificar o desenvolvedor, porque o app não é assinado com uma conta paga da Apple. Para liberar:
   - Tente abrir uma vez e feche o aviso.
   - Vá em **Ajustes do Sistema › Privacidade e Segurança**, role até o fim e clique em **Abrir Mesmo Assim**.
   - Ou, no Terminal: `xattr -dr com.apple.quarantine /Applications/AllClean.app`
4. Para achar tudo (cache do Safari e pastas de apps removidos), libere o **Acesso Total ao Disco** em **Privacidade e Segurança**. O app mostra um botão que abre a tela certa.

Funciona no macOS 14 ou mais novo. No macOS 26 usa o visual Liquid Glass.

### Como é feito

- **Motor em Rust** (`engine/`): a busca, a lista de lugares conhecidos, as regras de "nunca apagar", as worktrees do git e o envio para a Lixeira. Ele não sabe nada de tela e já compila no Mac, no Windows e no Linux.
- **Interface em SwiftUI** (`Sources/AllClean`): só as telas, a barra de menus e o Dock. Ela chama o motor pelas funções C de `engine/include/allclean_engine.h`, trocando JSON.

Uma interface para Windows pode usar o mesmo motor. No Windows o motor já conhece os caches dos navegadores, das ferramentas de IA e de desenvolvimento, a pasta temporária e a Lixeira.

Para testar o motor sozinho em qualquer sistema (ele só lê, não apaga nada):

```bash
cd engine
cargo test
cargo run --bin allclean -- scan --pt
```

### Compilar

Precisa do Xcode 26 (ou Swift 6.2) e do Rust (`rustup`) num Mac.

```bash
./scripts/build-app.sh 0.1.0
open build/AllClean.app
```

O script compila o motor para Apple silicon e Intel, junta os dois e depois compila o app.

Para publicar uma versão nova, mude o número no arquivo `VERSION` e envie para a `main`. O GitHub Actions compila e cria o release sozinho.

---

## English

### What it looks for

- **System junk:** app caches, logs and temporary files untouched for days.
- **Browsers:** Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi and Dia caches. Bookmarks, passwords and history stay.
- **AI tools:** Ollama and LM Studio models, Hugging Face, PyTorch and Whisper caches, Cursor, Windsurf, Claude and ChatGPT caches, old Claude Code conversations and Codex sessions.
- **Removed apps:** folders in `~/Library` from apps that are no longer installed.
- **Developer:** stale git worktrees, `node_modules` idle for 60+ days, Xcode DerivedData and npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo and Go caches.
- **Old files:** forgotten `.dmg` and `.pkg` installers in Downloads and big files untouched for months.

### How it keeps you safe

- Everything goes to the **Trash**, so Finder's "Put Back" works.
- The **Never delete** list starts with Documents, Desktop, Pictures, Movies, Music, iCloud Drive, Mail, Messages, keychains and iPhone backups. Add folders, files or name patterns like `*.fcpbundle`.
- Skips anything changed in the last 7 days (adjustable), worktrees with uncommitted git changes and caches of apps that are open.
- Only caches that apps recreate on their own come pre-checked. AI models and worktrees are pre-checked only when unused for months.

### Install

1. Download `AllClean-x.y.z.zip` from [Releases](../../releases).
2. Unzip it and drag **AllClean** into **Applications**.
3. The first time, macOS can't verify the developer, because the app isn't signed with a paid Apple account. To open it, try once, then go to **System Settings › Privacy & Security** and click **Open Anyway**. Or run `xattr -dr com.apple.quarantine /Applications/AllClean.app`.
4. To find everything (Safari's cache and removed apps' folders), give AllClean **Full Disk Access** in **Privacy & Security**.

Runs on macOS 14 or later. On macOS 26 it uses Liquid Glass.

### How it's built

- **Rust engine** (`engine/`): the scan, the list of known places, the "never delete" rules, git worktrees and moving things to the Trash. It knows nothing about screens and already compiles on macOS, Windows and Linux.
- **SwiftUI interface** (`Sources/AllClean`): only the windows, the menu bar and the Dock. It calls the engine through the C functions in `engine/include/allclean_engine.h`, exchanging JSON.

A Windows interface can reuse the same engine. On Windows the engine already knows browser, AI tool and developer caches, the temp folder and the Recycle Bin.

To try the engine on its own on any system (it only reads, it never deletes):

```bash
cd engine
cargo test
cargo run --bin allclean -- scan
```

### Build

Needs Xcode 26 (or Swift 6.2) and Rust (`rustup`) on a Mac.

```bash
./scripts/build-app.sh 0.1.0
open build/AllClean.app
```

The script builds the engine for Apple silicon and Intel, merges both and then builds the app.

To publish a new version, bump the number in `VERSION` and push to `main`. GitHub Actions builds it and creates the release.

## License

MIT
