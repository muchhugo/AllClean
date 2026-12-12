English: [signing.md](signing.md)

# Assinar os releases com minisign

O AllClean não tem certificado pago da Apple nem do Windows. No lugar, cada release pode
trazer assinaturas do [minisign](https://jedisct1.github.io/minisign/): um par de chaves
gratuito que só o mantenedor tem, para qualquer pessoa conferir que um arquivo veio do
projeto e não foi alterado.

O job de release em `.github/workflows/build.yml` assina o `SHA256SUMS.txt` com o
`scripts/sign-release.sh`. Ele tem o checksum de cada instalador, então essa assinatura
vale para todos. Isso acontece quando o repositório tem o segredo
`MINISIGN_SECRET_KEY`. Sem ele, o job publica o release sem assinatura e deixa um aviso na
execução. O job `signing` também assina um arquivo de teste a cada push na main e em cada
execução manual, para um segredo errado ou faltando aparecer antes de um release precisar.

A chave do projeto é do minisign 2 (SLH-DSA, pós-quântica). A chave pública começa com
`U0` e as assinaturas são arquivos `.minisig2`. Para conferir precisa do minisign 2.0 ou
mais novo; o 0.12 e anteriores não conseguem. O CI baixa o minisign 2.0.1 do release dele
no GitHub e confere o arquivo com um SHA-256 escrito no script.

## Configuração (uma vez só, no Mac)

1. Instale o minisign 2.0 ou mais novo (`minisign -v` mostra a versão):

   ```bash
   brew install minisign
   ```

2. Crie o par de chaves. Ele pede uma senha: escolha uma longa e guarde no seu
   gerenciador de senhas.

   ```bash
   mkdir -p ~/.minisign && chmod 700 ~/.minisign
   minisign -G -p ~/.minisign/allclean.pub -s ~/.minisign/allclean.key
   ```

   O `allclean.key` é a chave secreta. Nunca faça commit dela, nunca cole numa issue ou
   num chat, e guarde um backup num lugar seguro (um disco criptografado ou o gerenciador
   de senhas). Se ela se perder, não dá mais para assinar com a mesma chave.

3. Coloque a chave pública nos READMEs. Mostre ela com:

   ```bash
   cat ~/.minisign/allclean.pub
   ```

   A segunda linha (começa com `U0`) é a chave pública. Coloque ela depois do `-P` no
   comando de conferir do `README.md` e do `README.pt-BR.md`. A chave pública não é segredo.
   O script de assinatura lê ela do `README.md` e para se a chave secreta não bater.

4. Adicione os segredos no GitHub, em **Settings › Secrets and variables › Actions ›
   New repository secret** do repositório:

   - `MINISIGN_SECRET_KEY`: todo o conteúdo do `~/.minisign/allclean.key`, as duas linhas.
     `pbcopy < ~/.minisign/allclean.key` copia ele.
   - `MINISIGN_PASSWORD`: a senha do passo 2.

   Ou, com o GitHub CLI, de dentro da pasta do repositório:

   ```bash
   gh secret set MINISIGN_SECRET_KEY < ~/.minisign/allclean.key
   gh secret set MINISIGN_PASSWORD
   ```

   O segundo comando pede a senha, então ela não fica no histórico do terminal.

## A cada release

Não precisa fazer nada. O job grava a chave num arquivo temporário privado, confere se ela
bate com a chave pública do `README.md`, assina, confere cada assinatura com essa chave
pública e apaga o arquivo. Se as chaves não baterem, o job para antes de publicar qualquer
coisa.

Para conferir um release publicado, numa pasta com todos os arquivos dele:

```bash
minisign -Vm SHA256SUMS.txt -p ~/.minisign/allclean.pub
shasum -a 256 -c SHA256SUMS.txt
```

## Se a chave vazar ou se perder

Crie um par novo (passo 2), atualize os dois READMEs e os dois segredos, e diga nas notas
do próximo release que a chave mudou e por quê. Os releases antigos continuam assinados com
a chave antiga.
