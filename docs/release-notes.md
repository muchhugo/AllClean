AllClean 0.1.1 makes cleanup results clearer.

New in 0.1.1:
- After a cleanup, AllClean tells apart what went to the Trash, what was deleted for good, what couldn't be removed and what was already gone. Items that were already gone no longer count as space freed.
- Moving to the Trash shows the size as an estimate and reminds you that the space comes back when you empty the Trash.
- Git now forgets worktrees whose folder was already deleted outside AllClean, so their branches don't stay stuck.
- The uninstaller drops an app from the list when it was already removed.
- Clearer notes about the Trash and about permanent mode on the Overview and in each confirmation. On Windows they say Recycle Bin.
- The README has a table of which tools each system has.

Which one to download:
- Mac with M1 or newer: `AllClean-*-apple-silicon.dmg`. Intel Mac: `AllClean-*-intel.dmg`. Double-click it and drag AllClean into Applications. The first time, macOS can't verify the developer: try to open it once, then go to System Settings › Privacy & Security and click Open Anyway.
- Windows 10 or 11: `AllClean-*-windows-x64-setup.exe`. If SmartScreen shows up, click More info › Run anyway.
- Ubuntu, Debian and similar: `AllClean-*-linux-amd64.deb`, with `sudo apt install ./AllClean-*-linux-amd64.deb`.
- Other distributions: `AllClean-*-x86_64.AppImage`. Make it executable and run it.

To check the download, compare with `SHA256SUMS.txt` (`shasum -a 256` on Mac, `Get-FileHash` on Windows, `sha256sum` on Linux). `SHA256SUMS.txt.minisig2` is its minisign signature: check it with minisign 2.0 or newer and the public key in the README.

---

**Português**

O AllClean 0.1.1 deixa mais claro o resultado da limpeza.

Novidades da 0.1.1:
- Depois de limpar, o AllClean separa o que foi para a Lixeira, o que foi apagado para sempre, o que não pôde ser removido e o que já não estava lá. O que já tinha sumido não conta mais como espaço liberado.
- Ao mover para a Lixeira, o tamanho aparece como estimativa, com o lembrete de que o espaço volta quando você esvazia a Lixeira.
- O git esquece as worktrees cuja pasta já tinha sido apagada fora do AllClean, e as branches delas não ficam travadas.
- O desinstalador tira o app da lista quando ele já foi removido.
- Avisos mais claros sobre a Lixeira e o modo permanente na tela inicial e em cada confirmação.
- O README tem uma tabela com as ferramentas de cada sistema.

Qual baixar: `apple-silicon.dmg` para Mac com M1 ou mais novo, `intel.dmg` para Mac com Intel, `windows-x64-setup.exe` para Windows 10 ou 11, `.deb` para Ubuntu e Debian e `.AppImage` para outras distribuições. No Mac, se aparecer o aviso de desenvolvedor, vá em Ajustes do Sistema › Privacidade e Segurança › Abrir Mesmo Assim. No Windows, se o SmartScreen aparecer, clique em Mais informações › Executar assim mesmo. Para conferir o download, compare com o `SHA256SUMS.txt`; o `SHA256SUMS.txt.minisig2` é a assinatura dele: confira com o minisign 2.0 ou mais novo e a chave pública do README.
