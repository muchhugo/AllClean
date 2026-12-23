AllClean 0.2.0 is a safety and polish release: it no longer deletes things you meant to keep, counts space honestly, and adds an app uninstaller on Windows and Linux.

Safer cleaning:
- Git worktrees with a commit no branch has, ignored files like `.env`, or a lock are never cleaned, and git is asked again right before anything goes.
- "Never delete" patterns like `*.psd` also protect matching files inside a folder being removed.
- The temporary folder sweep keeps files you just unpacked, even when they carry old dates (Mac and Linux).
- The uninstaller no longer offers other tools' folders (like `~/.claude` or `~/.ollama`) or one Firefox edition's profiles to another.
- Leftovers of removed apps no longer flag data of apps that are still installed, and saved logins are never ticked.
- Permanent delete never crosses into another disk mounted inside a folder.

Space counted right:
- Hard-linked files count once, files that stay in the temporary folder don't count as freed, items that need an administrator are shown apart, and copies the Finder made (APFS clones) are no longer counted as wasted.
- The Dock badge, menu bar and tray show only what cleaning would free.

Fixes:
- Mac: uninstalling no longer freezes the window, a failed scan keeps your results, removing something on one page updates every page, and Full Disk Access is checked when you come back to the app.
- Windows and Linux: only one copy of the app opens, Start with Windows respects Task Manager, quitting waits for a cleanup, and the tray remembers the last scan.

New:
- Review and clean everything ticked from the Overview, and see which items stayed and why.
- Empty from the Trash only what a cleanup moved there, or undo it.
- Low disk space alert, and an optional weekly reminder to scan.
- App uninstaller on Windows and Linux, and a more thorough one on the Mac, including items that need your administrator password.
- Clean system caches on Windows and Linux with an administrator password.
- Startup items: Linux user services, Windows logon tasks, and Mac agents that stop when turned off.
- Git branches merged with "Squash and merge" are recognised, with a confirmation.
- Snap, Flatpak and Docker space on Linux.
- Optional privacy cleanup (browser history and cookies, recent items), off by default. Passwords, bookmarks and autofill are never touched.

Which one to download:
- Mac with M1 or newer: `AllClean-*-apple-silicon.dmg`. Intel Mac: `AllClean-*-intel.dmg`. Double-click it and drag AllClean into Applications. The first time, macOS can't verify the developer: try to open it once, then go to System Settings › Privacy & Security and click Open Anyway.
- Windows 10 or 11: `AllClean-*-windows-x64-setup.exe`. If SmartScreen shows up, click More info › Run anyway.
- Ubuntu, Debian and similar: `AllClean-*-linux-amd64.deb`, with `sudo apt install ./AllClean-*-linux-amd64.deb`.
- Other distributions: `AllClean-*-x86_64.AppImage`. Make it executable and run it.

To check the download, compare with `SHA256SUMS.txt` (`shasum -a 256` on Mac, `Get-FileHash` on Windows, `sha256sum` on Linux). `SHA256SUMS.txt.minisig2` is its minisign signature: check it with minisign 2.0 or newer and the public key in the README.

---

**Português**

O AllClean 0.2.0 é uma versão de segurança e acabamento: ele não apaga mais o que você queria manter, conta o espaço direito e ganha desinstalador no Windows e no Linux.

Limpeza mais segura:
- Worktrees do git com commit que nenhuma branch tem, arquivos ignorados como `.env` ou trancadas nunca são limpas, e o git é consultado de novo logo antes de apagar.
- Padrões do "Nunca apagar" como `*.psd` também protegem arquivos dentro de uma pasta que vai ser removida.
- A limpeza da pasta temporária mantém arquivos que você acabou de extrair, mesmo com datas antigas (Mac e Linux).
- O desinstalador não oferece mais pastas de outras ferramentas (como `~/.claude` ou `~/.ollama`) nem os perfis de uma edição do Firefox para outra.
- Restos de apps removidos não marcam mais dados de apps instalados, e logins salvos nunca vêm marcados.
- Apagar para sempre nunca entra em outro disco montado dentro de uma pasta.

Espaço contado direito:
- Arquivos com hard link contam uma vez, o que fica na pasta temporária não conta como liberado, itens que pedem administrador aparecem à parte e cópias feitas pelo Finder (clones do APFS) não contam mais como desperdício.
- O ícone no Dock, a barra de menus e a bandeja mostram só o que a limpeza libera.

Correções:
- Mac: desinstalar não trava mais a janela, uma análise que falha mantém os resultados, remover algo numa tela atualiza todas e o Acesso Total ao Disco é conferido quando você volta para o app.
- Windows e Linux: abre uma cópia só do app, o Iniciar com o Windows respeita o Gerenciador de Tarefas, sair espera a limpeza terminar e a bandeja lembra a última análise.

Novidades:
- Revisar e limpar tudo que está marcado pela Visão geral, e ver quais itens ficaram e por quê.
- Esvaziar da Lixeira só o que uma limpeza mandou para lá, ou desfazer.
- Aviso de pouco espaço no disco e um lembrete semanal opcional para analisar.
- Desinstalador no Windows e no Linux, e um mais completo no Mac, inclusive com itens que pedem a senha de administrador.
- Limpar caches do sistema no Windows e no Linux com a senha de administrador.
- Itens de inicialização: serviços do usuário no Linux, tarefas de logon no Windows e agentes do Mac que param ao desligar.
- Branches mescladas com "Squash and merge" são reconhecidas, com confirmação.
- Espaço do Snap, do Flatpak e do Docker no Linux.
- Limpeza de privacidade opcional (histórico e cookies dos navegadores, itens recentes), desligada de fábrica. Senhas, favoritos e preenchimento automático nunca são tocados.

Qual baixar: `apple-silicon.dmg` para Mac com M1 ou mais novo, `intel.dmg` para Mac com Intel, `windows-x64-setup.exe` para Windows 10 ou 11, `.deb` para Ubuntu e Debian e `.AppImage` para outras distribuições. No Mac, se aparecer o aviso de desenvolvedor, vá em Ajustes do Sistema › Privacidade e Segurança › Abrir Mesmo Assim. No Windows, se o SmartScreen aparecer, clique em Mais informações › Executar assim mesmo. Para conferir o download, compare com o `SHA256SUMS.txt`; o `SHA256SUMS.txt.minisig2` é a assinatura dele: confira com o minisign 2.0 ou mais novo e a chave pública do README.
