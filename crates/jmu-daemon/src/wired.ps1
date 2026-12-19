$ErrorActionPreference = 'Stop'
$server = '223.5.5.5'
$url = 'https://dns.alidns.com/dns-query'
$ip = $env:RJ_ADDR
$gateway = $env:RJ_GW
$netsh = "$env:SystemRoot\System32\netsh.exe"
$guard = [Threading.Mutex]::new($false, 'Global\RuijieConnect.WiredConfig')
try { if (!$guard.WaitOne(20000)) { exit 2 } } catch [Threading.AbandonedMutexException] {}
try {
    $adapter = Get-NetAdapter -IncludeHidden | Where-Object { $_.InterfaceGuid -eq $env:RJ_GUID }
    if (!$adapter -or $adapter.Status -ne 'Up' -or !$adapter.HardwareInterface) { throw 'adapter unavailable' }
    $i = $adapter.ifIndex
    if ((Get-NetIPInterface -InterfaceIndex $i -AddressFamily IPv4).Dhcp -ne 'Enabled') { throw 'expected DHCP' }
    $existing = Get-DnsClientDohServerAddress | Where-Object ServerAddress -eq $server
    if (!$existing) {
        Add-DnsClientDohServerAddress -ServerAddress $server -DohTemplate $url -AutoUpgrade $true -AllowFallbackToUdp $false
        $added = $true
    } elseif ($existing.DohTemplate -ne $url -or !$existing.AutoUpgrade -or $existing.AllowFallbackToUdp) {
        throw 'conflicting DoH policy'
    }
    $started = $true
    New-NetIPAddress -InterfaceIndex $i -IPAddress $ip -PrefixLength ([int]$env:RJ_PREFIX) -PolicyStore ActiveStore | Out-Null
    for ($n=0; $n -lt 16; $n++) {
        Start-Sleep -Milliseconds 350
        $state = (Get-NetIPAddress -InterfaceIndex $i -IPAddress $ip).AddressState
        if ($state -ne 'Tentative') { break }
    }
    if ($state -ne 'Preferred') { throw 'address unavailable' }
    New-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -NextHop $gateway -RouteMetric 1 -PolicyStore ActiveStore | Out-Null
    & $netsh interface ipv4 set dnsservers "name=$i" source=static "address=$server" validate=no
    if ($LASTEXITCODE -ne 0) { throw 'DNS failed' }
    [void][Console]::ReadLine()
} finally {
    $ErrorActionPreference = 'Continue'
    if ($started) {
        Remove-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -NextHop $gateway -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue
        Remove-NetIPAddress -InterfaceIndex $i -IPAddress $ip -PolicyStore ActiveStore -Confirm:$false -ErrorAction SilentlyContinue
        Set-NetIPInterface -InterfaceIndex $i -AddressFamily IPv4 -Dhcp Enabled -PolicyStore ActiveStore
        & $netsh interface ipv4 set dnsservers "name=$i" source=dhcp
        if ($LASTEXITCODE -ne 0) { Set-DnsClientServerAddress -InterfaceIndex $i -ResetServerAddresses }
    }
    if ($added) { Remove-DnsClientDohServerAddress -ServerAddress $server -Confirm:$false }
    $guard.ReleaseMutex()
    $guard.Dispose()
}
