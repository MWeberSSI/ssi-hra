; SSI HRA (Rust edition) - Inno Setup script. Updated 2026-11-30 21:00 (UTC+7).
; Copyright (c) 2026 System Safety, Inc. - MIT License.
#define AppName "SSI HRA"
#define AppVersion "2.4.0"
#define AppPublisher "System Safety, Inc."
#define AppExe "ssi-hra.exe"

[Setup]
AppId={{6C5B8E2A-7D41-4F0B-9B7E-2A1D5C3E9F21}
AppName={#AppName} (Rust edition)
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion} (Rust edition)
AppPublisher={#AppPublisher}
AppCopyright=Copyright (c) 2026 System Safety, Inc.
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\SSI HRA Rust
DefaultGroupName=SSI HRA (Rust edition)
PrivilegesRequired=lowest
OutputDir=output
OutputBaseFilename=SSI_HRA_Rust_Setup_{#AppVersion}
SetupIconFile=assets\app.ico
UninstallDisplayIcon={app}\{#AppExe}
LicenseFile=LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
DisableProgramGroupPage=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop icon"; GroupDescription: "Additional icons:"
Name: "assoc"; Description: "Open .hra project files with the Rust edition (double-click)"; GroupDescription: "File association:"; Flags: unchecked

[Files]
Source: "target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SSI HRA (Rust edition)"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\SSI HRA (Rust)"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\.hra"; ValueType: string; ValueName: ""; ValueData: "SSIHRA.Rust.Project"; Flags: uninsdeletevalue; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\SSIHRA.Rust.Project"; ValueType: string; ValueName: ""; ValueData: "SSI HRA project"; Flags: uninsdeletekey; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\SSIHRA.Rust.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assoc
Root: HKCU; Subkey: "Software\Classes\SSIHRA.Rust.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assoc

[Run]
Filename: "{app}\{#AppExe}"; Description: "Start SSI HRA (Rust edition)"; Flags: nowait postinstall skipifsilent
