; Dongleless installer. Needs Inno Setup 6.3 or later.
; Built by .github/workflows/build.yml after PyInstaller and fetch-com0com.ps1.

#define AppName "Dongleless"
#define AppExe "Dongleless.exe"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef ProgramDir
  #define ProgramDir "..\dist\Dongleless"
#endif
#ifndef Com0comDir
  #define Com0comDir "..\build\com0com"
#endif
#define Com0comFolder "{commonpf64}\com0com"
#define StateKey "Software\Dongleless"
#define DriverBlockedExitCode 3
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
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
WizardStyle=modern
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
SetupLogging=yes
Compression=lzma2
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=Dongleless-Setup-{#AppVersion}

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[CustomMessages]
en.Com0comFailed=The com0com driver could not be installed (code %1). Dongleless cannot work without it.%n%nRun this installer again. If it fails again, report the problem and attach this file:%n%2
es.Com0comFailed=No se pudo instalar el controlador com0com (código %1). Dongleless no funciona sin él.%n%nEjecute este instalador otra vez. Si vuelve a fallar, informe el problema y adjunte este archivo:%n%2
en.DriverBlocked=Windows blocked the com0com driver that Dongleless needs, so Dongleless cannot work on this PC.%n%nDongleless stays installed and its icon next to the clock will say so. You can uninstall it from Settings > Apps > Installed apps.
es.DriverBlocked=Windows bloqueó el controlador com0com que Dongleless necesita, así que Dongleless no puede funcionar en este equipo.%n%nDongleless queda instalado y su icono junto al reloj lo indicará. Puede desinstalarlo desde Configuración > Aplicaciones > Aplicaciones instaladas.
en.PortSetupFailed=Dongleless could not create its virtual ports (code %1).%n%nRestart the PC and run this installer again. If it still fails, report the problem and attach this file:%n%2
es.PortSetupFailed=Dongleless no pudo crear sus puertos virtuales (código %1).%n%nReinicie el equipo y ejecute este instalador otra vez. Si sigue fallando, informe el problema y adjunte este archivo:%n%2
en.PortRemovalFailed=Dongleless could not remove its virtual ports (code %1). The rest of the uninstall continues.
es.PortRemovalFailed=Dongleless no pudo quitar sus puertos virtuales (código %1). El resto de la desinstalación continúa.
en.StartAfterInstall=Start Dongleless now
es.StartAfterInstall=Iniciar Dongleless ahora

[Files]
Source: "{#ProgramDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#LicensesDir}\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#Com0comDir}\setup.exe"; DestDir: "{app}\com0com"; DestName: "com0com-setup.exe"; Flags: ignoreversion
Source: "{#Com0comDir}\ReadMe.txt"; DestDir: "{app}\com0com"; Flags: ignoreversion
Source: "{#Com0comDir}\ReadMe1st.txt"; DestDir: "{app}\com0com"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; DestName: "THIRD_PARTY_NOTICES.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"

[Registry]
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue
Root: HKLM; Subkey: "{#StateKey}"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:StartAfterInstall}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
function SetEnvironmentVariable(Name, Value: String): Boolean;
  external 'SetEnvironmentVariableW@kernel32.dll stdcall';

function Com0comPresent: Boolean;
begin
  { The places dongleless/ports.py looks for setupc.exe, and the key com0com's
    own (32-bit) installer writes wherever it was installed. }
  Result := FileExists(ExpandConstant('{commonpf32}\com0com\setupc.exe')) or
    FileExists(ExpandConstant('{commonpf64}\com0com\setupc.exe')) or
    RegValueExists(HKLM32, 'Software\com0com', 'Install_Dir');
end;

{ Connect holds the other end of the port pair and still listens for a debugger,
  so it is closed before the pair goes, as Quit in the tray does. }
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
  { Every user's copy: the program holds the port open. }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode);
end;

{ A new folder with an unpredictable name that only administrators can write:
  the elevated com0com setup loads DLLs from its temporary folder. }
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

{ com0com's setup is an ANSI NSIS program: a temporary folder whose path has
  characters outside the code page (some user names) breaks it, so it runs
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

function InstallCom0com: Boolean;
var
  Folder: String;
  ResultCode: Integer;
begin
  Folder := ExpandConstant('{#Com0comFolder}');
  Log('Installing com0com into ' + Folder);
  { /D must come last and stay unquoted, even with spaces. }
  if not ExecWithAsciiTemp(ExpandConstant('{app}\com0com\com0com-setup.exe'),
    '/S /D=' + Folder, ResultCode) then
    ResultCode := -1;
  Result := (ResultCode = 0) and Com0comPresent;
  if Result then
  begin
    RegWriteStringValue(HKLM, '{#StateKey}', 'Com0comInstalledBy', '{#AppName}');
    RegWriteStringValue(HKLM, '{#StateKey}', 'Com0comFolder', Folder);
  end
  else
    SuppressibleMsgBox(FmtMessage(CustomMessage('Com0comFailed'), [IntToStr(ResultCode),
      ExpandConstant('{log}')]), mbError, MB_OK, IDOK);
end;

procedure CreatePortPair;
var
  ResultCode: Integer;
begin
  if not Exec(ExpandConstant('{app}\{#AppExe}'), 'setup install', ExpandConstant('{app}'),
    SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    ResultCode := -1;
  Log('Port setup exit code: ' + IntToStr(ResultCode));
  if ResultCode = {#DriverBlockedExitCode} then
    SuppressibleMsgBox(CustomMessage('DriverBlocked'), mbError, MB_OK, IDOK)
  else if ResultCode <> 0 then
    SuppressibleMsgBox(FmtMessage(CustomMessage('PortSetupFailed'), [IntToStr(ResultCode),
      ExpandConstant('{log}')]), mbError, MB_OK, IDOK);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopRunningCopies;
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if Com0comPresent then
      Log('com0com is already installed; leaving it as it is')
    else if not InstallCom0com then
      Exit;
    CreatePortPair;
  end;
end;

function InstalledCom0comHere: Boolean;
var
  InstalledBy: String;
begin
  Result := RegQueryStringValue(HKLM, '{#StateKey}', 'Com0comInstalledBy', InstalledBy) and
    (InstalledBy = '{#AppName}');
end;

procedure UninstallCom0com;
var
  Folder: String;
  ResultCode: Integer;
begin
  if not RegQueryStringValue(HKLM, '{#StateKey}', 'Com0comFolder', Folder) then
    Folder := ExpandConstant('{#Com0comFolder}');
  if not FileExists(Folder + '\uninstall.exe') then
  begin
    Log('com0com uninstaller not found in ' + Folder);
    Exit;
  end;
  Log('Uninstalling com0com from ' + Folder);
  { _?= makes the NSIS uninstaller run in place and wait. }
  if ExecWithAsciiTemp(Folder + '\uninstall.exe', '/S _?=' + Folder, ResultCode) and
    (ResultCode = 0) then
    DelTree(Folder, True, True, True)
  else
    Log('com0com uninstaller failed with code ' + IntToStr(ResultCode));
end;

procedure RemovePortPair;
var
  ResultCode: Integer;
begin
  if not Exec(ExpandConstant('{app}\{#AppExe}'), 'setup uninstall', ExpandConstant('{app}'),
    SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    ResultCode := -1;
  Log('Port removal exit code: ' + IntToStr(ResultCode));
  if ResultCode <> 0 then
    SuppressibleMsgBox(FmtMessage(CustomMessage('PortRemovalFailed'), [IntToStr(ResultCode)]),
      mbInformation, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopRunningCopies;
    CloseConnect;
    RemovePortPair;
    if InstalledCom0comHere then
      UninstallCom0com;
  end;
end;
