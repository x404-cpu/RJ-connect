[CmdletBinding()]
param([int]$Jobs = 4, [switch]$Test)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (!$env:GPUI_FXC_PATH) {
        $kits = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
        $env:GPUI_FXC_PATH = Get-ChildItem (Join-Path $kits 'bin\*\x64\fxc.exe') |
            Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (!$env:GPUI_FXC_PATH) { throw '请安装 Windows SDK 的 x64 着色器编译器。' }
    if ($Test) {
        cargo test --locked --workspace -j $Jobs
        if ($LASTEXITCODE) { throw '工作区测试失败' }
    }
    cargo build --locked --release --workspace -j $Jobs
    if ($LASTEXITCODE) { throw '编译失败' }
    if ($Test) { & ./tests/daemon.ps1 ./target/release/jmu-daemon.exe }
    & ./installer/build.ps1 -Version 0.1.0
} finally {
    Pop-Location
}
