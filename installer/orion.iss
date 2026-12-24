; ORION Windows installer (VER-08), built with Inno Setup 6 by .github/workflows/installer.yml.
;
;   iscc /DAppVersion=0.1.0 installer\orion.iss
;
; AppVersion must be the workspace version (Cargo.toml [workspace.package] version); the
; workflow reads it from `orion --version`, so the installer and the binary always agree.
;
; - Per-user install by default (MIL-15): no administrator rights, installs to
;   %LOCALAPPDATA%\Programs\ORION. An administrator may choose an all-users install in the
;   first dialog.
; - The OpenFOAM licence and non-endorsement notice is shown before installing and installed
;   next to orion.exe (INT-20).
; - The uninstaller removes only the files this installer wrote: projects, cases and
;   %APPDATA%\ORION (settings, logs, recovery files) stay (VER-08). Keep it that way: there is
;   deliberately no [UninstallDelete] section.
; - Only orion.exe, orion-step.exe, text files and the help wiki (HTML, one style sheet and two
;   scripts the browser runs) are installed; every resource of the program is compiled into it, so
;   there is no runtime, interpreter or framework to ship (ARC-01).

#ifndef AppVersion
  #error Pass /DAppVersion=<x.y.z>: the version that `orion --version` prints.
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\orion.exe"
#endif
; GEO-02: the STEP reader, built with `cargo build --release -p step-import --features occt`.
#ifndef SourceStepExe
  #define SourceStepExe "..\target\release\orion-step.exe"
#endif
; UIX-19: the offline help wiki, built with `cargo run -p wiki -- build target\help`.
#ifndef HelpDir
  #define HelpDir "..\target\help"
#endif
#ifndef OutputDir
  #define OutputDir "..\target\installer"
#endif

[Setup]
; AppId must never change: Windows uses it to find an existing install to upgrade or remove.
AppId={{7A4FF2D6-25C8-4019-9D8F-4CD8DABDFA7F}
AppName=ORION
AppVersion={#AppVersion}
AppVerName=ORION v{#AppVersion}
AppPublisher=ORION
AppComments=OpenFOAM Research and Integrated Optimization Navigator
VersionInfoVersion={#AppVersion}
VersionInfoProductName=ORION
VersionInfoDescription=ORION v{#AppVersion} Setup
DefaultDirName={autopf}\ORION
DefaultGroupName=ORION
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; WSL2 needs Windows 10 version 2004 (build 19041) or later.
MinVersion=10.0.19041
SetupIconFile=..\assets\brand\icons\orion.ico
UninstallDisplayIcon={app}\orion.exe
UninstallDisplayName=ORION v{#AppVersion}
InfoBeforeFile=openfoam-notice.txt
OutputDir={#OutputDir}
OutputBaseFilename=orion-{#AppVersion}-setup
Compression=lzma2/max
SolidCompression=yes
; The examples pack is a .7z extracted at install (Files: extractarchive). Inno Setup 6.7
; refuses the default basic decoder with that flag; enhanced/nopassword uses its is7zxr.dll.
ArchiveExtraction=enhanced/nopassword
WizardStyle=modern
; UIX-29: ORION's own wizard pictures, so the installer shows no Inno Setup artwork.
WizardImageFile=..\assets\brand\installer\orion-wizard-164.bmp,..\assets\brand\installer\orion-wizard-328.bmp
WizardSmallImageFile=..\assets\brand\installer\orion-wizard-small-55.bmp,..\assets\brand\installer\orion-wizard-small-110.bmp
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

; UIX-21: the example cases are an optional component, unpacked from the pack file that ships
; beside the setup program (orion-examples-<version>.7z; needs Inno Setup 6.5 or later). Without
; the pack file the installation goes on without them.
[Types]
Name: "full"; Description: "Full installation"
Name: "custom"; Description: "Custom installation"; Flags: iscustom

[Components]
Name: "examples"; Description: "Example cases"; Types: full

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
; GEO-02: the STEP reader (OpenCASCADE, LGPL-2.1), a separate program orion.exe starts.
Source: "{#SourceStepExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "openfoam-notice.txt"; DestDir: "{app}"; DestName: "OPENFOAM-NOTICE.txt"; Flags: ignoreversion
Source: "..\crates\app\src\third_party_licences.txt"; DestDir: "{app}"; DestName: "THIRD-PARTY-LICENCES.txt"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
; UIX-29: the fonts and pictures the build carries, and the font licences.
Source: "..\crates\app\src\bundled_assets.txt"; DestDir: "{app}"; DestName: "THIRD-PARTY-ASSETS.txt"; Flags: ignoreversion
Source: "licences\font-ubuntu-UFL.txt"; DestDir: "{app}"; DestName: "LICENCE-font-ubuntu-UFL.txt"; Flags: ignoreversion
Source: "licences\font-hack-MIT-Bitstream-Vera.txt"; DestDir: "{app}"; DestName: "LICENCE-font-hack-MIT-Bitstream-Vera.txt"; Flags: ignoreversion
Source: "licences\font-noto-emoji-OFL.txt"; DestDir: "{app}"; DestName: "LICENCE-font-noto-emoji-OFL.txt"; Flags: ignoreversion
Source: "licences\font-emoji-icon-font-MIT.txt"; DestDir: "{app}"; DestName: "LICENCE-font-emoji-icon-font-MIT.txt"; Flags: ignoreversion
Source: "licences\font-inter-OFL.txt"; DestDir: "{app}"; DestName: "LICENCE-font-inter-OFL.txt"; Flags: ignoreversion
Source: "licences\font-jetbrains-mono-OFL.txt"; DestDir: "{app}"; DestName: "LICENCE-font-jetbrains-mono-OFL.txt"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; DestName: "RELEASE-NOTES.md"; Flags: ignoreversion
Source: "..\KNOWN-ISSUES.md"; DestDir: "{app}"; DestName: "KNOWN-ISSUES.md"; Flags: ignoreversion
; UIX-19: the help wiki, opened by the help buttons as local files.
Source: "{#HelpDir}\*"; DestDir: "{app}\help"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{src}\orion-examples-{#AppVersion}.7z"; DestDir: "{app}\examples"; Flags: external extractarchive recursesubdirs createallsubdirs ignoreversion skipifsourcedoesntexist; Components: examples

[Icons]
Name: "{autoprograms}\ORION"; Filename: "{app}\orion.exe"; Comment: "OpenFOAM Research and Integrated Optimization Navigator"
Name: "{autodesktop}\ORION"; Filename: "{app}\orion.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\orion.exe"; Description: "{cm:LaunchProgram,ORION}"; Flags: nowait postinstall skipifsilent
