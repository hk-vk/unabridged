; Per-user Windows installer, built by the release workflow with Inno Setup:
;   iscc /DAppVersion=0.3.2 /DSourceDir=..\..\dist\Unabridged /DOutputDir=..\..\dist unabridged.iss
; Installs into %LOCALAPPDATA%\Programs without admin rights, like Zed and
; Ollama, adds a Start menu entry and an uninstaller, and upgrades in place
; (same AppId). winget and tools/install.ps1 run it with /VERYSILENT.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\Unabridged"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
#define AppName "Unabridged"
#define AppExe "Unabridged.exe"

[Setup]
; Never change: Windows matches upgrades and the uninstaller by it.
AppId={{72FBB750-8AB3-4025-907E-A29D55D71758}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Harikrishnan V K
AppPublisherURL=https://github.com/hk-vk/unabridged
AppSupportURL=https://github.com/hk-vk/unabridged/issues
VersionInfoVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\{#AppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename={#AppName}-{#AppVersion}-windows-x64-setup
SetupIconFile=AppIcon.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; An upgrade closes the running app instead of asking to reboot.
CloseApplications=force
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; The app's own updater runs this installer silently with /RELAUNCH=1.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;
