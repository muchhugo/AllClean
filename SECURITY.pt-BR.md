English: [SECURITY.md](SECURITY.md)

# Segurança

O AllClean move arquivos para a Lixeira, então uma falha que faça ele mexer em algo fora dos lugares que limpa é levada a sério.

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
