#requires -Version 5.1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\dev-common.ps1"

Stop-FliqDev
$dll = Join-Path $installDir 'fliq_shell.dll'
if (Test-Path -LiteralPath $dll) {
    & "$PSScriptRoot\register-shell.ps1" -InstallDir $installDir -Unregister
}
if (Test-Path -LiteralPath $consoleExe -PathType Leaf) {
    Invoke-FliqRegistration unregister
}
$notices = 'LICENSE','THIRD_PARTY_LICENSES.md','THIRD-PARTY-NOTICES.txt' | ForEach-Object { Join-Path $installDir $_ }
foreach ($file in (@($shortcut, $consoleExe, $windowExe, $settingsExe, $dll) + $notices)) {
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        Remove-Item -LiteralPath $file -Force
    }
}
if ((Test-Path -LiteralPath $installDir -PathType Container) -and
    -not (Get-ChildItem -LiteralPath $installDir -Force)) {
    Remove-Item -LiteralPath $installDir
}
Write-Host 'Removed fliQ (dev).'
