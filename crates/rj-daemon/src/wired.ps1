$ErrorActionPreference = 'Stop'
$server = '223.5.5.5'
$url = 'https://dns.alidns.com/dns-query'
$ip = $env:RJ_ADDR
$gateway = $env:RJ_GW
$netsh = "$env:SystemRoot\System32\netsh.exe"
$guard = [Threading.Mutex]::new($false, 'Global\RuijieConnect.WiredConfig')
try { if (!$guard.WaitOne(20000)) { exit 2 } } catch [Threading.AbandonedMutexException] {}
$stage = 10
try {
    $adapter = Get-NetAdapter -IncludeHidden | Where-Object { $_.InterfaceGuid -eq $env:RJ_GUID }
    if (!$adapter -or $adapter.Status -ne 'Up' -or !$adapter.HardwareInterface) { throw 'adapter unavailable' }
    $i = $adapter.ifIndex
    # DHCP can be off after sleep or cable loss even though only APIPA remains.
    # Never replace a different manually configured address or gateway.
    $stage = 11
    $iface = Get-NetIPInterface -InterfaceIndex $i -AddressFamily IPv4
    $manual = @(Get-NetIPAddress -InterfaceIndex $i -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object { $_.PrefixOrigin -eq 'Manual' })
    $routes = @(Get-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue)
    if ($manual.Count -gt 0 -or ($iface.Dhcp -ne 'Enabled' -and $routes.Count -gt 0)) {
        throw 'existing manual configuration'
    }
    $stage = 12
    $existing = Get-DnsClientDohServerAddress | Where-Object ServerAddress -eq $server
    if (!$existing) {
        Add-DnsClientDohServerAddress -ServerAddress $server -DohTemplate $url -AutoUpgrade $true -AllowFallbackToUdp $false
        $added = $true
    } elseif ($existing.DohTemplate -ne $url -or !$existing.AutoUpgrade -or $existing.AllowFallbackToUdp) {
        throw 'conflicting DoH policy'
    }
    $stage = 13
    $started = $true
    New-NetIPAddress -InterfaceIndex $i -IPAddress $ip -PrefixLength ([int]$env:RJ_PREFIX) -PolicyStore ActiveStore | Out-Null
    $stage = 14
    for ($n=0; $n -lt 24; $n++) {
        Start-Sleep -Milliseconds 350
        $state = (Get-NetIPAddress -InterfaceIndex $i -IPAddress $ip).AddressState
        if ($state -ne 'Tentative') { break }
    }
    if ($state -ne 'Preferred') { throw 'address unavailable' }
    $stage = 15
    New-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -NextHop $gateway -RouteMetric 1 -PolicyStore ActiveStore | Out-Null
    $stage = 16
    & $netsh interface ipv4 set dnsservers "name=$i" source=static "address=$server" validate=no
    if ($LASTEXITCODE -ne 0) { throw 'DNS failed' }
    $stage = 17
    $bound = Get-NetIPAddress -InterfaceIndex $i -IPAddress $ip
    $route = Get-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -NextHop $gateway
    $dns = Get-DnsClientServerAddress -InterfaceIndex $i -AddressFamily IPv4
    if ($bound.AddressState -ne 'Preferred' -or $bound.PrefixLength -ne [int]$env:RJ_PREFIX -or
        !$route -or $dns.ServerAddresses -notcontains $server) { throw 'verification failed' }
    [void][Console]::ReadLine()
} catch {
    $failure = $stage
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

if ($failure) { exit $failure }
