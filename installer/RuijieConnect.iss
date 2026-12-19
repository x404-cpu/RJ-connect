#if Ver < EncodeVer(6, 5, 0) || Ver >= EncodeVer(7, 0, 0)
  #error Inno Setup 6.5 through 6.x is required
#endif
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{CDB1C6D1-7805-45ED-B42D-B2BD34CDAB57}
AppName=Ruijie Connect
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
AppPublisher=x404-cpu
AppPublisherURL=https://github.com/x404-cpu/RJ-connect
AppUpdatesURL=https://github.com/x404-cpu/RJ-connect/releases
AppSupportURL=https://github.com/x404-cpu/RJ-connect/issues
DefaultDirName={autopf}\Ruijie Connect
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.18362
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename=RuijieConnect-Setup-x64-{#AppVersion}
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\RuijieConnect.exe
CloseApplications=no
RestartApplications=no

[Languages]
Name: "zhcn"; MessagesFile: "ChineseSimplified.isl"

[Tasks]
Name: "startup"; Description: "登录 Windows 后自动启动并隐藏到托盘"
Name: "desktopicon"; Description: "创建桌面快捷方式"; Flags: unchecked

[Files]
Source: "..\target\release\RuijieConnect.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\rj-daemon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\native\jmusupplicant\LICENSE"; DestDir: "{app}\jmusupplicant"
Source: "..\native\jmusupplicant\NOTICE"; DestDir: "{app}\jmusupplicant"
Source: "Inno-LICENSE.txt"; DestDir: "{app}"

[InstallDelete]
Type: files; Name: "{app}\jmu-daemon.exe"

[Icons]
Name: "{commonprograms}\Ruijie Connect"; Filename: "{app}\RuijieConnect.exe"
Name: "{commondesktop}\Ruijie Connect"; Filename: "{app}\RuijieConnect.exe"; Tasks: desktopicon

[Registry]
Root: HKLM64; Subkey: "Software\Ruijie Connect"; ValueType: string; ValueName: "OwnerSid"; ValueData: "{code:InstallationOwner}"; Flags: uninsdeletevalue uninsdeletekeyifempty

[Run]
Filename: "{app}\RuijieConnect.exe"; Parameters: "--tray"; Description: "启动 Ruijie Connect 并隐藏到托盘"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
#include "desktop-user.iss"
#include "npcap.iss"

var
  OwnerSid: String;

function InstallationOwner(Param: String): String;
begin
  Result := OwnerSid;
end;

function TrustedAppDirectory: Boolean;
var
  AppDir: String;
begin
  AppDir := ExpandConstant('{app}');
  Result := (CompareText(AppDir, ExpandConstant('{autopf}\Ruijie Connect')) = 0) and
    (not DirExists(AppDir) or PlainDirectory(AppDir));
end;

function DaemonCommand(const Params: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{app}\rj-daemon.exe'), Params, ExpandConstant('{app}'),
                 SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function StopPrevious: Boolean;
var
  Client: String;
  Code, I: Integer;
begin
  Result := False;
  Client := ExpandConstant('{app}\RuijieConnect.exe');
  if FileExists(Client) then begin
    if IsUninstaller then begin
      if not Exec(Client, '--shutdown', ExpandConstant('{app}'), SW_HIDE,
                  ewWaitUntilTerminated, Code) then Exit;
    end else if not ExecAsOriginalUser(Client, '--shutdown', ExpandConstant('{app}'),
                  SW_HIDE, ewWaitUntilTerminated, Code) then Exit;
    if Code <> 0 then Exit;
    for I := 1 to 100 do begin
      if not CheckForMutexes('Local\RuijieConnect.Client') then Break;
      Sleep(100);
    end;
    if CheckForMutexes('Local\RuijieConnect.Client') then Exit;
  end;
  { Upgrade from v0.1.0 before installing the renamed service. }
  if FileExists(ExpandConstant('{app}\jmu-daemon.exe')) then begin
    if not Exec(ExpandConstant('{app}\jmu-daemon.exe'), '--disable-service',
                ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code) then Exit;
    if Code <> 0 then Exit;
  end;
  if FileExists(ExpandConstant('{app}\rj-daemon.exe')) then
    if not DaemonCommand('--disable-service') then Exit;
  Result := True;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Previous: String;
begin
  Result := '为保护认证服务，请使用默认的 Program Files 安装目录。';
  if not TrustedAppDirectory then Exit;
  OwnerSid := LoggedInSid;
  Result := '无法识别当前桌面用户。请登录 Windows 桌面后重试。';
  if Pos('S-1-', OwnerSid) <> 1 then Exit;
  if RegQueryStringValue(HKLM64, AppKey, 'OwnerSid', Previous) and (OwnerSid <> Previous) then begin
    Result := '请登录首次安装 Ruijie Connect 的 Windows 账户，再执行升级。';
    Exit;
  end;
  Result := EnsureDriver;
  if Result <> '' then Exit;
  if not StopPrevious then
    Result := '无法停止旧版服务或托盘程序。请退出 Ruijie Connect 后重试。';
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then begin
    if not DaemonCommand('--enable-service ' + OwnerSid) or not ServiceRunning('RjDaemon', False) then
      RaiseException('无法注册或启动认证服务。请检查 Windows 服务权限，再重新运行安装程序。');
    if not ConfigureUser(OwnerSid, WizardIsTaskSelected('startup'), False) then
      SuppressibleMsgBox('认证服务已安装，但未能设置当前账户的开机启动项。',
                        mbError, MB_OK, IDOK);
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  DataDir, Owner: String;
begin
  if Step <> usUninstall then Exit;
  if not TrustedAppDirectory then
    RaiseException('安装目录不符合预期，已停止卸载。');
  if not StopPrevious then
    RaiseException('无法停止托盘程序或认证服务。请退出 Ruijie Connect 后重试。');
  if not RegQueryStringValue(HKLM64, AppKey, 'OwnerSid', Owner) then Exit;
  if not ConfigureUser(Owner, False, True) then
    SuppressibleMsgBox('无法清理原账户的数据和启动项。请在原账户中检查本地应用数据。',
                      mbError, MB_OK, IDOK);
  DataDir := ExpandConstant('{commonappdata}\Ruijie Connect');
  if PlainDirectory(DataDir) and (Pos('S-1-', Owner) = 1) and
     (Pos('\', Owner) = 0) and (Pos('/', Owner) = 0) then begin
    if not RemoveProfile(DataDir + '\' + Owner) then
      SuppressibleMsgBox('部分服务数据未能删除，请检查 ProgramData 中的 Ruijie Connect 目录。',
                        mbError, MB_OK, IDOK);
    RemoveDir(DataDir);
  end;
end;
