; Smooth-I per-user Windows installer (Inno Setup 6).
; Shares the exact install directory (%LOCALAPPDATA%\Programs\Smooth-I\Smooth-I.exe)
; and Start Menu shortcut path with Smooth-I's built-in --install and in-app self-updater.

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
    #define SourceExe RepoRoot + "\out\Smooth-I-arm64.exe"
  #else
    #define SourceExe RepoRoot + "\out\Smooth-I.exe"
  #endif
#endif
#ifndef OutputDir
  #define OutputDir RepoRoot + "\out"
#endif
#ifndef OutputBase
  #define OutputBase "Smooth-I-Setup-" + AppArch
#endif

[Setup]
AppId=Smooth-I
AppName=Smooth-I
AppVersion={#AppVersion}
AppVerName=Smooth-I {#AppVersion}
UninstallDisplayName=Smooth-I
AppPublisher=Smooth contributors
AppPublisherURL=https://github.com/DoraJasmine/Smooth-I
AppSupportURL=https://github.com/DoraJasmine/Smooth-I/issues
AppUpdatesURL=https://github.com/DoraJasmine/Smooth-I/releases
DefaultDirName={localappdata}\Programs\Smooth-I
DisableProgramGroupPage=yes
DirExistsWarning=no
PrivilegesRequired=lowest
LicenseFile={#RepoRoot}\LICENSE
SetupIconFile={#RepoRoot}\crates\shell\res\smooth.ico
UninstallDisplayIcon={app}\Smooth-I.exe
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
Name: "autostart"; Description: "Start Smooth-I with Windows"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "Smooth-I.exe"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Smooth-I"; Filename: "{app}\Smooth-I.exe"; Comment: "A shell for Windows 11"
Name: "{userdesktop}\Smooth-I"; Filename: "{app}\Smooth-I.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Smooth-I"; ValueData: """{app}\Smooth-I.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\Smooth-I.exe"; Description: "{cm:LaunchProgram,Smooth-I}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Smooth-I.exe"; Parameters: "--prepare-uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "SmoothIPrepareUninstall"

[UninstallDelete]
Type: files; Name: "{app}\Smooth-I.old.exe"
Type: files; Name: "{app}\Smooth-I.new.exe"
Type: dirifempty; Name: "{app}"

[Code]
const
  LegacyUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth-I';
  OldSmoothUUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth U';
  OldSmoothUInnoKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth U_is1';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExePath: String;
  OldExePath: String;
  ResultCode: Integer;
begin
  Result := '';
  ExePath := ExpandConstant('{app}\Smooth-I.exe');
  if FileExists(ExePath) then
  begin
    Exec(ExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
  OldExePath := ExpandConstant('{localappdata}\Programs\Smooth U\Smooth U.exe');
  if FileExists(OldExePath) then
  begin
    Exec(OldExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ExePath: String;
  OldExePath: String;
  OldShortcut: String;
  ExistingRun: String;
  ResultCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    ExePath := ExpandConstant('{app}\Smooth-I.exe');
    // Stop any running portable copy (e.g. launched from Downloads) before postinstall launch.
    if FileExists(ExePath) then
    begin
      Exec(ExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
    OldExePath := ExpandConstant('{localappdata}\Programs\Smooth U\Smooth U.exe');
    if FileExists(OldExePath) then
    begin
      Exec(OldExePath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    end;
    // Remove legacy built-in and Smooth U uninstall entries so Installed apps never shows duplicates.
    RegDeleteKeyIncludingSubkeys(HKCU, LegacyUninstallKey);
    RegDeleteKeyIncludingSubkeys(HKCU, OldSmoothUUninstallKey);
    RegDeleteKeyIncludingSubkeys(HKCU, OldSmoothUInnoKey);
    // Migrate legacy Smooth U autostart Run entry to Smooth-I.
    if RegQueryStringValue(HKCU, RunKey, 'Smooth U', ExistingRun) then
    begin
      RegWriteStringValue(HKCU, RunKey, 'Smooth-I', '"' + ExePath + '"');
      RegDeleteValue(HKCU, RunKey, 'Smooth U');
    end
    else if RegQueryStringValue(HKCU, RunKey, 'Smooth-I', ExistingRun) then
    begin
      RegWriteStringValue(HKCU, RunKey, 'Smooth-I', '"' + ExePath + '"');
    end;
    OldShortcut := ExpandConstant('{userprograms}\Smooth U.lnk');
    if FileExists(OldShortcut) then
    begin
      DeleteFile(OldShortcut);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    DataDir := ExpandConstant('{localappdata}\Smooth-I');
    if DirExists(DataDir) then
    begin
      if MsgBox('Delete your Smooth-I settings, notes, and lists too?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(DataDir, True, True, True);
      end;
    end;
  end;
end;
