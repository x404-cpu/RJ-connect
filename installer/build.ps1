[CmdletBinding()]
param(
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version = '0.1.0',
    [string]$Iscc
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Iscc) {
    $command = Get-Command 'ISCC.exe' -CommandType Application -ErrorAction SilentlyContinue
    $Iscc = @(
        if ($command) { $command.Source }
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        "$([Environment]::GetFolderPath('ProgramFilesX86'))\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
}
if (-not $Iscc) { throw '请先安装 Inno Setup 6.5 或更高的 6.x 版本。' }

foreach ($file in @('RuijieConnect.exe', 'jmu-daemon.exe')) {
    $path = Join-Path $root "target\release\$file"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "缺少 $file，请先执行 cargo build --release --locked。"
    }
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($path))
    try {
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw "$file 不是 Windows x64 程序。"
        }
    } finally {
        $reader.Dispose()
    }
}

& $Iscc '/Qp' "/DAppVersion=$Version" (Join-Path $PSScriptRoot 'RuijieConnect.iss')
if ($LASTEXITCODE -ne 0) { throw "生成安装包失败，ISCC 退出码 $LASTEXITCODE。" }
Get-Item -LiteralPath (Join-Path $root "dist\RuijieConnect-Setup-x64-$Version.exe")
