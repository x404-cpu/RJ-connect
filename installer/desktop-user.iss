// Inno Setup 6 uses a 32-bit script host even in 64-bit installation mode.
// Read the shell token so an alternate administrator used at UAC does not
// become the owner of the campus login or receive the tray startup entry.
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunName = 'RuijieConnect';
  AppKey = 'Software\Ruijie Connect';

function GetShellWindow: HWND;
  external 'GetShellWindow@user32.dll stdcall';
function GetWindowThreadProcessId(Window: HWND; var ProcessId: Cardinal): Cardinal;
  external 'GetWindowThreadProcessId@user32.dll stdcall';
function OpenProcess(Access: Cardinal; Inherit: Boolean; Pid: Cardinal): LongWord;
  external 'OpenProcess@kernel32.dll stdcall';
function OpenProcessToken(Process, Access: LongWord; var Token: LongWord): Boolean;
  external 'OpenProcessToken@advapi32.dll stdcall';
function CloseHandle(Handle: LongWord): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';
function GetTokenInformation(Token, InfoClass, Buffer, Size: LongWord;
  var RequiredSize: LongWord): Boolean;
  external 'GetTokenInformation@advapi32.dll stdcall';
function ConvertSidToStringSid(Sid: LongWord; var Value: LongWord): Boolean;
  external 'ConvertSidToStringSidW@advapi32.dll stdcall';
function LocalAlloc(Flags, Size: LongWord): LongWord;
  external 'LocalAlloc@kernel32.dll stdcall';
function LocalFree(Ptr: LongWord): LongWord;
  external 'LocalFree@kernel32.dll stdcall';
procedure ReadPointer(var Dest: LongWord; Source, Size: LongWord);
  external 'RtlMoveMemory@kernel32.dll stdcall';
function CopyWideString(Dest: String; Source: LongWord; Size: Integer): LongWord;
  external 'lstrcpynW@kernel32.dll stdcall';
function ImpersonateLoggedOnUser(Token: LongWord): Boolean;
  external 'ImpersonateLoggedOnUser@advapi32.dll stdcall';
function RevertToSelf: Boolean;
  external 'RevertToSelf@advapi32.dll stdcall';
function SHGetFolderPath(Window: HWND; Folder: Integer; Token, Flags: LongWord;
  Path: String): Integer;
  external 'SHGetFolderPathW@shell32.dll stdcall';
function GetFileAttributes(Path: String): LongWord;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function ShellToken: LongWord;
var
  Pid, Process, Token: LongWord;
begin
  Result := 0;
  if GetWindowThreadProcessId(GetShellWindow, Pid) = 0 then Exit;
  Process := OpenProcess($1000, False, Pid); { PROCESS_QUERY_LIMITED_INFORMATION }
  if Process = 0 then Exit;
  try
    if OpenProcessToken(Process, $A, Token) then { TOKEN_QUERY | TOKEN_DUPLICATE }
      Result := Token;
  finally
    CloseHandle(Process);
  end;
end;

function TokenSid(Token: LongWord): String;
var
  Buffer, Needed, Sid, Text: LongWord;
  Value: String;
begin
  Result := '';
  if Token = 0 then Exit;
  Buffer := LocalAlloc($40, 256); { TOKEN_USER plus SECURITY_MAX_SID_SIZE }
  if Buffer = 0 then Exit;
  try
    if not GetTokenInformation(Token, 1, Buffer, 256, Needed) then Exit;
    ReadPointer(Sid, Buffer, 4);
    if not ConvertSidToStringSid(Sid, Text) then Exit;
    try
      SetLength(Value, 192);
      if CopyWideString(Value, Text, 192) <> 0 then
        Result := Copy(Value, 1, Pos(#0, Value + #0) - 1);
    finally
      LocalFree(Text);
    end;
  finally
    LocalFree(Buffer);
  end;
end;

function LoggedInSid: String;
var
  Token: LongWord;
begin
  Token := ShellToken;
  try
    Result := TokenSid(Token);
  finally
    if Token <> 0 then CloseHandle(Token);
  end;
end;

function PlainDirectory(const Path: String): Boolean;
var
  Attributes: LongWord;
begin
  Attributes := GetFileAttributes(Path);
  Result := (Attributes and $410) = $10; { directory, not a reparse point }
end;

function RemoveProfile(const Path: String): Boolean;
var
  Logs, Profile, Temporary: String;
begin
  Result := not DirExists(Path);
  if not PlainDirectory(Path) then Exit;
  Profile := Path + '\profile.dat';
  Temporary := Path + '\profile.tmp';
  DeleteFile(Profile);
  DeleteFile(Temporary);
  Result := not FileExists(Profile) and not FileExists(Temporary);
  Logs := Path + '\logs';
  if DirExists(Logs) then begin
    if not PlainDirectory(Logs) then begin
      Result := False;
      Exit;
    end;
    if not DelTree(Logs + '\rj-????-??-??.log', False, True, False) then
      Result := False;
    if not DelTree(Logs + '\jmu-????-??-??.log', False, True, False) then
      Result := False;
    RemoveDir(Logs);
  end;
  RemoveDir(Path);
end;

// ExecAsOriginalUser is unavailable to Inno's uninstaller. Limit user file and
// registry operations to the matching interactive token, including on uninstall.
function ConfigureUser(const Owner: String; Startup, Removing: Boolean): Boolean;
var
  Token: LongWord;
  Path, Existing, Command, Key: String;
begin
  Result := False;
  Token := ShellToken;
  if Token = 0 then Exit;
  try
    if (Owner = '') or (TokenSid(Token) <> Owner) then Exit;
    Key := Owner + '\' + RunKey;
    Command := '"' + ExpandConstant('{app}\RuijieConnect.exe') + '" --tray';
    if not ImpersonateLoggedOnUser(Token) then Exit;
    try
      if Startup then begin
        if not RegWriteStringValue(HKU64, Key, RunName, Command) then Exit;
      end else if RegQueryStringValue(HKU64, Key, RunName, Existing) and
        (CompareText(Existing, Command) = 0) then begin
        if not RegDeleteValue(HKU64, Key, RunName) then Exit;
      end;
      if Removing then begin
        SetLength(Path, 260);
        if SHGetFolderPath(0, $1C, Token, 0, Path) <> 0 then Exit;
        Path := Copy(Path, 1, Pos(#0, Path + #0) - 1);
        if Length(Path) < 3 then Exit;
        if not RemoveProfile(AddBackslash(Path) + 'Ruijie Connect') then Exit;
      end;
      Result := True;
    finally
      if not RevertToSelf then RaiseException('无法恢复安装程序的权限。');
    end;
  finally
    CloseHandle(Token);
  end;
end;
