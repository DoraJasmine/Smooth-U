; Smooth U per-user Windows installer (Inno Setup 6).
; Shares the exact install directory (%LOCALAPPDATA%\Programs\Smooth U\Smooth U.exe)
; and Start Menu shortcut path with Smooth U's built-in --install and in-app self-updater.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef AppArch
  #define AppArch "x64"
#endif
#ifndef RepoRoot
  #define RepoRoot ".."
#endif
#ifndef SourceExe
  #if AppArch == "arm64"
    #define SourceExe RepoRoot + "\out\Smooth-U-arm64.exe"
  #else
    #define SourceExe RepoRoot + "\out\Smooth-U.exe"
  #endif
#endif
#ifndef OutputDir
  #define OutputDir RepoRoot + "\out"
#endif
#ifndef OutputBase
  #define OutputBase "Smooth-U-Setup-" + AppArch
#endif

[Setup]
AppId=Smooth U
AppName=Smooth U
AppVersion={#AppVersion}
AppVerName=Smooth U {#AppVersion}
UninstallDisplayName=Smooth U
AppPublisher=Smooth contributors
AppPublisherURL=https://github.com/DoraJasmine/Smooth-U
AppSupportURL=https://github.com/DoraJasmine/Smooth-U/issues
AppUpdatesURL=https://github.com/DoraJasmine/Smooth-U/releases
DefaultDirName={localappdata}\Programs\Smooth U
DisableProgramGroupPage=yes
DirExistsWarning=no
PrivilegesRequired=lowest
LicenseFile={#RepoRoot}\LICENSE
SetupIconFile={#RepoRoot}\crates\shell\res\smooth.ico
UninstallDisplayIcon={app}\Smooth U.exe
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBase}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
#if AppArch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "Start Smooth U with Windows"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "Smooth U.exe"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Smooth U"; Filename: "{app}\Smooth U.exe"; Comment: "A shell for Windows 11"
Name: "{userdesktop}\Smooth U"; Filename: "{app}\Smooth U.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Smooth U"; ValueData: """{app}\Smooth U.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\Smooth U.exe"; Description: "{cm:LaunchProgram,Smooth U}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Smooth U.exe"; Parameters: "--prepare-uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "SmoothUPrepareUninstall"

[UninstallDelete]
Type: files; Name: "{app}\Smooth U.old.exe"
Type: files; Name: "{app}\Smooth U.new.exe"
Type: dirifempty; Name: "{app}"

[Code]
const
  LegacyUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth U';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExePath: String;
  ResultCode: Integer;
begin
  Result := '';
  ExePath := ExpandConstant('{app}\Smooth U.exe');
  if FileExists(ExePath) then
  begin
    Exec(ExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ExePath: String;
  ExistingRun: String;
  ResultCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    ExePath := ExpandConstant('{app}\Smooth U.exe');
    // Stop any running portable copy (e.g. launched from Downloads) before postinstall launch.
    if FileExists(ExePath) then
    begin
      Exec(ExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
    // Remove legacy built-in uninstall entry so Windows Installed apps never shows duplicates.
    RegDeleteKeyIncludingSubkeys(HKCU, LegacyUninstallKey);
    // Keep existing autostart entry pointed at the installed location.
    if RegQueryStringValue(HKCU, RunKey, 'Smooth U', ExistingRun) then
    begin
      RegWriteStringValue(HKCU, RunKey, 'Smooth U', '"' + ExePath + '"');
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    DataDir := ExpandConstant('{localappdata}\Smooth U');
    if DirExists(DataDir) then
    begin
      if MsgBox('Delete your Smooth U settings, notes, and lists too?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
