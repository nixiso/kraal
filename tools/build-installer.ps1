# Builds kraal.exe and its installer, target\installer\KraalSetup.exe.
# Needs PowerShell 7 and Inno Setup 6:
#   pwsh tools/build-installer.ps1

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path $PSScriptRoot

$places = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles
$compiler = $places | ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 was not found. Get it from https://jrsoftware.org/isdl.php' }

# Cargo reads .cargo\config.toml from the folder it runs in.
Push-Location $root
try {
    cargo build --release --locked
    & $compiler /Qp installer\kraal.iss
} finally {
    Pop-Location
}
Get-Item (Join-Path $root 'target\installer\KraalSetup.exe') | Select-Object FullName, Length
