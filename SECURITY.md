# Segurança

O AllClean move arquivos para a Lixeira, então uma falha que faça ele mexer em algo fora dos lugares que limpa é levada a sério. [English below](#english).

## Versões com correções

Só a versão mais nova recebe correções. Atualize pelo [último release](https://github.com/muchhugo/AllClean/releases/latest).

## Como avisar

Não conte os detalhes numa issue pública. Abra uma [issue](https://github.com/muchhugo/AllClean/issues/new) dizendo só que achou uma falha de segurança e em qual sistema (macOS, Windows ou Linux), e a gente combina um jeito particular de conversar.

Ajuda muito saber:

- a versão do AllClean e do sistema;
- o que acontece e o que deveria acontecer;
- os passos para repetir, de preferência com pastas de teste, não arquivos reais seus.

## O que conta como falha

- O AllClean mover algo que a trava (`engine/src/guard.rs`) deveria recusar, como chaves SSH ou GPG, senhas salvas, e-mail, pastas sincronizadas ou o que está em **Nunca apagar**.
- Um caminho montado (link simbólico, junção do Windows, nome estranho) que faça um item sair de dentro dos lugares que o AllClean limpa.
- O app baixar ou rodar algo sozinho. Ele só lê o número da versão nova no GitHub.
- Um instalador que peça mais permissão do que precisa.

<h2 id="english">English</h2>

AllClean moves files to the Trash, so anything that makes it touch something outside the places it cleans is taken seriously.

**Supported versions:** only the latest release gets fixes.

**Reporting:** don't post the details in a public issue. [Open an issue](https://github.com/muchhugo/AllClean/issues/new) saying only that you found a security problem and on which system, and we'll agree on a private way to talk. Include the AllClean and system versions, what happens versus what should happen, and steps to reproduce, ideally with test folders rather than your real files.

**In scope:** AllClean moving something the guard (`engine/src/guard.rs`) should refuse, such as SSH or GPG keys, saved passwords, mail, synced folders or anything on **Never delete**; a crafted path (symlink, Windows junction, odd name) that makes an item leave the places AllClean cleans; the app downloading or running anything on its own (it only reads the newest version number from GitHub); an installer asking for more permission than it needs.
