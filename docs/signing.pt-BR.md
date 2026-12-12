English: [signing.md](signing.md)

# Assinar os releases com minisign

O AllClean não tem certificado pago da Apple nem do Windows. No lugar, cada release pode
trazer assinaturas do [minisign](https://jedisct1.github.io/minisign/): um par de chaves
gratuito que só o mantenedor tem, para qualquer pessoa conferir que um arquivo veio do
projeto e não foi alterado.

O job de release em `.github/workflows/build.yml` assina o `SHA256SUMS.txt` e cada
instalador quando o repositório tem o segredo `MINISIGN_SECRET_KEY`. Sem ele, o job publica
o release sem assinatura e deixa um aviso na execução.

## Configuração (uma vez só, no Mac)

1. Instale o minisign:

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

   A segunda linha (começa com `RW`) é a chave pública. No `README.md` e no
   `README.pt-BR.md`, troque `RWQ_TODO_PUBLIC_KEY` por ela e apague o comentário
   `TODO(Hugo)` ao lado. A chave pública não é segredo.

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

Não precisa fazer nada. O job grava a chave num arquivo temporário privado, assina,
confere cada assinatura com a chave pública correspondente, mostra essa chave pública no
log e apaga o arquivo. Se a chave pública do `README.md` não for a que assinou, a execução
mostra um aviso: corrija o README antes que alguém tente conferir os arquivos.

Para conferir um release publicado, numa pasta com todos os arquivos dele:

```bash
minisign -Vm SHA256SUMS.txt -p ~/.minisign/allclean.pub
shasum -a 256 -c SHA256SUMS.txt
```

## Se a chave vazar ou se perder

Crie um par novo (passo 2), atualize os dois READMEs e os dois segredos, e diga nas notas
do próximo release que a chave mudou e por quê. Os releases antigos continuam assinados com
a chave antiga.
