; PicCraft 0.1.0-beta.3 per-user Windows installer definition.
; Compile with Inno Setup 6 after building the release executable.

#define MyAppName "PicCraft"
#define MyAppVersion "0.1.0-beta.3"
#define MyAppPublisher "PicCraft"
#define MyAppExeName "piccraft.exe"

[Setup]
AppId={{B4C4E0A1-7F50-4E6E-9DB2-0C1C4E4B6A71}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
VersionInfoVersion=0.1.0.3
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\PicCraft
DefaultGroupName=PicCraft
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=.
OutputBaseFilename=PicCraft-0.1.0-beta.3-setup
Compression=lzma
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\app\assets\icons\piccraft-icon.ico

[Files]
Source: "..\..\app\target\release\piccraft.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PicCraft"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\PicCraft"; Filename: "{app}\{#MyAppExeName}"

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch PicCraft"; Flags: nowait postinstall skipifsilent
