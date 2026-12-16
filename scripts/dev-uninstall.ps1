#requires -Version 5.1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\dev-common.ps1"

Stop-FliqDev
if (Test-Path -LiteralPath $consoleExe -PathType Leaf) {
    Invoke-FliqRegistration unregister
}
foreach ($file in @($shortcut, $consoleExe, $windowExe)) {
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        Remove-Item -LiteralPath $file -Force
    }
}
if ((Test-Path -LiteralPath $installDir -PathType Container) -and
    -not (Get-ChildItem -LiteralPath $installDir -Force)) {
    Remove-Item -LiteralPath $installDir
}
Write-Host 'Removed fliQ (dev).'
