; The installer people download: target/Vapor-Setup.exe. scripts/package.mjs fills target/package/Vapor and calls this with the version.
; It installs for one Windows user without administrator rights, so updates need no question from Windows.
; Another Id and Name (/DId=com.gamelauncher.test /DName=VaporTest) make an installer for tests that leaves the real Vapor alone.
#ifndef Id
  #define Id "com.gamelauncher.app"
#endif
#ifndef Name
  #define Name "Vapor"
#endif
; Held by a running Vapor (tauri-plugin-single-instance).
#define Mutex Id + "-sim"

[Setup]
; Never change AppId, Windows would list a second Vapor.
AppId={#Id}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher=bimonator
AppPublisherURL=https://github.com/bimonator/vapor
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex={#Mutex}
CloseApplications=no
ShowLanguageDialog=auto
WizardStyle=modern dynamic
SetupIconFile=..\src-tauri\icons\icon.ico
WizardSmallImageFile=..\src-tauri\icons\icon.png
WizardSmallImageFileDynamicDark=..\src-tauri\icons\icon.png
UninstallDisplayIcon={app}\Vapor.exe
UninstallFilesDir={app}\tools
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target
OutputBaseFilename={#Name}-Setup

[Languages]
Name: en; MessagesFile: compiler:Default.isl
Name: de; MessagesFile: compiler:Languages\German.isl
Name: ptbr; MessagesFile: compiler:Languages\BrazilianPortuguese.isl
Name: pt; MessagesFile: compiler:Languages\Portuguese.isl
Name: es; MessagesFile: compiler:Languages\Spanish.isl
Name: it; MessagesFile: compiler:Languages\Italian.isl

[Tasks]
Name: desktopicon; Description: {cm:CreateDesktopIcon}

[Files]
Source: ..\target\package\Vapor\*; DestDir: {app}; Flags: recursesubdirs ignoreversion

[Icons]
Name: {autoprograms}\{#Name}; Filename: {app}\Vapor.exe
; Not during an update: who deleted the icon does not want it back.
Name: {autodesktop}\{#Name}; Filename: {app}\Vapor.exe; Tasks: desktopicon; Check: not WizardSilent

[Registry]
; "Start with Windows" is set by Vapor itself and has to go with it.
Root: HKCU; Subkey: Software\Microsoft\Windows\CurrentVersion\Run; ValueType: none; ValueName: {#Name}; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: {app}\Vapor.exe; Description: {cm:LaunchProgram,{#Name}}; Flags: nowait postinstall skipifsilent

[Code]
{ Silent means update.rs started this and Vapor is about to close. }
function InitializeSetup: Boolean;
var
  I: Integer;
begin
  if WizardSilent then
    for I := 1 to 60 do
      if CheckForMutexes('{#Mutex}') then Sleep(500);
  Result := True;
end;

{ Without administrator rights some folders are closed. Better said here than in the middle of copying. }
function NextButtonClick(Page: Integer): Boolean;
var
  Dir: String;
begin
  Result := True;
  if Page = wpSelectDir then begin
    Dir := WizardDirValue;
    Result := ForceDirectories(Dir) and SaveStringToFile(Dir + '\.vapor-probe', '', False);
    DeleteFile(Dir + '\.vapor-probe');
    RemoveDir(Dir); { only works while it is empty }
    if not Result then
      MsgBox(FmtMessage(SetupMessage(msgErrorCreatingDir), [Dir]), mbError, MB_OK);
  end;
end;

{ After an update Vapor comes back in any case: the new one, or the old one if something went wrong. }
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if WizardSilent then
    try
      Exec(ExpandConstant('{app}\Vapor.exe'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
    except
    end;
end;
