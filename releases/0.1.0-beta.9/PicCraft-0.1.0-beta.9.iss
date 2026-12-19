; PicCraft 0.1.0-beta.9 per-user Windows installer definition.
; Compile with Inno Setup 6 after building the release executable (with
; PICCRAFT_RELEASE=1, so no build time is shown) and running
; python scripts\third_party_notices.py --check

#define MyAppName "PicCraft"
#define MyAppVersion "0.1.0-beta.9"
#define MyAppPublisher "PicCraft"
#define MyAppExeName "piccraft.exe"

[Setup]
AppId={{B4C4E0A1-7F50-4E6E-9DB2-0C1C4E4B6A71}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
VersionInfoVersion=0.1.0.9
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\PicCraft
DefaultGroupName=PicCraft
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=.
OutputBaseFilename=PicCraft-0.1.0-beta.9-setup
Compression=lzma
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\app\assets\icons\piccraft-icon.ico
ChangesAssociations=yes

[Files]
Source: "..\..\app\target\release\piccraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\app\target\notices\RUST-STANDARD-LIBRARY-COPYRIGHT.html"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PicCraft"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\PicCraft"; Filename: "{app}\{#MyAppExeName}"

[Registry]
; Lists PicCraft under "Open with" for photos. It does not make PicCraft the default.
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo"; ValueType: string; ValueData: "Photo"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\DefaultIcon"; ValueType: string; ValueData: "{app}\{#MyAppExeName},0"
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\shell\open"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "PicCraft"
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\shell\open\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch PicCraft"; Flags: nowait postinstall skipifsilent
