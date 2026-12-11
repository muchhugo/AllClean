# Contribuir com o AllClean

Obrigado por querer ajudar. Este guia explica como o projeto é feito, como compilar e como enviar uma mudança. [English below](#english).

## Issues

- **Problema:** use o modelo [Reportar um problema](https://github.com/muchhugo/AllClean/issues/new?template=bug.md). Conte o que você fez, o que esperava e o que aconteceu, com a versão do AllClean e do macOS.
- **Ideia:** use o modelo [Sugerir uma ideia](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md). Para uma pasta nova que vale limpar, diga o caminho, qual app a cria e se o app recria a pasta sozinho.
- **Falha de segurança:** não conte os detalhes numa issue pública. Abra uma issue dizendo só que achou uma falha, e a gente combina um jeito particular de conversar.

## Como o projeto é feito

- **Motor em Rust** (`engine/`): a busca, a lista de lugares conhecidos, as regras de "nunca apagar", o desinstalador, a busca de arquivos grandes, as worktrees do git e o envio para a Lixeira. Ele não sabe nada de tela e compila no Mac, no Windows e no Linux.
- **Interface em SwiftUI** (`Sources/AllClean`): só as telas, a barra de menus, o notch e o Dock. Ela chama o motor pelas funções C de `engine/include/allclean_engine.h`, trocando JSON.
- **A trava** (`engine/src/guard.rs`): a última conferência antes de qualquer item ir para a Lixeira. Toda mudança que move arquivos passa por ela.

## Compilar

Precisa de um Mac com Xcode 26 (ou Swift 6.2) e Rust (`rustup`).

```bash
./scripts/build-app.sh 0.1.0
open "build/$(uname -m)/AllClean.app"
```

O script compila o motor para Apple silicon e Intel, compila um app para cada chip e monta um DMG para cada um em `build/` (com a janela de arrastar para Aplicativos se o `dmgbuild` estiver instalado: `pip install dmgbuild==1.6.7`).

Para testar só o motor, em qualquer sistema (ele só lê, não apaga nada):

```bash
cd engine
cargo test
cargo run --bin allclean -- scan --pt
```

## Antes de enviar um pull request

1. Abra uma issue antes, se a mudança for grande, para combinar o caminho.
2. Rode e deixe passando:
   ```bash
   cd engine
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
3. Toda pasta nova que o AllClean limpa precisa de um teste e não pode afrouxar a trava.
4. Use [Conventional Commits](https://www.conventionalcommits.org/), com uma mudança por commit. Exemplo: `feat(engine): adicionar cache do Zed`.
5. Na descrição do pull request, conte o que muda para quem usa o app e como você testou.

O GitHub Actions compila o motor no Mac, no Windows e no Linux e compila o app em todo pull request.

## Versões

Uma versão nova sai quando o número no arquivo `VERSION` muda na `main`. O GitHub Actions compila o app e publica o release com os dois DMGs (Apple silicon e Intel) e o `SHA256SUMS.txt`.

---

<h2 id="english">English</h2>

Thanks for helping.

- **Bugs:** use the [bug template](https://github.com/muchhugo/AllClean/issues/new?template=bug.md) with your AllClean and macOS versions.
- **Ideas:** use the [idea template](https://github.com/muchhugo/AllClean/issues/new?template=ideia.md). For a new folder worth cleaning, include its path, which app creates it and whether the app recreates it.
- **Security issues:** don't post the details in a public issue. Open an issue saying only that you found one, and we'll agree on a private way to talk.

**How it's built:** a Rust engine in `engine/` does the scanning, the "never delete" rules, the uninstaller, the large file finder and moving things to the Trash. A SwiftUI interface in `Sources/AllClean` calls it through the C functions in `engine/include/allclean_engine.h`, exchanging JSON. `engine/src/guard.rs` checks every item one last time before it goes to the Trash.

**Build** (Mac with Xcode 26 or Swift 6.2, and Rust):

```bash
./scripts/build-app.sh 0.1.0
open "build/$(uname -m)/AllClean.app"
```

The script builds one app and one DMG per chip in `build/`. Install `dmgbuild==1.6.7` with pip for the drag-to-Applications window.

**Before a pull request:** open an issue first for big changes, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` in `engine/`, add a test for any new place AllClean cleans, and use [Conventional Commits](https://www.conventionalcommits.org/). Describe what changes for people using the app and how you tested it.

**Releases:** a new version is published when `VERSION` changes on `main`.
