; Inno Setup — GithubRepo-sync para Windows.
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
AppName=GithubRepo-sync
AppVersion={#AppVersion}
AppPublisher=yanhenrique-dev
DefaultDirName={autopf}\GithubRepo-sync
DefaultGroupName=GithubRepo-sync
DisableProgramGroupPage=yes
OutputDir={#OutDir}
OutputBaseFilename=githubreposync-{#AppVersion}-windows-{#Arch}-setup
Compression=lzma
SolidCompression=yes
PrivilegesRequired=lowest
WizardStyle=modern

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\GithubRepo-sync"; Filename: "{app}\githubreposync.exe"
Name: "{autodesktop}\GithubRepo-sync"; Filename: "{app}\githubreposync.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Run]
Filename: "{app}\githubreposync.exe"; Description: "{cm:LaunchProgram,GithubRepo-sync}"; Flags: nowait postinstall skipifsilent