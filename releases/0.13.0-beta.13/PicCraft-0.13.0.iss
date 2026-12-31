; PicCraft 0.13.0 (Beta 13) per-user Windows installer definition.
; Compile with Inno Setup 6 after building the release executable (with
; PICCRAFT_RELEASE=1, so no build time is shown) and running
; python scripts\third_party_notices.py --check

#define MyAppName "PicCraft"
#define MyAppVersion "0.13.0"
#define MyAppPublisher "PicCraft"
#define MyAppExeName "piccraft.exe"

[Setup]
AppId={{B4C4E0A1-7F50-4E6E-9DB2-0C1C4E4B6A71}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
VersionInfoVersion=0.13.0.0
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\PicCraft
DefaultGroupName=PicCraft
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=.
OutputBaseFilename=PicCraft-0.13.0-setup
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
; Skipped if the person unticked Tools > Show PicCraft in "Open with" (see app\src\open_with.rs).
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo"; ValueType: string; ValueData: "Photo"; Flags: uninsdeletekey; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\DefaultIcon"; ValueType: string; ValueData: "{app}\{#MyAppExeName},0"; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\shell\open"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "PicCraft"; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\PicCraft.Photo\shell\open\command"; ValueType: string; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.heic\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.heif\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed
Root: HKA; Subkey: "Software\Classes\.tga\OpenWithProgids"; ValueType: string; ValueName: "PicCraft.Photo"; ValueData: ""; Flags: uninsdeletevalue; Check: OpenWithAllowed

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Launch PicCraft"; Flags: nowait postinstall skipifsilent

[Code]
const
  SettingsKey = 'Software\PicCraft';
  PhotoType = 'PicCraft.Photo';

function OpenWithAllowed: Boolean;
begin
  Result := not RegValueExists(HKEY_CURRENT_USER, SettingsKey, 'OpenWithTurnedOff');
end;

{ PicCraft can add its own "Open with" entries after setup skipped them, so remove them by name. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Types: TArrayOfString;
  I: Integer;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  Types := ['.jpg', '.jpeg', '.png', '.gif', '.webp', '.bmp', '.tif', '.tiff', '.tga', '.heic', '.heif'];
  for I := 0 to GetArrayLength(Types) - 1 do
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Classes\' + Types[I] + '\OpenWithProgids', PhotoType);
  RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Classes\' + PhotoType);
  RegDeleteValue(HKEY_CURRENT_USER, SettingsKey, 'OpenWithTurnedOff');
  RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, SettingsKey);
end;
