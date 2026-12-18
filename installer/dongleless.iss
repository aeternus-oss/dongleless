; Dongleless setup. Needs Inno Setup 7 (fetched by fetch-innosetup.ps1).
; Built by .github/workflows/build.yml after `cargo build --release`:
;   ISCC.exe /DAppVersion=<version> installer\dongleless.iss
; It installs for the current user only, without administrator rights, and uses the messages
; that ship with Inno Setup, the vendored Languages\Romanian.isl and its own [CustomMessages].
; Languages\Romanian.isl is the unofficial translation from
; https://github.com/jrsoftware/issrc/blob/is-7_1_1/Files/Languages/Unofficial/Romanian.isl
; (SHA-256 0da808af7190f59a72b1ef41e071e43ee33029492ae9a3629f7d99e2d48f6073), kept byte for byte.

#define AppName "Dongleless"
#define AppExe "Dongleless.exe"
#ifndef AppVersion
  #error AppVersion is missing: build with ISCC.exe /DAppVersion=<version> installer\dongleless.iss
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
; The folder page shows on the first install only; an upgrade keeps the installed folder.
DisableDirPage=auto
DisableProgramGroupPage=yes
SetupArchitecture=x64
; Windows 10 or later on x64 only; Inno Setup tells the user when Windows does not qualify.
MinVersion=10.0
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
WizardStyle=modern
; The language list always shows, preselecting the Windows match or, on an upgrade, the previous
; pick, which [Registry] saves as the tray's Language choice.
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
SetupIconFile=..\assets\dongleless.ico
; Release builds with Authenticode pass /DSignTool=<name> and /S<name>=<command> to ISCC
; (docs/signing.md); every other build stays unsigned.
#ifdef SignTool
SignTool={#SignTool}
SignedUninstaller=yes
#endif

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

[CustomMessages]
en.OldInstallRemains=Dongleless 0.4 or earlier is still installed in %1, because its uninstaller was cancelled or did not start.%n%nOpen Settings > Apps > Installed apps, uninstall the older Dongleless there (Windows asks for an administrator), then run this setup again.
es.OldInstallRemains=Dongleless 0.4 o anterior sigue instalado en %1, porque su desinstalador se canceló o no se inició.%n%nAbre Configuración > Aplicaciones > Aplicaciones instaladas, desinstala ahí el Dongleless anterior (Windows pide un administrador) y vuelve a ejecutar este instalador.
pt_BR.OldInstallRemains=O Dongleless 0.4 ou anterior ainda está instalado em %1, porque o desinstalador dele foi cancelado ou não abriu.%n%nAbra Configurações > Aplicativos > Aplicativos instalados, desinstale ali o Dongleless antigo (o Windows pede um administrador) e execute este instalador de novo.
ru.OldInstallRemains=Dongleless 0.4 или более ранней версии всё ещё установлен в %1: его программа удаления была отменена или не запустилась.%n%nОткройте Параметры > Приложения > Установленные приложения, удалите там старый Dongleless (Windows запросит права администратора) и снова запустите эту программу установки.
fr.OldInstallRemains=Dongleless 0.4 ou antérieur est toujours installé dans %1, car son programme de désinstallation a été annulé ou ne s'est pas lancé.%n%nOuvrez Paramètres > Applications > Applications installées, désinstallez-y l'ancien Dongleless (Windows demande un administrateur), puis relancez ce programme d'installation.
de.OldInstallRemains=Dongleless 0.4 oder älter ist noch in %1 installiert, weil sein Deinstallationsprogramm abgebrochen wurde oder nicht startete.%n%nÖffnen Sie Einstellungen > Apps > Installierte Apps, deinstallieren Sie dort das ältere Dongleless (Windows fragt nach einem Administrator) und starten Sie dieses Setup erneut.
ja.OldInstallRemains=Dongleless 0.4 以前が %1 にまだインストールされています。アンインストーラーがキャンセルされたか、起動しませんでした。%n%n設定 > アプリ > インストールされているアプリ を開き、古い Dongleless をアンインストールしてから (Windows が管理者を求めます)、このセットアップをもう一度実行してください。
it.OldInstallRemains=Dongleless 0.4 o precedente è ancora installato in %1, perché il suo programma di disinstallazione è stato annullato o non si è avviato.%n%nApri Impostazioni > App > App installate, disinstalla lì il vecchio Dongleless (Windows chiede un amministratore), poi esegui di nuovo questa installazione.
pl.OldInstallRemains=Dongleless 0.4 lub starszy jest nadal zainstalowany w %1, ponieważ jego deinstalator został anulowany lub się nie uruchomił.%n%nOtwórz Ustawienia > Aplikacje > Zainstalowane aplikacje, odinstaluj tam starszy Dongleless (Windows poprosi o administratora), a potem uruchom ten instalator ponownie.
ko.OldInstallRemains=Dongleless 0.4 이하 버전이 아직 %1에 설치되어 있습니다. 제거 프로그램이 취소되었거나 실행되지 않았습니다.%n%n설정 > 앱 > 설치된 앱 을 열어 이전 Dongleless를 제거한 다음(Windows가 관리자를 요청합니다) 이 설치 프로그램을 다시 실행하세요.
zh_Hans.OldInstallRemains=Dongleless 0.4 或更早版本仍安装在 %1 中，因为它的卸载程序被取消或未能启动。%n%n请打开 设置 > 应用 > 已安装的应用，在那里卸载旧版 Dongleless（Windows 会要求管理员权限），然后重新运行此安装程序。
ro.OldInstallRemains=Dongleless 0.4 sau mai vechi este încă instalat în %1, deoarece programul său de dezinstalare a fost anulat sau nu a pornit.%n%nDeschide Setări > Aplicații > Aplicații instalate, dezinstalează acolo Dongleless cel vechi (Windows cere un administrator), apoi rulează din nou acest program de instalare.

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
; The Language choice the tray reads: the Inno name of the picked language (es, pt_BR). A
; silent update leaves it as it is. The uninstaller removes it and the key when empty: the
; second entry writes nothing and only records that, also for copies installed silently.
Root: HKCU; Subkey: "Software\Dongleless"; ValueType: string; ValueName: "Language"; ValueData: "{language}"; Flags: uninsdeletevalue uninsdeletekeyifempty; Check: not WizardSilent
Root: HKCU; Subkey: "Software\Dongleless"; ValueType: none; ValueName: "Language"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
; An interactive install offers to open Dongleless with its welcome window; an update, which the
; tray runs silently, starts the tray again without it.
Filename: "{app}\{#AppExe}"; Parameters: "tray --welcome"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExe}"; Parameters: "tray"; Flags: nowait; Check: WizardSilent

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
    Result := FmtMessage(CustomMessage('OldInstallRemains'), [Folder]);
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

{ Before the uninstaller removes any file, the tray quits, which also closes a Lovense Connect
  left with a debugging port, and the uninstaller waits until it has exited.
  %LOCALAPPDATA%\Dongleless, the data folder, is never touched. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    QuitRunningCopy;
end;
