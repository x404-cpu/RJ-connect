# Run against an isolated, empty profile. No Connect command is ever sent.
param([Parameter(Mandatory)][string]$Daemon)
$ErrorActionPreference = 'Stop'
if ((Get-Process -Name rj-daemon,jmu-daemon -ErrorAction SilentlyContinue) -or
    (Get-Service -Name RjDaemon,JmuDaemon -ErrorAction SilentlyContinue)) {
    throw '已有认证后台，跳过隔离测试。'
}
$owner = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$work = New-Item -Path ([IO.Path]::Combine([IO.Path]::GetTempPath(), [guid]::NewGuid())) -ItemType Directory
$old = $env:LOCALAPPDATA
function Invoke-LocalRequest([string]$Body) {
    $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', "RuijieConnect.v1.$owner", [IO.Pipes.PipeDirection]::InOut)
    try {
        $pipe.Connect(4000)
        $data = [Text.Encoding]::UTF8.GetBytes($Body)
        $pipe.Write([BitConverter]::GetBytes($data.Length),0,4)
        $pipe.Write($data,0,$data.Length)
        $reader = [IO.BinaryReader]::new($pipe)
        $len = $reader.ReadInt32()
        if ($len -gt 2097152 -or $len -le 0) { throw '响应长度异常' }
        $bodyText = [Text.Encoding]::UTF8.GetString($reader.ReadBytes($len))
        if ($bodyText.Contains('unit-test-only')) { throw '密码进入响应' }
        return $bodyText | ConvertFrom-Json
    } finally { $pipe.Dispose() }
}
try {
    $env:LOCALAPPDATA = $work.FullName
    $child = Start-Process -FilePath (Resolve-Path $Daemon).Path -WindowStyle Hidden -ArgumentList '--user' -PassThru
    $status = Invoke-LocalRequest '"Status"'
    if (!$status.state.daemon -or $status.state.has_password) { throw '初始状态错误' }
    $saved = Invoke-LocalRequest '{"Save":{"settings":{"account":"unit-test","service":1,"remember":false,"autoconnect":false},"password":"unit-test-only"}}'
    if (!$saved.state.has_password -or $saved.error) { throw '保存失败' }
    $null = Invoke-LocalRequest '{"Diagnose":{"id":"link"}}'
    for ($i=0; $i -lt 30; $i++) {
        Start-Sleep -Milliseconds 100
        $result = Invoke-LocalRequest '"Status"'
        if (!$result.state.diagnosing) { break }
    }
    if ($result.state.diagnostics[0].id -ne 'link') { throw '链路检测失败' }
    $report = Invoke-LocalRequest '"Export"'
    if (!$report.report -or $report.report.Contains('unit-test')) { throw '报告异常' }
    $null = Invoke-LocalRequest '"DisconnectAndQuit"'
    if (!$child.WaitForExit(3000)) { throw '退出超时' }
    Write-Output '守护进程隔离测试通过'
} finally {
    $env:LOCALAPPDATA = $old
    if ($child -and !$child.HasExited) { $child.Kill(); $child.WaitForExit() }
    if ($work.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath())) {
        Remove-Item -LiteralPath $work.FullName -Recurse -Force
    }
}
