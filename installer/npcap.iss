// Npcap remains a separate, user-initiated download from its publisher.
// Before updating the SHA-256 pin, verify the official executable has a
// valid Authenticode signature issued to Nmap Software LLC.
const
  NpcapFile = 'npcap-1.90.exe';
  NpcapUrl = 'https://npcap.com/dist/npcap-1.90.exe';
  NpcapSha256 = '682b57e1c05ef375931975c9d6ded40888f4bfdf9f4b11571e654f962f1199b6';

type
  TServiceStatus = record
    ServiceType, CurrentState, ControlsAccepted, Win32ExitCode,
    ServiceSpecificExitCode, CheckPoint, WaitHint: LongWord;
  end;

var
  DriverPage: TDownloadWizardPage;

function OpenSCManager(Machine, Database, Access: LongWord): LongWord;
  external 'OpenSCManagerW@advapi32.dll stdcall';
function OpenService(Manager: LongWord; Name: String; Access: LongWord): LongWord;
  external 'OpenServiceW@advapi32.dll stdcall';
function QueryServiceStatus(Service: LongWord; var Status: TServiceStatus): Boolean;
  external 'QueryServiceStatus@advapi32.dll stdcall';
function StartService(Service, Count, Args: LongWord): Boolean;
  external 'StartServiceW@advapi32.dll stdcall';
function CloseServiceHandle(Handle: LongWord): Boolean;
  external 'CloseServiceHandle@advapi32.dll stdcall';

function ServiceRunning(const Name: String; AllowStart: Boolean): Boolean;
var
  Manager, Service, Access: LongWord;
  Status: TServiceStatus;
  I: Integer;
begin
  Result := False;
  Manager := OpenSCManager(0, 0, 1);
  if Manager = 0 then Exit;
  try
    Access := 4; { SERVICE_QUERY_STATUS }
    if AllowStart then Access := Access or $10; { SERVICE_START }
    Service := OpenService(Manager, Name, Access);
    if Service = 0 then Exit;
    try
      if not QueryServiceStatus(Service, Status) then Exit;
      if AllowStart and (Status.CurrentState = 1) then StartService(Service, 0, 0);
      for I := 1 to 25 do begin
        if not QueryServiceStatus(Service, Status) then Exit;
        if Status.CurrentState <> 2 then Break;
        Sleep(200);
      end;
      Result := Status.CurrentState = 4;
    finally
      CloseServiceHandle(Service);
    end;
  finally
    CloseServiceHandle(Manager);
  end;
end;

function DriverReady: Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\Npcap\wpcap.dll')) and
            FileExists(ExpandConstant('{sys}\Npcap\Packet.dll')) and
            ServiceRunning('npcap', True);
end;

procedure InitializeWizard;
begin
  DriverPage := CreateDownloadPage('正在从 npcap.com 下载 Npcap',
    '下载后会校验文件并打开 Npcap 官方安装向导。', nil);
end;

function EnsureDriver: String;
var
  ExitCode: Integer;
  Installer: String;
begin
  Result := '';
  if DriverReady then Exit;
  Result := '未检测到可用的 Npcap。请从 https://npcap.com/#download 安装后重试。';
  if WizardSilent then Exit;

  if MsgBox('有线认证需要 Npcap，当前未检测到可用的驱动。' + #13#10#13#10 +
    '是否从 npcap.com 下载 Npcap 1.90，校验后打开官方安装向导？' + #13#10 +
    '安装驱动可能使网络短暂中断。请先阅读 Npcap 许可。' + #13#10 +
    'https://npcap.com/license' + #13#10#13#10 +
    '选择“否”可先自行安装，再返回此处重试。', mbConfirmation, MB_YESNO) <> IDYES then Exit;

  DriverPage.Clear;
  DriverPage.Add(NpcapUrl, NpcapFile, NpcapSha256);
  DriverPage.Show;
  try
    try
      DriverPage.Download;
    except
      Result := 'Npcap 下载或校验失败。' + #13#10 + GetExceptionMessage + #13#10 + Result;
      Exit;
    end;
  finally
    DriverPage.Hide;
  end;

  Installer := ExpandConstant('{tmp}\') + NpcapFile;
  if CompareText(GetSHA256OfFile(Installer), NpcapSha256) <> 0 then Exit;
  if not Exec(Installer, '', ExpandConstant('{tmp}'), SW_SHOWNORMAL,
              ewWaitUntilTerminated, ExitCode) then Exit;
  if DriverReady then Result := ''
  else if ExitCode = 3010 then Result := '请重启 Windows 完成 Npcap 安装，再重新运行本安装程序。';
end;
