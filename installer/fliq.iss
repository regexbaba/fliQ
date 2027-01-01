#ifndef AppVersion
  #error AppVersion must be supplied by scripts/package.ps1
#endif

; The numeric version fields take no "-beta.9" suffix.
#define Suffix Pos("-", AppVersion)
#define NumericVersion Suffix ? Copy(AppVersion, 1, Suffix - 1) : AppVersion

[Setup]
AppId={{A079C09B-91A4-4792-A0D8-2923870D7490}
AppName=fliQ
AppVersion={#AppVersion}
VersionInfoProductName=fliQ
VersionInfoDescription=fliQ Setup
VersionInfoCompany=fliQ contributors
VersionInfoCopyright=Copyright (c) 2026-2027 fliQ contributors
VersionInfoVersion={#NumericVersion}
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
; Follows the Windows display language, English when there is no translation.
ShowLanguageDialog=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Messages]
#ifdef ShellPackage
en.FinishedLabel=[name] is ready. Right-click a file in File Explorer and choose fliQ.
tr.FinishedLabel=[name] hazır. Dosya Gezgini'nde bir dosyaya sağ tıklayıp fliQ'i seçin.
#else
en.FinishedLabel=[name] is ready. Right-click a file in File Explorer and choose fliQ. On Windows 11, press Shift+F10 or choose Show more options first.
tr.FinishedLabel=[name] hazır. Dosya Gezgini'nde bir dosyaya sağ tıklayıp fliQ'i seçin. Windows 11'de önce Shift+F10'a basın veya Daha fazla seçenek göster'i seçin.
#endif

[CustomMessages]
en.OpenApp=Open fliQ
tr.OpenApp=fliQ'i aç
en.DeleteSettings=Delete fliQ settings and usage counts from %1?
tr.DeleteSettings=%1 klasöründeki fliQ ayarları ve kullanım sayıları silinsin mi?
en.DeleteHistory=Delete operation history and undo records from %1? Converted files and backups will be kept.
tr.DeleteHistory=%1 klasöründeki işlem geçmişi ve geri alma kayıtları silinsin mi? Dönüştürülen dosyalar ve yedekler korunur.
en.DeleteTools=Delete the optional tools (FFmpeg and PDFium) downloaded to %1?
en.DeleteLogs=Delete fliQ diagnostic logs from %1?
tr.DeleteTools=%1 klasörüne indirilen isteğe bağlı araçlar (FFmpeg ve PDFium) silinsin mi?
tr.DeleteLogs=%1 klasöründeki fliQ tanılama günlükleri silinsin mi?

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
Source: "..\assets\custom-window.png"; DestDir: "{app}\assets"; Flags: ignoreversion
Source: "..\assets\resize-window.png"; DestDir: "{app}\assets"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\fliQ"; Filename: "{app}\fliq-settings.exe"; WorkingDir: "{app}"; AppUserModelID: "fliQ.fliQ"

[Run]
Filename: "{app}\fliq.exe"; Parameters: "register"; Flags: runhidden waituntilterminated
#ifdef ShellPackage
Filename: "{sys}\WindowsPowerShell\v1.0\powershell.exe"; Parameters: "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ""{app}\register-shell.ps1"" -InstallDir ""{app}"""; MinVersion: 10.0.22000; Flags: runhidden waituntilterminated
#endif
Filename: "{app}\fliq-settings.exe"; WorkingDir: "{app}"; Description: "{cm:OpenApp}"; Flags: postinstall nowait skipifsilent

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
  ConfigDir, LocalDir, Logs, Activity, WindowData: String;
begin
  if (Step <> usPostUninstall) or UninstallSilent then Exit;
  ConfigDir := ExpandConstant('{userappdata}\fliQ');
  LocalDir := ExpandConstant('{localappdata}\fliQ');
  Logs := LocalDir + '\logs';
  Activity := LocalDir + '\activity';
  WindowData := ExpandConstant('{localappdata}\io.github.regexbaba.fliq.settings');
  if PlainDirectory(ConfigDir) then
    if MsgBox(FmtMessage(CustomMessage('DeleteSettings'), [ConfigDir]), mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(ConfigDir + '\config.toml');
      DeleteFile(ConfigDir + '\updates.json');
      DeleteFile(ConfigDir + '\usage.json');
      DeleteFile(ConfigDir + '\usage.lock');
      RemoveDir(ConfigDir);
      { Browser cache of the Settings window. }
      if PlainDirectory(WindowData) then DelTree(WindowData, True, True, True);
    end;
  if PlainDirectory(LocalDir) and PlainDirectory(Activity) then
    if MsgBox(FmtMessage(CustomMessage('DeleteHistory'), [Activity]), mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(Activity + '\history.json');
      DeleteFile(Activity + '\activity.lock');
      { Unfinished requests of a worker that was closed. }
      DelTree(Activity + '\queue-*', False, True, False);
      RemoveDir(Activity);
    end;
  if PlainDirectory(LocalDir) and PlainDirectory(Logs) then
    if MsgBox(FmtMessage(CustomMessage('DeleteLogs'), [Logs]), mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(Logs + '\fliq.log');
      DeleteFile(Logs + '\fliq.log.1');
      DeleteFile(Logs + '\fliq.log.2');
      DeleteFile(Logs + '\fliq.lock');
      RemoveDir(Logs);
    end;
  if not PlainDirectory(LocalDir) then Exit;
  if PlainDirectory(LocalDir + '\ffmpeg') or PlainDirectory(LocalDir + '\pdfium') then
    if MsgBox(FmtMessage(CustomMessage('DeleteTools'), [LocalDir]), mbConfirmation,
        MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      if PlainDirectory(LocalDir + '\ffmpeg') then DelTree(LocalDir + '\ffmpeg', True, True, True);
      if PlainDirectory(LocalDir + '\pdfium') then DelTree(LocalDir + '\pdfium', True, True, True);
    end;
  { Links in old notifications. They stop working without fliQ. }
  if PlainDirectory(LocalDir + '\actions') then DelTree(LocalDir + '\actions', True, True, True);
  RemoveDir(LocalDir);
end;
