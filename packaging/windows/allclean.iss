; Inno Setup script for AllClean on Windows.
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
DefaultDirName={autopf}\AllClean
DefaultGroupName=AllClean
DisableProgramGroupPage=yes
; Installs for the current user unless they choose all users, so no admin prompt by default.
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

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#BinDir}\allclean.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\desktop\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion
Source: "..\..\desktop\LICENSE-APACHE-gpui"; DestDir: "{app}"; DestName: "LICENSE-APACHE-gpui.txt"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\AllClean"; Filename: "{app}\allclean.exe"; AppUserModelID: "AllClean.AllClean"
Name: "{autodesktop}\AllClean"; Filename: "{app}\allclean.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\allclean.exe"; Description: "{cm:LaunchProgram,AllClean}"; Flags: nowait postinstall skipifsilent
