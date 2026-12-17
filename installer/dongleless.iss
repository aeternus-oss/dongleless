; Dongleless setup. Needs Inno Setup 7 (fetched by fetch-innosetup.ps1).
; Built by .github/workflows/build.yml after `cargo build --release`:
;   ISCC.exe /DAppVersion=<version> installer\dongleless.iss
; It installs for the current user only, without administrator rights, and uses only the
; messages that ship with Inno Setup plus the vendored Languages\Romanian.isl.
; Languages\Romanian.isl is the unofficial translation from
; https://github.com/jrsoftware/issrc/blob/is-7_1_1/Files/Languages/Unofficial/Romanian.isl
; (SHA-256 0da808af7190f59a72b1ef41e071e43ee33029492ae9a3629f7d99e2d48f6073), kept byte for byte.

#define AppName "Dongleless"
#define AppExe "Dongleless.exe"
#ifndef AppVersion
#define AppVersion "0.5.0"
#endif
#ifndef ProgramExe
#define ProgramExe "..\target\x86_64-pc-windows-msvc\release\Dongleless.exe"
#endif
; The single instance mutex of the tray (src/app.rs INSTANCE_MUTEX).
#define InstanceMutex "Local\Dongleless"
; Dongleless 0.4 and earlier installed per machine under this AppId.
#define OldAppId "{6C1E0A4B-5F0E-4C59-9E7A-3D1D2F8A7C10}"

[Setup]
AppId={{B2B4DAF4-3BEC-4CA7-A395-1020C2DABBB2}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Dongleless contributors
AppPublisherURL=https://github.com/aeternus-oss/dongleless
AppSupportURL=https://github.com/aeternus-oss/dongleless/issues
AppUpdatesURL=https://github.com/aeternus-oss/dongleless/releases
PrivilegesRequired=lowest
DefaultDirName={userpf}\{#AppName}
DisableDirPage=no
DisableProgramGroupPage=yes
SetupArchitecture=x64
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
ShowLanguageDialog=yes
UsePreviousLanguage=yes
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
SetupLogging=yes
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Dongleless-Setup-{#AppVersion}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "pt_BR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "zh_Hans"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "ro"; MessagesFile: "Languages\Romanian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "startwithwindows"; Description: "{cm:AutoStartProgram,{#AppName}}"; GroupDescription: "{cm:AutoStartProgramGroupDescription}"

[Files]
Source: "{#ProgramExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; DestName: "THIRD_PARTY_NOTICES.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: startwithwindows
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "{#AppName}"; Flags: deletevalue; Tasks: not startwithwindows

[Run]
; An interactive install offers to open Dongleless with its welcome window; an update, which the
; tray runs silently, starts the tray again without it.
Filename: "{app}\{#AppExe}"; Parameters: "tray --welcome"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExe}"; Parameters: "tray"; Flags: nowait; Check: WizardSilent

[UninstallRun]
; Quits the tray and closes a Lovense Connect left with a debugging port, before the files go.
; %LOCALAPPDATA%\Dongleless, the data folder, is never touched.
Filename: "{app}\{#AppExe}"; Parameters: "--quit"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "QuitDongleless"

[Code]
const
  OldUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#OldAppId}_is1';
  QuitWaitMilliseconds = 15000;
  QuitPollMilliseconds = 250;

{ The uninstaller and folder of a per machine install by Dongleless 0.4 or earlier. }
function FindOldInstall(var Uninstaller, Folder: String): Boolean;
begin
  Result := RegQueryStringValue(HKLM64, OldUninstallKey, 'UninstallString', Uninstaller) or
    RegQueryStringValue(HKLM32, OldUninstallKey, 'UninstallString', Uninstaller);
  if not Result then
    Exit;
  Uninstaller := RemoveQuotes(Uninstaller);
  if not (RegQueryStringValue(HKLM64, OldUninstallKey, 'InstallLocation', Folder) or
    RegQueryStringValue(HKLM32, OldUninstallKey, 'InstallLocation', Folder)) then
    Folder := ExtractFileDir(Uninstaller);
end;

{ Runs the old uninstaller with its own confirmation and elevation prompt, so that two copies
  never stay installed. Returns the reason the setup stops when the old install remains. }
function RemoveOldInstall: String;
var
  Uninstaller, Folder: String;
  ErrorCode: Integer;
begin
  Result := '';
  if not FindOldInstall(Uninstaller, Folder) then
    Exit;
  Log('Removing the per machine install in ' + Folder + ' with ' + Uninstaller);
  if not ShellExec('', Uninstaller, '', '', SW_SHOWNORMAL, ewWaitUntilTerminated, ErrorCode) then
    Log('The old uninstaller did not start: ' + SysErrorMessage(ErrorCode));
  if FindOldInstall(Uninstaller, Folder) then
  begin
    Log('The per machine install remains in ' + Folder);
    Result := FmtMessage(CustomMessage('UninstallProgram'), ['{#AppName}']) + ':' + #13#10 + Folder;
  end;
end;

{ Asks the installed tray to quit, which also closes a Connect left with a debugging port, then
  waits for its single instance mutex to go, so that no file is in use. }
procedure QuitRunningCopy;
var
  ProgramPath: String;
  ResultCode, Waited: Integer;
begin
  ProgramPath := ExpandConstant('{app}\{#AppExe}');
  if FileExists(ProgramPath) then
  begin
    if not Exec(ProgramPath, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
      Log('Could not run ' + ProgramPath + ' --quit: ' + SysErrorMessage(ResultCode))
    else if ResultCode <> 0 then
      Log(ProgramPath + ' --quit exited with ' + IntToStr(ResultCode));
  end;
  Waited := 0;
  while CheckForMutexes('{#InstanceMutex}') and (Waited < QuitWaitMilliseconds) do
  begin
    Sleep(QuitPollMilliseconds);
    Waited := Waited + QuitPollMilliseconds;
  end;
  if CheckForMutexes('{#InstanceMutex}') then
    Log('Dongleless still runs after ' + IntToStr(QuitWaitMilliseconds) + ' ms');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := RemoveOldInstall;
  if Result = '' then
    QuitRunningCopy;
end;
