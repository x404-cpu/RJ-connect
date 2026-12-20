# Offline regression for address selection and rollback. No NIC or admin rights required.
$ErrorActionPreference = 'Stop'
$source = Get-Content "$PSScriptRoot/../crates/rj-daemon/src/wired.ps1" -Raw
$source = $source.Replace('Global\RuijieConnect.WiredConfig', "Local\RJ-test-$PID")
$source = $source.Replace('[void][Console]::ReadLine()', '$trace.Add("ready")')
$source = $source.Replace('& $netsh', 'Mock-Netsh').Replace('exit $failure', 'return $failure')
foreach ($cmd in 'Get-NetAdapter','Get-NetIPInterface','Get-NetIPAddress','Get-NetRoute',
    'Get-DnsClientDohServerAddress','Add-DnsClientDohServerAddress','Remove-DnsClientDohServerAddress',
    'New-NetIPAddress','New-NetRoute','Get-DnsClientServerAddress','Remove-NetRoute',
    'Remove-NetIPAddress','Set-NetIPInterface','Set-DnsClientServerAddress') {
    $source = $source.Replace($cmd, "Mock-$cmd")
}
function Mock-Get-NetAdapter { @{ InterfaceGuid=$env:RJ_GUID; Status='Up'; HardwareInterface=$true; ifIndex=1 } }
function Mock-Get-NetIPInterface { @{ Dhcp=$mode } }
function Mock-Get-NetIPAddress {
    if ($trace.Contains('ip')) { @{ AddressState=$state; PrefixLength=24 } }
    else { @{ PrefixOrigin=$origin } }
}
function Mock-Get-NetRoute { if ($trace.Contains('route')) { 'route' } }
function Mock-Get-DnsClientDohServerAddress {}
function Mock-Add-DnsClientDohServerAddress { $trace.Add('doh') }
function Mock-Remove-DnsClientDohServerAddress { $trace.Add('remove-doh') }
function Mock-New-NetIPAddress { $trace.Add('ip') }
function Mock-New-NetRoute { $trace.Add('route') }
function Mock-Get-DnsClientServerAddress { @{ ServerAddresses=@('223.5.5.5') } }
function Mock-Remove-NetRoute { $trace.Add('remove-route') }
function Mock-Remove-NetIPAddress { $trace.Add('remove-ip') }
function Mock-Set-NetIPInterface { $trace.Add('dhcp') }
function Mock-Set-DnsClientServerAddress { throw 'unexpected fallback' }
function Mock-Netsh { $trace.Add($args[5]) }
$env:RJ_GUID = 'fixture'
$env:RJ_PREFIX = '24'
$worker = [scriptblock]::Create($source)
foreach ($case in @(
    @('Disabled','WellKnown','Preferred',0),
    @('Enabled','Dhcp','Preferred',0),
    @('Disabled','Manual','Preferred',11),
    @('Disabled','WellKnown','Duplicate',14)
)) {
    $mode,$origin,$state,$expected = $case
    $trace = [Collections.Generic.List[string]]::new()
    $LASTEXITCODE = 0
    $result = [int](& $worker)
    if ($result -ne $expected -or ($trace.Contains('ready') -ne ($expected -eq 0)) -or
        ($expected -eq 11 -and $trace.Count) -or
        ($expected -ne 11 -and (!$trace.Contains('dhcp') -or !$trace.Contains('remove-doh') -or
        !$trace.Contains('source=dhcp') -or !$trace.Contains('remove-ip')))) {
        throw "Unexpected network transition: $case / $result / $trace"
    }
    Write-Output "PASS $case"
}
