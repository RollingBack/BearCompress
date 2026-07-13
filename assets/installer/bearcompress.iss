; BearCompress — Inno Setup 6 Installer
;   Full:  .\scripts\build-installer.ps1 -Edition full
;   Lite:  .\scripts\build-installer.ps1 -Edition lite
;
; Requires: Inno Setup 6

#define MyAppName "BearCompress"
#define MyAppPublisher "BearCompress"
#define MyAppExeName "bearcompress.exe"

; Pass /DEdition=lite or /DEdition=full on command line
#ifndef Edition
  #define Edition "full"
#endif

#if Edition == "full"
  #define MyAppVersion "1.1.0"
  #define SourceDir "..\..\dist\staging"
  #define RunBootstrap "no"
#else
  #define MyAppVersion "1.1.0-lite"
  #define SourceDir "..\..\dist\lite-staging"
  #define RunBootstrap "yes"
#endif

[Setup]
AppId={{B2C3D4E5-F6A7-8901-BCDE-F23456789012}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\BearCompress
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=no
OutputDir=..\..\dist\installer
OutputBaseFilename=BearCompress-setup-{#Edition}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}
SetupIconFile=..\..\src-tauri\icons\icon.ico

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\bearcompress-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\7z\*"; DestDir: "{app}\7z"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
