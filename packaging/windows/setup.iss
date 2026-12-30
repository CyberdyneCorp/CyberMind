; Inno Setup script, run by package.py. Installs for the current user, so the
; app can update itself.
[Setup]
AppId={{6C1C3C0E-5C0B-4E0E-9A35-2B0D9E3C7A11}
AppName=CyberMind
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\CyberMind
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
SetupIconFile={#Files}\CyberMind.ico
UninstallDisplayIcon={app}\CyberMind.ico
ChangesAssociations=yes
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\CyberMind"; Filename: "{app}\cybermind.exe"; IconFilename: "{app}\CyberMind.ico"

[Registry]
Root: HKCU; Subkey: "Software\Classes\.cybermind"; ValueType: string; ValueData: "CyberMind.Map"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\CyberMind.Map"; ValueType: string; ValueData: "CyberMind map"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CyberMind.Map\DefaultIcon"; ValueType: string; ValueData: "{app}\CyberMind.ico"
Root: HKCU; Subkey: "Software\Classes\CyberMind.Map\shell\open\command"; ValueType: string; ValueData: """{app}\cybermind.exe"" ""%1"""

[Run]
Filename: "{app}\cybermind.exe"; Description: "Start CyberMind"; Flags: nowait postinstall skipifsilent
