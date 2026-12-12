AllClean now runs on Mac, Windows and Linux, with the same engine and the same look.

New in 0.1.0:
- Choose what cleaning does: move to the Trash (the default) or delete for good. Deleting for good asks first, and Never delete still applies.
- Disk map: see which folders take the most space, zoom in and clean from there.
- Duplicate files: find copies with the same contents and pick which ones go. The original is never picked for you.
- Select only the copies in each duplicate group, with the rule for which file stays shown on screen.
- One scan for everything on the Mac: large files, duplicates, apps worth removing and old git branches show up under Cleanup, with their size, next to the caches. Each one opens its page with the results already there, and none of it goes into the one-click clean.
- Quick, full or custom scan on the Mac. The quick one takes seconds; the full one, the default, shows the same first results just as fast and fills in the rest after. Scan and ⌘R repeat the last one you picked.
- The AllClean icon and name at the top of the Mac sidebar.
- Uninstall suggestions on the Mac: apps you haven't opened in over 6 months or that keep more than 1 GB of cache, each with its reason. Nothing is picked for you.
- The Mac uninstaller finds more of what an app keeps, like Revo Uninstaller: folders named like the app (the Minecraft Launcher's game folder, for one), group containers, launch agents and folders like `~/.minecraft`. What it finds only by the name starts unticked, and nothing two apps could share is offered.
- Click anywhere on a row to tick it.
- Large files, redone: choose the disk, how long a file went unused and its kind.
- Pick another disk for large files, the disk map and duplicates.
- Trash bins: see and empty the Trash of each disk.
- Login items: see what opens with the computer and turn items off or back on.
- Old git branches and worktrees for people who code with AI: only merged branches can be deleted, and the current branch and unsaved work are never touched.
- Leftovers of removed apps on Windows and Linux too.
- A short tour the first time AllClean opens, and an entrance animation.
- Open AllClean when the computer starts, on Mac, Windows and Linux. The Windows installer also asks about the Start menu and starting with Windows.
- Settings sit at the bottom of the sidebar on every system, and the list no longer scrolls under them.
- Version, author, copyright and license in the app's details on every system.
- Safer git: AllClean never runs a repository's hooks, filters or other commands while it looks at your projects.
- Windows and Linux version, with the Mac's screens and a system tray icon.
- Known places for each system: browsers, AI tools, developer caches, shader caches and forgotten installers in Downloads.
- App uninstaller on the Mac that also takes the files an app leaves in `~/Library`.
- Large file finder for your home folder.
- In English, Spanish and Portuguese. It follows your system, and you can pick one in Settings.
- A new home screen with a scan animation, a chart by kind and cards for each one.
- The total on the home screen also counts large files, duplicates and, on the Mac, apps worth removing, with the cleanup and what needs a look shown apart. None of that joins the one-click clean.
- Click an app to open its own screen, like on a phone: clear just its cache, clear its data or uninstall it.
- A broom sweeps while AllClean scans and while it cleans.
- Hover the chart to see what each part is, how much it takes and how many items it has.
- App caches show the app's own icon, on Mac, Windows and Linux.
- More places: caches of Electron apps and of App Store apps, and old Mail attachments.
- Many more caches and temp files on every system, like CCleaner and BleachBit. Windows: your Temp folder and Windows' own, thumbnail cache, error reports, more shader caches and every browser profile; Prefetch, Windows Update downloads and crash dumps to review. Mac: shared caches, Quick Look thumbnails and the temp folder. Linux: everything in `~/.cache`, your old files in `/tmp`, and `/var/tmp` and APT, DNF and pacman packages to review.
- Temp folders lose only what nothing touched for a day. Files in use or locked are skipped without an error, and the space shown is what cleaning really frees.
- Places worth a look say why on the list and are never pre-checked or part of the one-click clean. Places that need an administrator show a lock on Windows and Linux.
- Notifications when a scan, a search or a cleanup ends while AllClean is in the background.
- Settings and Never delete in the sidebar, and the light or dark theme applied everywhere.
- Tabbed Settings and an About screen.
- Total and shortcuts next to the notch, on Macs that have one.
- A heads-up when a new version is out, with a link to this page. Nothing downloads on its own.
- The logo's colors and brush, in the app and the installers.
- The app opens without scanning. The scan starts with **Scan** and can be cancelled.
- Fixed the freeze and the crash on first open on the Mac.
- The engine checks every item before moving it to the Trash and refuses anything outside the places AllClean cleans.

Which one to download:
- Mac with M1 or newer: `AllClean-*-apple-silicon.dmg`. Intel Mac: `AllClean-*-intel.dmg`. Double-click it and drag AllClean into Applications. The first time, macOS can't verify the developer: try to open it once, then go to System Settings › Privacy & Security and click Open Anyway.
- Windows 10 or 11: `AllClean-*-windows-x64-setup.exe`. If SmartScreen shows up, click More info › Run anyway.
- Ubuntu, Debian and similar: `AllClean-*-linux-amd64.deb`, with `sudo apt install ./AllClean-*-linux-amd64.deb`.
- Other distributions: `AllClean-*-x86_64.AppImage`. Make it executable and run it.

To check the download, compare with `SHA256SUMS.txt` (`shasum -a 256` on Mac, `Get-FileHash` on Windows, `sha256sum` on Linux). `SHA256SUMS.txt.minisig2` is its minisign signature: check it with minisign 2.0 or newer and the public key in the README.

---

**Português**

Agora o AllClean roda no Mac, no Windows e no Linux, com o mesmo motor e o mesmo visual.

Novidades da 0.1.0:
- Escolha o que a limpeza faz: mandar para a Lixeira (o padrão) ou apagar para sempre. Apagar para sempre pede confirmação, e o Nunca apagar continua valendo.
- Mapa do disco: veja quais pastas ocupam mais, entre nelas e limpe dali.
- Arquivos duplicados: ache cópias com o mesmo conteúdo e escolha quais saem. O original nunca vem marcado.
- Selecionar só as cópias em cada grupo de duplicados, com a regra de qual arquivo fica escrita na tela.
- Uma análise só para tudo no Mac: arquivos grandes, duplicados, apps que valem remover e branches antigas do git aparecem em Limpeza, com o tamanho, junto dos caches. Cada um abre a sua página já com o resultado, e nada disso entra na limpeza de um clique.
- Análise rápida, completa ou personalizada no Mac. A rápida leva segundos; a completa, que é o padrão, mostra os primeiros resultados tão rápido quanto e completa o resto depois. Analisar e ⌘R repetem a última que você escolheu.
- O ícone e o nome do AllClean no topo da barra lateral do Mac.
- Sugestões no desinstalador do Mac: apps que você não abre há mais de 6 meses ou que guardam mais de 1 GB de cache, cada um com o motivo. Nada vem marcado.
- O desinstalador do Mac acha mais do que o app guarda, como o Revo Uninstaller: pastas com o nome do app (a pasta do jogo do Minecraft Launcher, por exemplo), group containers, launch agents e pastas como `~/.minecraft`. O que ele acha só pelo nome vem desmarcado, e nada que dois apps possam dividir é oferecido.
- Clique em qualquer parte da linha para marcar o item.
- Arquivos grandes refeito: escolha o disco, há quanto tempo o arquivo está sem uso e o tipo.
- Outro disco em arquivos grandes, no mapa do disco e nos duplicados.
- Lixeiras: veja e esvazie a Lixeira de cada disco.
- Itens de login: veja o que abre junto com o computador e desligue ou ligue de novo.
- Branches e worktrees antigos do git, para quem programa com IA: só branches já mescladas podem ser apagadas, e a branch atual e o trabalho não salvo nunca são tocados.
- Restos de apps removidos também no Windows e no Linux.
- Um tour curto na primeira vez que o AllClean abre, e uma animação de entrada.
- Abrir o AllClean quando o computador liga, no Mac, no Windows e no Linux. O instalador do Windows também pergunta sobre o menu Iniciar e iniciar com o Windows.
- Ajustes no rodapé da barra lateral em todos os sistemas, sem a lista passar por baixo deles.
- Versão, autor, copyright e licença nos detalhes do app em todos os sistemas.
- Git mais seguro: o AllClean nunca roda hooks, filtros ou outros comandos de um repositório enquanto olha seus projetos.
- Versão para Windows e Linux, com as mesmas telas do Mac e um ícone na bandeja do sistema.
- Lugares conhecidos de cada sistema: navegadores, ferramentas de IA, caches de desenvolvimento, caches de shader e instaladores esquecidos em Downloads.
- Desinstalador de apps no Mac, que leva junto os arquivos que o app deixa em `~/Library`.
- Busca de arquivos grandes na sua pasta pessoal.
- Em inglês, espanhol e português. Segue o idioma do sistema, e dá para escolher nos Ajustes.
- Tela inicial nova, com animação de análise, gráfico por tipo e um cartão para cada um.
- O total da tela inicial também conta arquivos grandes, duplicados e, no Mac, apps que valem remover, com a limpeza e o que precisa de uma olhada mostrados à parte. Nada disso entra na limpeza de um clique.
- Clique num app para abrir a tela dele, como no celular: limpe só o cache, apague os dados ou desinstale.
- Uma vassourinha varre enquanto o AllClean analisa e enquanto limpa.
- Passe o mouse no gráfico para ver o que é cada parte, quanto ocupa e quantos itens tem.
- Os caches de apps aparecem com o ícone do próprio app, no Mac, no Windows e no Linux.
- Mais lugares: caches de apps Electron e de apps da App Store, e anexos antigos do Mail.
- Muito mais caches e temporários em todos os sistemas, como no CCleaner e no BleachBit. Windows: a sua pasta Temp e a do Windows, cache de miniaturas, relatórios de erro, mais caches de shader e todos os perfis dos navegadores; Prefetch, downloads do Windows Update e despejos de memória para revisar. Mac: caches compartilhados, miniaturas do Quick Look e a pasta temporária. Linux: tudo do `~/.cache`, seus arquivos antigos no `/tmp`, e `/var/tmp` e pacotes do APT, DNF e pacman para revisar.
- Das pastas temporárias só sai o que ninguém mexeu há um dia. Arquivos em uso ou travados ficam, sem erro, e o espaço mostrado é o que a limpeza libera de verdade.
- Lugares para revisar dizem o porquê na lista e nunca vêm marcados nem entram na limpeza de um clique. Lugares que pedem administrador aparecem com um cadeado no Windows e no Linux.
- Avisos quando a análise, a busca ou a limpeza terminam com o AllClean em segundo plano.
- Ajustes e Nunca apagar na barra lateral, e tema claro ou escuro aplicado em tudo.
- Ajustes com abas, tela Sobre e total ao lado do notch.
- Aviso quando sai uma versão nova. Nada é baixado sozinho.
- O app abre sem analisar nada. A análise começa no botão **Analisar** e pode ser cancelada.
- Corrigido o travamento e o crash ao abrir no Mac.
- O motor confere cada item antes de mover para a Lixeira.

Qual baixar: `apple-silicon.dmg` para Mac com M1 ou mais novo, `intel.dmg` para Mac com Intel, `windows-x64-setup.exe` para Windows 10 ou 11, `.deb` para Ubuntu e Debian e `.AppImage` para outras distribuições. No Mac, se aparecer o aviso de desenvolvedor, vá em Ajustes do Sistema › Privacidade e Segurança › Abrir Mesmo Assim. No Windows, se o SmartScreen aparecer, clique em Mais informações › Executar assim mesmo. Para conferir o download, compare com o `SHA256SUMS.txt`; o `SHA256SUMS.txt.minisig2` é a assinatura dele: confira com o minisign 2.0 ou mais novo e a chave pública do README.
