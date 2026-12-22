English: [README.md](README.md)

<p align="center">
  <img src="docs/assets/icon.png" width="128" height="128" alt="Ícone do AllClean">
</p>

<h1 align="center">AllClean</h1>

<p align="center">
  Um limpador simples e de código aberto para Mac, Windows e Linux.<br>
  Ele acha o que dá pra apagar, mostra o tamanho e deixa você escolher. Por padrão, os arquivos selecionados vão para a Lixeira.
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
  <a href="https://github.com/muchhugo/AllClean/issues/new?template=feature_request.md"><b>Sugerir uma ideia</b></a> •
  <a href="CONTRIBUTING.pt-BR.md"><b>Contribuir</b></a>
</p>

---

## Índice

- [Instalar](#instalar)
- [O que ele limpa](#o-que-ele-limpa)
- [Ferramentas](#ferramentas)
- [Como ele protege você](#como-ele-protege-você)
- [Barra de menus, notch e bandeja](#barra-de-menus-notch-e-bandeja)
- [Idiomas](#idiomas)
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

### Primeira vez que abre

O AllClean não é assinado com um Apple Developer ID pago nem com um certificado de assinatura de código do Windows. Os dois custam dinheiro todo ano, e este é um projeto gratuito. Por isso, na primeira vez, o sistema avisa que não conhece o desenvolvedor. O aviso é pela falta do certificado pago, não por algo que acharam no arquivo. Para ter certeza de que o arquivo é o que foi gerado aqui, veja [Conferir o download](#conferir-o-download).

- **macOS:** no macOS 14, clique com o botão direito no **AllClean** em Aplicativos, escolha **Abrir** e depois **Abrir** de novo. No macOS 15 e mais novos, tente abrir uma vez, feche o aviso, vá em **Ajustes do Sistema › Privacidade e Segurança**, role até o fim e clique em **Abrir Mesmo Assim**. O app tem assinatura ad-hoc com o hardened runtime ligado, então o macOS continua protegendo ele contra programas que tentem injetar código.
- **Windows:** se a tela azul do SmartScreen aparecer, clique em **Mais informações** e depois em **Executar assim mesmo**. O SmartScreen avisa de programas que ele ainda não viu muitas vezes.

Isso é feito uma vez para cada versão baixada.

### Conferir o download

Cada release traz um `SHA256SUMS.txt`, uma lista dos arquivos com o checksum SHA-256 de cada um.

1. **Checksum.** Compare o arquivo baixado com a lista:
   - macOS: `grep apple-silicon SHA256SUMS.txt | shasum -a 256 -c` (ou `intel` para Mac com Intel)
   - Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`
   - Windows (PowerShell): `Get-FileHash AllClean-x.y.z-windows-x64-setup.exe` e compare o hash com a linha do `SHA256SUMS.txt`.
2. **Assinatura.** Quando o release tem o `SHA256SUMS.txt.minisig2`, ele é a assinatura do [minisign](https://jedisct1.github.io/minisign/) do `SHA256SUMS.txt`, feita com a chave do projeto. Essa assinatura vale para todos os instaladores, porque o `SHA256SUMS.txt` tem o checksum de cada um: confira a assinatura e depois o checksum (passo 1). Você precisa do minisign 2.0 ou mais novo, porque a chave é pós-quântica (SLH-DSA) e o minisign 0.12 e anteriores não conseguem conferir. Instale com `brew install minisign` ou baixe a versão de Linux ou Windows do site dele (algumas distribuições Linux ainda trazem uma versão antiga) e rode na pasta com os arquivos baixados:

   ```bash
   minisign -Vm SHA256SUMS.txt -P U0xuRHcB/D0JuEc0EpNeroBjD2JZIC4vzWhGtjIOFXylk/YNSHhQGxlU
   ```

   A chave acima é a chave pública do AllClean (ID da chave `B8093DFC0177446E`).
   Tem que aparecer `Signature and comment signature verified`. A forma geral é `minisign -Vm <arquivo> -P <chave>`.
3. **Origem.** Quando o repositório for público, cada arquivo do release também terá uma atestação de build do GitHub, que mostra que ele foi gerado pelo workflow deste repositório. Com o [GitHub CLI](https://cli.github.com):

   ```bash
   gh attestation verify AllClean-x.y.z-linux-amd64.deb --repo muchhugo/AllClean
   ```

## O que ele limpa

Cada sistema tem a sua lista de lugares conhecidos. Os principais:

| Categoria | Mac | Windows | Linux |
|---|---|---|---|
| **Lixo do sistema** | Caches de apps, caches compartilhados, logs, miniaturas do Quick Look e temporários parados há um dia | Pastas Temp (a sua e a do Windows), caches de miniaturas e de internet, caches de shader (DirectX, NVIDIA, AMD, Intel), relatórios de erro e caches de apps Electron, Steam e Spotify. Para revisar: Prefetch, downloads do Windows Update, despejos de memória e logs de atualização | Tudo do `~/.cache`, seus arquivos no `/tmp` parados há um dia, miniaturas, caches de shader (Mesa, NVIDIA) e caches de apps Electron e Steam. Para revisar: `/var/tmp`, pacotes do APT, DNF e pacman e relatórios de falhas |
| **Navegadores** | Chrome, Safari, Arc, Firefox, Brave, Edge, Opera, Vivaldi e Dia, em todos os perfis | Chrome, Edge, Brave, Opera, Vivaldi e Firefox, em todos os perfis | Chrome, Chromium, Firefox, Brave, Edge, Opera e Vivaldi, em todos os perfis |
| **Ferramentas de IA** | Ollama, LM Studio, Hugging Face, PyTorch, Whisper, Cursor, Windsurf, Claude, ChatGPT, Claude Code e Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code e Codex | Ollama, LM Studio, Hugging Face, PyTorch, Cursor, Claude Code e Codex |
| **Possíveis sobras de apps removidos** | Pastas em `~/Library` | Pastas em AppData; resultados compartilhados em ProgramData são só para consulta | Pastas em `~/.config`, `~/.cache` e `~/.local/share` |
| **Desenvolvimento** | Worktrees do git, `node_modules` parados, DerivedData do Xcode e caches de npm, Yarn, pnpm, Bun, pip, uv, Homebrew, CocoaPods, Gradle, Cargo e Go | Worktrees do git, `node_modules` parados e caches de VS Code, npm, Yarn, pnpm, Bun, pip, uv, NuGet, Maven, Gradle, Cargo, Go, Electron e Playwright | Worktrees do git, `node_modules` parados e caches de VS Code, JetBrains, npm, Yarn, pnpm, Bun, node-gyp, pip, uv, Maven, Gradle, Cargo, Go, Electron e Playwright |
| **Arquivos antigos** | `.dmg` e `.pkg` esquecidos em Downloads | `.exe`, `.msi` e `.iso` esquecidos em Downloads | `.deb`, `.rpm`, `.AppImage` e `.iso` esquecidos em Downloads |

Os lugares para revisar (como o Prefetch do Windows, que deixa os apps mais lentos para abrir por alguns dias) dizem o porquê na lista, nunca vêm marcados e nunca entram na limpeza de um clique. Lugares que só um administrador pode mexer aparecem com um cadeado. No Windows e no Linux os do sistema (downloads do Windows Update, o Temp do próprio Windows, despejos de memória, o journal, caches de pacotes) também podem ser marcados: a limpeza pede a senha de administrador uma vez e apaga esses para sempre. Das pastas temporárias só sai o que ninguém mexeu há um dia, e arquivos em uso ficam.

Revise as pastas antes de remover sobras. A identificação não é exata, e essas pastas podem conter configurações e outros dados de apps.

Favoritos, senhas e histórico dos navegadores ficam. Worktrees com mudanças não salvas e `node_modules` usados nos últimos 60 dias também.

**Privacidade** é uma categoria a mais, desligada até você ligar **Mostrar limpeza de privacidade** nos Ajustes. Ela lista, por perfil de navegador, o histórico e os cookies do Chrome, Edge, Brave, Vivaldi, Opera, Chromium e Arc (Mac), os cookies e o cache do Firefox, o histórico do Safari (no Mac, com Acesso Total ao Disco) e as listas de itens recentes do sistema. Nada nela vem marcado, os itens de um navegador aberto não podem ser escolhidos, e limpar os cookies tira você de todos os sites naquele navegador, o que a pergunta antes de limpar diz pelo nome. Senhas salvas, favoritos, extensões e preenchimento automático nunca saem. O Firefox guarda o histórico no mesmo arquivo dos favoritos, então só o próprio Firefox pode apagá-lo.

## Ferramentas

| Ferramenta | macOS | Windows | Linux |
|---|---|---|---|
| Análise rápida, completa ou personalizada | Sim | Sim | Sim |
| Arquivos grandes, mapa de disco e duplicados | Sim | Sim | Sim |
| Consulta à Lixeira e itens de inicialização | Sim | Sim | Sim |
| Branches e worktrees do Git | Sim | Sim | Sim |
| Desinstalar apps e revisar os arquivos associados | Sim | Sim | Sim |

- **Análise:** a rápida procura caches e lixo. A completa (padrão) também procura arquivos grandes, duplicados e branches antigas do Git. Na personalizada, você escolhe quais buscas extras fazer. No macOS, há também sugestões de apps para revisar. Os resultados extras ficam de fora da limpeza de caches em um clique.
- **Arquivos grandes:** escolha o tamanho mínimo, de 100 MB a 5 GB, o local e os filtros de idade e tipo. Arquivos acima de 5 GB também podem aparecer.
- **Desinstalar apps (só no Mac):** veja o tamanho de um app instalado e as pastas associadas, inclusive algumas fora de `~/Library`. Arquivos encontrados apenas pelo nome começam desmarcados, e dados compartilhados não são oferecidos. O AllClean remove o app primeiro e só processa os arquivos selecionados se essa etapa der certo. Itens que o app deixou fora da sua pasta, como serviços do sistema, ferramentas auxiliares e recibos de instalação, aparecem à parte e começam desmarcados: para removê-los o macOS pede a senha de administrador uma vez, e eles são apagados para sempre. Feche o app antes de desinstalar.
- **Desinstalar apps (Windows e Linux):** o AllClean abre o desinstalador do próprio app (no Windows, o mesmo que aparece nas Configurações; no Linux, `flatpak uninstall` ou `snap remove`) e espera ele terminar. Depois oferece o que ficou para trás: a pasta de instalação, pastas com exatamente o nome do app em AppData, ProgramData, `~/.config`, `~/.local/share` e `~/.cache`, e os atalhos do menu Iniciar. AppImages saem como qualquer item limpo. Apps do gerenciador de pacotes da distribuição nunca são removidos pelo AllClean: ele mostra o comando exato do `apt`, `dnf`, `zypper` ou `pacman` para rodar no terminal. Sobras achadas só pelo nome começam desmarcadas, pastas que outro app instalado poderia usar nunca são oferecidas, e pastas de todos os usuários só aparecem para consulta. O Registro não é mexido.

## Como ele protege você

- Por padrão, a limpeza move arquivos para a **Lixeira** do sistema. Dá para restaurá-los enquanto estiverem lá. Mover arquivos para a Lixeira, por si só, não libera espaço no disco.
- Se você ativar a exclusão permanente em **Ajustes**, os arquivos selecionados não passam pela Lixeira depois da confirmação. **Esvaziar a Lixeira** também remove arquivos permanentemente. Não dá para desfazer essas ações pela Lixeira.
- Nada sai sem você escolher. Só os caches que os apps recriam sozinhos vêm marcados.
- A lista **Nunca apagar** já vem com Documentos, Mesa, Imagens, Vídeos e Música, mais o que é de cada sistema: iCloud Drive, Mail, Mensagens e chaves no Mac; OneDrive e senhas salvas no Windows; chaveiros e o `pass` no Linux. Você pode adicionar pastas, arquivos ou padrões de nome como `*.fcpbundle`. O padrão também protege o que estiver dentro de uma pasta: ela nunca é apagada inteira. Um padrão com `/` vale para o caminho todo: `~/` é a sua pasta pessoal, e `arte/*.psd` vale em qualquer pasta chamada `arte`.
- Pula o que mudou nos últimos 7 dias (dá pra ajustar), worktrees com mudanças não salvas no git e caches de apps abertos.
- Antes de mover, o AllClean confere cada item de novo. Ele recusa o que estiver fora dos lugares que limpa, as pastas principais da sua pasta pessoal e o que estiver em **Nunca apagar**. Chaves SSH e GPG, senhas salvas, e-mail, perfis de navegador e pastas sincronizadas (iCloud, OneDrive) nunca saem, mesmo se você tirar da lista.

## Barra de menus, notch e bandeja

- **Mac:** o ícone na barra de menus mostra o total e tem um botão para limpar só os caches seguros, com confirmação. Em Macs com notch, o total aparece ao lado do notch e os mesmos atalhos abrem quando você passa o mouse. O ícone do Dock mostra o total encontrado.
- **Windows e Linux:** um ícone na bandeja do sistema abre o AllClean e mostra o total. Com ele ligado, fechar a janela deixa o app rodando na bandeja.

Dá pra ligar ou desligar cada um em **Ajustes › Geral**.

## Idiomas

O AllClean fala inglês, espanhol e português. Ele segue o idioma do sistema, e dá pra escolher outro em **Ajustes**.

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
- Tem uma ideia, ou conhece uma pasta que vale limpar em qualquer sistema? [Sugira aqui](https://github.com/muchhugo/AllClean/issues/new?template=feature_request.md).
- Quer mandar código? O [guia de contribuição](CONTRIBUTING.pt-BR.md) explica como o projeto é feito, como compilar cada versão e como enviar um pull request.
- Achou uma falha de segurança? Veja a [política de segurança](SECURITY.pt-BR.md).

## Licença

[MIT](LICENSE). Feito por [Hugo Masuk](https://github.com/muchhugo). A versão de Windows e Linux usa o [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), da Zed Industries, sob a licença Apache 2.0 (veja [`desktop/NOTICE`](desktop/NOTICE)).
