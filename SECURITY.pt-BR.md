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

## Proteções

O que protege você, em palavras simples, e onde isso fica.

### O app nunca roda o que encontra

- **Sem links, tipos de arquivo ou esquemas de URL.** Nenhum dos apps registra esquema de URL próprio, tipo de arquivo, deep link ou tipo MIME (Info.plist no Mac, o arquivo `.desktop` no Linux, as entradas de registro do instalador no Windows). Nenhuma página da web ou arquivo consegue abrir o AllClean ou entregar dados para ele.
- **O git roda do jeito mais seguro que o git permite** (`engine/src/git.rs`). O AllClean pergunta coisas ao git sobre os repositórios que acha, e um repositório no seu disco pode ter vindo de qualquer lugar, como um arquivo compactado baixado. Todo comando do git roda com o poder do próprio repositório de abrir programas desligado: hooks, `core.fsmonitor`, filtros clean/smudge/process, conferência de assinatura no `git log`, coleta de lixo e todo transporte de rede (então nada de lazy fetch, comando ssh ou credential helper). A conferência do próprio git sobre quem é dono do repositório continua ligada. As variáveis `GIT_*` com que o AllClean foi aberto são descartadas, e o git nunca sobe para a pasta de cima quando a pasta que recebeu deixou de ser um repositório. Uma worktree com submódulos conta como alterada e fica onde está, porque conferir ela rodaria o git de novo sob a config de cada submódulo. Os nomes de branch são conferidos antes de chegar ao git, e o `--` impede que sejam lidos como opções.
- **Os outros programas são chamados pelo caminho completo, sem shell:** `/bin/launchctl` (itens de inicialização no Mac, com o rótulo do item conferido antes), `/usr/bin/sample` e `/usr/sbin/screencapture` (só nos testes automáticos do build no Mac). O git só é procurado em pastas absolutas do `PATH` (no Mac, só nos lugares de costume do Homebrew e do Xcode). No Linux, o `fc-match` e o `gsettings` são procurados pelo `PATH` para ler a fonte e as animações do desktop.
- **O motor não derruba o app com entrada ruim.** Toda função do motor que recebe dados dos apps passa por uma trava que transforma um panic em mensagem de erro, e lê a entrada como JSON com o limite de profundidade do `serde_json`.

### Limpar como administrador (Windows e Linux)

Alguns lugares do sistema só um administrador pode limpar: no Windows, `Temp`, `Prefetch`, os downloads do Windows Update, o cache de otimização de entrega, os logs do CBS e os despejos de memória dentro da pasta do Windows; no Linux, o journal, `/var/tmp` e os caches de pacotes do APT, do DNF e do pacman. Quando você marca um deles, o AllClean pede a senha de administrador uma vez por limpeza (o aviso do UAC no Windows, o `pkexec` no Linux) e roda o próprio programa de novo num modo auxiliar pequeno (`engine/src/elevated/`). Fechar o pedido de senha não limpa nada.

- O app escreve o que quer limpar num arquivo dentro de uma pasta nova que só você abre. O auxiliar só lê um arquivo assim (no Linux ele precisa ser seu, e a pasta fechada para todos os outros), de até 64 KB, num formato exato.
- O auxiliar não confia em nada do arquivo. Cada lugar precisa ser exatamente um de uma lista curta escrita no programa, conferido de novo no disco como administrador: sem `..`, sem link ou junção no lugar ou em qualquer pasta acima dele. No Windows a lista parte da pasta do Windows que o sistema informa, nunca de uma variável de ambiente.
- O que está dentro sai sem seguir links: um link sai como link, e as pastas são removidas por identificadores abertos, então trocar uma por um link no meio da limpeza não leva a remoção para outro lugar. A sua lista **Nunca apagar** continua valendo.
- Os caches de pacotes e o journal são limpos pelas ferramentas do próprio sistema quando existem (`apt-get clean`, `dnf clean packages`, `paccache -rk2`, `journalctl --vacuum-time=7d`), procuradas só em `/usr/bin`, `/usr/sbin`, `/bin` e `/sbin`, do root, com o ambiente vazio. De `/var/tmp` só sai o que ninguém mexeu há 30 dias. Os downloads do Windows Update só saem com o serviço dele parado; o AllClean para e liga de novo, ou deixa a pasta como está se ele não parar.
- O programa que ganha direitos de administrador é o que você roda. Numa instalação só para o seu usuário no Windows, o seu próprio usuário pode mudar esse arquivo, e então qualquer coisa que já rode como você também; instalar para todos os usuários deixa ele onde só administradores mudam. Num AppImage o auxiliar não consegue abrir (o root não lê os arquivos dele), então nada é limpo e o app avisa.

### Atualizações

- A busca por versão nova lê um único endereço HTTPS, `api.github.com/repos/muchhugo/AllClean/releases/latest`, sem seguir redirecionamentos no Windows e no Linux e com limite de 2 MB na resposta.
- Ela nunca baixa nem instala nada. Só oferece um botão que abre a página do release no navegador, e só uma página dentro de `https://github.com/muchhugo/AllClean/releases/` é aberta (nenhum outro host, usuário, porta, `..` ou caractere codificado).
- Rascunhos, pré-releases, tags que não sejam `x.y.z` simples e versões que não sejam mais novas que a sua são ignorados, então a busca não sugere voltar de versão.

### Instaladores e pacotes

- **Windows:** o instalador roda sem direitos de administrador e instala para o seu usuário, em `%LOCALAPPDATA%\Programs\AllClean`. Se você escolher todos os usuários, ele pede direitos de administrador e instala em `Arquivos de Programas`, que só administradores podem alterar. O app que ele oferece abrir no fim roda como você, nunca com os direitos do instalador. Ele não cria serviço, tarefa agendada nem associação de arquivo; "Iniciar com o Windows" é um valor na chave `Run` do seu usuário, removido ao desinstalar. O próprio Inno Setup protege o instalador contra carregar DLLs da pasta Downloads.
- **Linux:** o `.deb` não tem scripts de mantenedor, então instalar não roda nada do AllClean como root (o CI confere isso). Os arquivos são do root, os programas são `755` e o resto `644`, sem nada setuid. O script de início do AppImage só abre o programa: não define `LD_LIBRARY_PATH`, então nenhuma biblioteca é carregada do AppImage ou da pasta de onde você abriu. A biblioteca da bandeja é procurada pelo nome, só nas pastas de bibliotecas do sistema.
- **Mac:** o app tem assinatura ad-hoc com o hardened runtime ligado e sem entitlements. Isso impede outros programas de injetar código no AllClean (por exemplo com `DYLD_INSERT_LIBRARIES` ou um depurador) e pegar emprestado o Acesso Total ao Disco que você deu a ele, e mantém a validação de bibliotecas ligada. O motor vai embutido no executável, e o app não carrega biblioteca de dentro do pacote nem de caminho relativo.

### Conferir o que você baixou

Sem certificados pagos, é assim que dá para saber que um arquivo veio deste repositório:

- O `SHA256SUMS.txt` de cada release lista o checksum SHA-256 de cada arquivo.
- Quando a chave do mantenedor estiver configurada, cada arquivo e o `SHA256SUMS.txt` têm uma assinatura [minisign](https://jedisct1.github.io/minisign/) (`.minisig`), e a chave pública fica no [README](README.pt-BR.md#conferir-o-download). Veja [docs/signing.pt-BR.md](docs/signing.pt-BR.md).
- Quando o repositório for público, cada arquivo também terá uma atestação de build do GitHub, conferida com `gh attestation verify <arquivo> --repo muchhugo/AllClean`.

### O build

- Os releases são gerados só pelo GitHub Actions a partir da `main`. Só o job de release pode escrever no repositório, e todos os outros leem com `persist-credentials: false`.
- As dependências Rust ficam travadas (`--locked`). As ferramentas do AppImage são versões fixas conferidas contra hashes SHA-256 guardados no workflow, o minisign vem do arquivo de pacotes assinado do Ubuntu, e a action de atestação está fixada num commit completo.

### Limites conhecidos

- O app de Windows e Linux acha o `fc-match` e o `gsettings` pelo `PATH`. Quem consegue mudar o seu `PATH` já consegue rodar programas como você, então isso não dá nada a mais, mas um caminho completo seria mais arrumado.
- No Windows, o próprio app não restringe onde o Windows procura as DLLs de sistema que ele usa. A pasta de instalação por usuário só pode ser alterada pelo seu próprio usuário, e a de todos os usuários só por administradores.
- Um comando do git não tem limite de tempo. Um repositório montado para fazer o git esperar para sempre pode travar a análise ou a lista de branches que perguntou sobre ele.
