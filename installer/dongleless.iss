; Dongleless installer. Needs Inno Setup 7 (installed by fetch-innosetup.ps1).
; Built by .github/workflows/build.yml after PyInstaller.
; Signing is opt-in: pass /DSignToolName=<name> and /S<name>=<command> to ISCC.

#define AppName "Dongleless"
#define AppExe "Dongleless.exe"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef ProgramDir
  #define ProgramDir "..\dist\Dongleless"
#endif
#define Com0comFolder "{commonpf64}\com0com"
#define StateKey "Software\Dongleless"
#define ConnectExe "Lovense_Connect.exe"
#ifndef LicensesDir
  #define LicensesDir "..\build\licenses"
#endif

[Setup]
AppId={{6C1E0A4B-5F0E-4C59-9E7A-3D1D2F8A7C10}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Dongleless contributors
AppPublisherURL=https://github.com/aeternus-oss/dongleless
DefaultDirName={autopf}\{#AppName}
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
SetupArchitecture=x64
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
WizardStyle=modern
ShowLanguageDialog=yes
UsePreviousLanguage=yes
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
SetupLogging=yes
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Dongleless-Setup-{#AppVersion}
#ifdef SignToolName
SignTool={#SignToolName}
SignedUninstaller=yes
#endif

#include "messages.iss"

[Files]
Source: "{#ProgramDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#LicensesDir}\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; DestName: "THIRD_PARTY_NOTICES.txt"; Flags: ignoreversion

[InstallDelete]
Type: filesandordirs; Name: "{app}\com0com"
Type: files; Name: "{app}\licenses\pyserial.txt"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue
Root: HKLM; Subkey: "{#StateKey}"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
function SetEnvironmentVariable(Name, Value: String): Boolean;
  external 'SetEnvironmentVariableW@kernel32.dll stdcall';

{ Connect may hold the other end of the old port pair and still listens for a
  debugger, so it is closed before com0com goes, as Quit in the tray does. }
procedure CloseConnect;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /T /IM {#ConnectExe}', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode);
end;

procedure StopRunningCopies;
var
  ResultCode: Integer;
begin
  { Every user's copy: its files are about to be replaced. }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode);
end;

{ A new folder with an unpredictable name that only administrators can write:
  the elevated com0com uninstaller loads DLLs from its temporary folder. }
function CreatePrivateTemp(var Folder: String): Boolean;
var
  ResultCode: Integer;
begin
  Folder := ExpandConstant('{win}\Temp\{#AppName}-') +
    IntToStr(Random(1000000000)) + '-' + IntToStr(Random(1000000000));
  Result := CreateDir(Folder) and
    Exec(ExpandConstant('{sys}\icacls.exe'),
      '"' + Folder + '" /inheritance:r /grant:r *S-1-5-32-544:(OI)(CI)F *S-1-5-18:(OI)(CI)F',
      '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and
    (ResultCode = 0);
end;

{ com0com's uninstaller is an ANSI NSIS program: a temporary folder whose path
  has characters outside the code page (some user names) breaks it, so it runs
  with an ASCII temporary folder. }
function ExecWithAsciiTemp(const FileName, Params: String; var ResultCode: Integer): Boolean;
var
  AsciiTemp, OldTemp, OldTmp: String;
begin
  if not CreatePrivateTemp(AsciiTemp) then
  begin
    Log('Could not create a private temporary folder: ' + AsciiTemp);
    ResultCode := -1;
    Result := False;
    Exit;
  end;
  OldTemp := GetEnv('TEMP');
  OldTmp := GetEnv('TMP');
  SetEnvironmentVariable('TEMP', AsciiTemp);
  SetEnvironmentVariable('TMP', AsciiTemp);
  try
    Result := Exec(FileName, Params, ExtractFileDir(FileName), SW_SHOW,
      ewWaitUntilTerminated, ResultCode);
  finally
    SetEnvironmentVariable('TEMP', OldTemp);
    SetEnvironmentVariable('TMP', OldTmp);
    DelTree(AsciiTemp, True, True, True);
  end;
end;

{ Only the 0.2 installers wrote this mark, and only when they installed com0com
  themselves: any other com0com is left alone. }
function InstalledCom0comHere: Boolean;
var
  InstalledBy: String;
begin
  Result := RegQueryStringValue(HKLM, '{#StateKey}', 'Com0comInstalledBy', InstalledBy) and
    (InstalledBy = '{#AppName}');
end;

{ com0com's own uninstaller removes every port pair and the driver. A missing
  uninstaller counts as removed: there is nothing left to run. }
function UninstallCom0com(var ResultCode: Integer): Boolean;
var
  Folder: String;
begin
  ResultCode := 0;
  if not RegQueryStringValue(HKLM, '{#StateKey}', 'Com0comFolder', Folder) then
    Folder := ExpandConstant('{#Com0comFolder}');
  if not FileExists(Folder + '\uninstall.exe') then
  begin
    Log('com0com uninstaller not found in ' + Folder);
    Result := True;
    Exit;
  end;
  Log('Uninstalling com0com from ' + Folder);
  { _?= makes the NSIS uninstaller run in place and wait. }
  if not ExecWithAsciiTemp(Folder + '\uninstall.exe', '/S _?=' + Folder, ResultCode) then
    ResultCode := -1;
  Result := (ResultCode = 0);
  if Result then
    DelTree(Folder, True, True, True)
  else
    Log('com0com uninstaller failed with code ' + IntToStr(ResultCode));
end;

procedure RemoveOldDriver;
var
  ResultCode: Integer;
begin
  CloseConnect;
  if UninstallCom0com(ResultCode) then
  begin
    RegDeleteValue(HKLM, '{#StateKey}', 'Com0comInstalledBy');
    RegDeleteValue(HKLM, '{#StateKey}', 'Com0comFolder');
  end
  else
    SuppressibleMsgBox(FmtMessage(CustomMessage('OldDriverRemovalFailed'), [IntToStr(ResultCode),
      ExpandConstant('{log}')]), mbInformation, MB_OK, IDOK);
end;

procedure DeleteOldPortList;
begin
  DeleteFile(ExpandConstant('{commonappdata}\{#AppName}\ports.json'));
  RemoveDir(ExpandConstant('{commonappdata}\{#AppName}'));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningCopies;
  if InstalledCom0comHere then
    RemoveOldDriver;
  DeleteOldPortList;
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
begin
  if CurUninstallStep = usUninstall then
  begin
    StopRunningCopies;
    CloseConnect;
    if InstalledCom0comHere then
      UninstallCom0com(ResultCode);
    DeleteOldPortList;
  end;
end;
