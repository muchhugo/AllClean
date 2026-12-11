**PT-BR**

Agora o AllClean roda no Mac, no Windows e no Linux, com o mesmo motor e o mesmo visual.

Novidades da 0.1.0:
- Versão para Windows e Linux, com as mesmas telas do Mac e um ícone na bandeja do sistema.
- Lista de lugares conhecidos para cada sistema: navegadores, ferramentas de IA, caches de desenvolvimento, caches de shader e instaladores esquecidos em Downloads.
- Desinstalador de apps no Mac, que leva junto os arquivos que o app deixa em `~/Library`.
- Busca de arquivos grandes na sua pasta pessoal.
- Ajustes com abas e tela Sobre.
- Total e atalhos ao lado do notch, em Macs que têm notch.
- Aviso quando sai uma versão nova, com link para esta página. Nada é baixado sozinho.
- Visual com as cores e o pincel do logo, também nos instaladores.
- O app abre sem analisar nada: a análise começa no botão **Analisar** e pode ser cancelada.
- Corrigido o travamento e o crash ao abrir no Mac.
- O motor confere cada item antes de mover para a Lixeira e recusa o que estiver fora dos lugares que o AllClean limpa.

Qual baixar:
- Mac com chip M1 ou mais novo: `AllClean-*-apple-silicon.dmg`. Mac com Intel: `AllClean-*-intel.dmg`. Clique duas vezes e arraste o AllClean para Aplicativos. Na primeira vez, o macOS avisa que não consegue verificar o desenvolvedor: tente abrir uma vez, depois vá em Ajustes do Sistema › Privacidade e Segurança e clique em Abrir Mesmo Assim.
- Windows 10 ou 11: `AllClean-*-windows-x64-setup.exe`. Se o SmartScreen aparecer, clique em Mais informações › Executar assim mesmo.
- Ubuntu, Debian e parecidos: `AllClean-*-linux-amd64.deb`, com `sudo apt install ./AllClean-*-linux-amd64.deb`.
- Outras distribuições: `AllClean-*-x86_64.AppImage`. Dê permissão de execução e abra.

Para conferir o download, compare com `SHA256SUMS.txt` (`shasum -a 256` no Mac, `Get-FileHash` no Windows, `sha256sum` no Linux).

**EN**

AllClean now runs on Mac, Windows and Linux, with the same engine and the same look.

New in 0.1.0:
- Windows and Linux version, with the Mac's screens and a system tray icon.
- Known places for each system: browsers, AI tools, developer caches, shader caches and forgotten installers in Downloads.
- App uninstaller on the Mac that also takes the files an app leaves in `~/Library`.
- Large file finder for your home folder.
- Tabbed Settings and an About screen.
- Total and shortcuts next to the notch, on Macs that have one.
- A heads-up when a new version is out, with a link to this page. Nothing downloads on its own.
- The logo's colors and brush, in the app and the installers.
- The app opens without scanning: the scan starts with **Scan** and can be cancelled.
- Fixed the freeze and the crash on first open on the Mac.
- The engine checks every item before moving it to the Trash and refuses anything outside the places AllClean cleans.

Which one to download:
- Mac with M1 or newer: `AllClean-*-apple-silicon.dmg`. Intel Mac: `AllClean-*-intel.dmg`. Double-click it and drag AllClean into Applications. The first time, macOS can't verify the developer: try to open it once, then go to System Settings › Privacy & Security and click Open Anyway.
- Windows 10 or 11: `AllClean-*-windows-x64-setup.exe`. If SmartScreen shows up, click More info › Run anyway.
- Ubuntu, Debian and similar: `AllClean-*-linux-amd64.deb`, with `sudo apt install ./AllClean-*-linux-amd64.deb`.
- Other distributions: `AllClean-*-x86_64.AppImage`. Make it executable and run it.

To check the download, compare with `SHA256SUMS.txt` (`shasum -a 256` on Mac, `Get-FileHash` on Windows, `sha256sum` on Linux).
