#ifndef AppVersion
  #error AppVersion must be supplied by scripts/package.ps1
#endif

[Setup]
AppId={{A079C09B-91A4-4792-A0D8-2923870D7490}
AppName=fliQ
AppVersion={#AppVersion}
VersionInfoProductName=fliQ
VersionInfoDescription=fliQ Setup
VersionInfoProductTextVersion={#AppVersion}
VersionInfoTextVersion={#AppVersion}
#ifdef ProductionSigning
SignTool=fliq
SignedUninstaller=yes
#endif
AppPublisher=fliQ contributors
AppPublisherURL=https://github.com/regexbaba/fliQ
DefaultDirName={localappdata}\Programs\fliQ
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UsePreviousAppDir=yes
DisableProgramGroupPage=yes
SetupIconFile=..\assets\fliq.ico
UninstallDisplayIcon={app}\fliqw.exe
OutputDir=..\dist
OutputBaseFilename=fliq-{#AppVersion}-setup-x64
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
CloseApplicationsFilter=fliqw.exe,fliq-settings.exe,fliq_shell.dll
RestartApplications=no
ChangesAssociations=yes

[Files]
#ifdef ShellPackage
Source: "..\target\release\fliq_shell.dll"; DestDir: "{app}"; MinVersion: 10.0.22000; Flags: ignoreversion
Source: "{#ShellPackage}"; DestDir: "{app}"; DestName: "fliQ.msix"; MinVersion: 10.0.22000; Flags: ignoreversion
Source: "..\scripts\register-shell.ps1"; DestDir: "{app}"; MinVersion: 10.0.22000; Flags: ignoreversion
#endif
Source: "..\target\release\fliq.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\fliqw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\fliq-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\fliq-light.svg"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "..\assets\fliq-dark.svg"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "..\assets\windows-explorer-webp-to-png.gif"; DestDir: "{app}\assets"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\fliQ"; Filename: "{app}\fliq-settings.exe"; WorkingDir: "{app}"; AppUserModelID: "fliQ.fliQ"

[Run]
Filename: "{app}\fliq.exe"; Parameters: "register"; Flags: runhidden waituntilterminated
#ifdef ShellPackage
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ""{app}\register-shell.ps1"" -InstallDir ""{app}"""; MinVersion: 10.0.22000; Flags: runhidden waituntilterminated
#endif
Filename: "{sys}\notepad.exe"; Parameters: """{app}\README.md"""; Description: "Open README after setup"; Flags: postinstall unchecked nowait skipifsilent

[UninstallRun]
#ifdef ShellPackage
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ""{app}\register-shell.ps1"" -InstallDir ""{app}"" -Unregister"; MinVersion: 10.0.22000; Flags: runhidden waituntilterminated; RunOnceId: "fliQ.UnregisterShell"
#endif
Filename: "{app}\fliq.exe"; Parameters: "unregister"; Flags: runhidden waituntilterminated; RunOnceId: "fliQ.Unregister"

[Code]
function PlainDirectory(const Path: String): Boolean;
var
  Info: TFindRec;
begin
  Result := False;
  if FindFirst(Path, Info) then
  begin
    Result := ((Info.Attributes and $10) <> 0) and ((Info.Attributes and $400) = 0);
    FindClose(Info);
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  ConfigDir, LocalDir, Logs, Activity: String;
begin
  if (Step <> usPostUninstall) or UninstallSilent then Exit;
  ConfigDir := ExpandConstant('{userappdata}\fliQ');
  LocalDir := ExpandConstant('{localappdata}\fliQ');
  Logs := LocalDir + '\logs';
  Activity := LocalDir + '\activity';
  if PlainDirectory(ConfigDir) then
    if MsgBox('Delete fliQ settings and usage counts from ' + ConfigDir + '?', mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(ConfigDir + '\config.toml');
      DeleteFile(ConfigDir + '\updates.json');
      DeleteFile(ConfigDir + '\usage.json');
      DeleteFile(ConfigDir + '\usage.lock');
      RemoveDir(ConfigDir);
    end;
  if PlainDirectory(LocalDir) and PlainDirectory(Activity) then
    if MsgBox('Delete operation history and undo records from ' + Activity +
        '? Converted files and backups will be kept.', mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(Activity + '\history.json');
      DeleteFile(Activity + '\activity.lock');
      RemoveDir(Activity);
    end;
  if PlainDirectory(LocalDir) and PlainDirectory(Logs) then
    if MsgBox('Delete fliQ diagnostic logs from ' + Logs + '?', mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(Logs + '\fliq.log');
      DeleteFile(Logs + '\fliq.log.1');
      DeleteFile(Logs + '\fliq.log.2');
      DeleteFile(Logs + '\fliq.lock');
      RemoveDir(Logs);
    end;
end;
