#ifndef AppVersion
  #error AppVersion must be supplied by scripts/package.ps1
#endif

[Setup]
AppId={{A079C09B-91A4-4792-A0D8-2923870D7490}
AppName=fliQ
AppVersion={#AppVersion}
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
CloseApplications=force
CloseApplicationsFilter=fliqw.exe
RestartApplications=no
ChangesAssociations=yes

[Files]
Source: "..\target\release\fliq.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\fliqw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\fliQ"; Filename: "{app}\fliqw.exe"; WorkingDir: "{app}"; AppUserModelID: "fliQ.fliQ"

[Run]
Filename: "{app}\fliq.exe"; Parameters: "register"; Flags: runhidden waituntilterminated

[UninstallRun]
Filename: "{app}\fliq.exe"; Parameters: "unregister"; Flags: runhidden waituntilterminated; RunOnceId: "fliQ.Unregister"
