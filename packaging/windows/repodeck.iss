; Inno Setup — RepoDeck para Windows.
; Chamado por packaging/windows/package.ps1 quando iscc está instalado.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef StageDir
  #define StageDir "..\..\dist\stage"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist"
#endif
#ifndef Arch
  #define Arch "x86_64"
#endif

[Setup]
AppName=RepoDeck
AppVersion={#AppVersion}
AppPublisher=yanhenrique-dev
DefaultDirName={autopf}\RepoDeck
DefaultGroupName=RepoDeck
DisableProgramGroupPage=yes
OutputDir={#OutDir}
OutputBaseFilename=repodeck-{#AppVersion}-windows-{#Arch}-setup
Compression=lzma
SolidCompression=yes
PrivilegesRequired=lowest
WizardStyle=modern

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\RepoDeck"; Filename: "{app}\repodeck.exe"
Name: "{autodesktop}\RepoDeck"; Filename: "{app}\repodeck.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Run]
Filename: "{app}\repodeck.exe"; Description: "{cm:LaunchProgram,RepoDeck}"; Flags: nowait postinstall skipifsilent