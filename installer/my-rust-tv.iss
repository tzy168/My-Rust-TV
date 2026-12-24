#ifndef AppVersion
  #define AppVersion "1.1.1"
#endif
#ifndef BinaryPath
  #define BinaryPath "..\target\release\my-rust-tv.exe"
#endif
#ifndef OutputBaseName
  #define OutputBaseName "My-Rust-TV-windows-x64-setup"
#endif
#ifndef ArchMode
  #define ArchMode "x64"
#endif

[Setup]
AppId={{B8F4E2D1-7C3A-4F6E-9A1B-3E5D8F2A1C90}
AppName=My-Rust-TV
AppVersion={#AppVersion}
AppVerName=My-Rust-TV {#AppVersion}
AppPublisher=My-Rust-TV
AppPublisherURL=https://github.com/tzy168/My-Rust-TV
AppSupportURL=https://github.com/tzy168/My-Rust-TV/issues
AppUpdatesURL=https://github.com/tzy168/My-Rust-TV/releases
DefaultDirName={autopf}\My-Rust-TV
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
AppMutex=My-Rust-TV-SingleInstance,Local\My-Rust-TV-SingleInstance
CloseApplications=yes
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\my-rust-tv.exe
UninstallDisplayName=My-Rust-TV
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename={#OutputBaseName}
#if ArchMode == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#BinaryPath}"; DestDir: "{app}"; DestName: "my-rust-tv.exe"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\My-Rust-TV"; Filename: "{app}\my-rust-tv.exe"
Name: "{autodesktop}\My-Rust-TV"; Filename: "{app}\my-rust-tv.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\my-rust-tv.exe"; Description: "{cm:LaunchProgram,My-Rust-TV}"; Flags: nowait postinstall skipifsilent
