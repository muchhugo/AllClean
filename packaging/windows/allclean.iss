; Inno Setup script for AllClean on Windows. Saved as UTF-8 with a BOM for the accented messages.
; Build: iscc /DAppVersion=1.2.3 /DBinDir=<folder with allclean.exe> /DOutDir=<out> allclean.iss

#ifndef AppVersion
  #error AppVersion is required, for example /DAppVersion=1.2.3
#endif
#ifndef BinDir
  #define BinDir "..\..\desktop\target\release"
#endif
#ifndef OutDir
  #define OutDir "..\..\build"
#endif

[Setup]
AppId={{6B1F3C1E-6E57-4A2B-9C0C-5B3D7C2A1F11}
AppName=AllClean
AppVersion={#AppVersion}
AppVerName=AllClean {#AppVersion}
AppPublisher=Hugo Masuk
AppPublisherURL=https://github.com/muchhugo/AllClean
AppSupportURL=https://github.com/muchhugo/AllClean/issues
AppUpdatesURL=https://github.com/muchhugo/AllClean/releases
AppCopyright=Copyright © 2026 Hugo Masuk. MIT License.
AppComments=Finds caches and leftovers and moves only what you choose to the Trash.
; What Windows shows in the setup file's Properties › Details tab.
VersionInfoVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductName=AllClean
VersionInfoProductVersion={#AppVersion}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoCompany=Hugo Masuk
VersionInfoCopyright=Copyright © 2026 Hugo Masuk. MIT License.
VersionInfoDescription=AllClean Setup
DefaultDirName={autopf}\AllClean
DefaultGroupName=AllClean
DisableProgramGroupPage=yes
; Installs for the current user unless they choose all users, so no admin prompt by default.
; For all users it goes to Program Files, which only administrators can change.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
WizardImageFile=wizard-100.bmp,wizard-150.bmp,wizard-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-150.bmp,wizard-small-200.bmp
SetupIconFile=allclean.ico
UninstallDisplayIcon={app}\allclean.exe
UninstallDisplayName=AllClean
LicenseFile=..\..\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=AllClean-{#AppVersion}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
; The Run value below is per user on purpose: it is the same value the app's own
; "Start with Windows" switch reads and writes, for whoever runs AllClean.
UsedUserAreasWarning=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
en.ShortcutsGroup=Shortcuts:
ptbr.ShortcutsGroup=Atalhos:
en.StartMenuShortcut=Add AllClean to the Start menu
ptbr.StartMenuShortcut=Colocar o AllClean no menu Iniciar
en.DesktopShortcut=Create a desktop shortcut
ptbr.DesktopShortcut=Criar atalho na área de trabalho
en.StartupGroup=Startup:
ptbr.StartupGroup=Inicialização:
en.StartWithWindows=Start AllClean with Windows
ptbr.StartWithWindows=Iniciar o AllClean com o Windows
en.RemoveSettings=Also remove AllClean's settings, including your Never delete list?
ptbr.RemoveSettings=Apagar também os ajustes do AllClean, incluindo a sua lista Nunca apagar?

[Tasks]
Name: "startmenuicon"; Description: "{cm:StartMenuShortcut}"; GroupDescription: "{cm:ShortcutsGroup}"
Name: "desktopicon"; Description: "{cm:DesktopShortcut}"; GroupDescription: "{cm:ShortcutsGroup}"; Flags: unchecked
Name: "autostart"; Description: "{cm:StartWithWindows}"; GroupDescription: "{cm:StartupGroup}"; Flags: unchecked

[Files]
Source: "{#BinDir}\allclean.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\desktop\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\..\desktop\LICENSE-APACHE-gpui"; DestDir: "{app}"; DestName: "LICENSE-APACHE-gpui.txt"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
; {autoprograms} and {autodesktop} follow the install mode: this user's Start menu and
; desktop by default, everyone's when installed for all users. The Start menu entry is
; how people pin AllClean to the taskbar, and Windows shows notifications under its name, so
; it is ticked by default.
Name: "{autoprograms}\AllClean"; Filename: "{app}\allclean.exe"; AppUserModelID: "AllClean.AllClean"; Tasks: startmenuicon
Name: "{autodesktop}\AllClean"; Filename: "{app}\allclean.exe"; Tasks: desktopicon

[Registry]
; The same value the app writes from Settings > General > Start with Windows.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "AllClean"; ValueData: """{app}\allclean.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
; Opens as the person who started setup, never with the administrator rights setup may have.
Filename: "{app}\allclean.exe"; Description: "{cm:LaunchProgram,AllClean}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

{ Removes what AllClean made outside its folder. Settings hold the user's own
  Never delete list, so they go only when the user says so. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    { The app may have turned this on by itself, so it goes even without the task. }
    RegDeleteValue(HKEY_CURRENT_USER, RunKey, 'AllClean');
  if CurUninstallStep = usPostUninstall then
  begin
    DelTree(ExpandConstant('{localappdata}\AllClean\logs'), True, True, True);
    RemoveDir(ExpandConstant('{localappdata}\AllClean'));
    if (not UninstallSilent) and
       (MsgBox(CustomMessage('RemoveSettings'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
      DelTree(ExpandConstant('{userappdata}\AllClean'), True, True, True);
  end;
end;
