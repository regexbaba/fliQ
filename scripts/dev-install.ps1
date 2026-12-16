#requires -Version 5.1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\dev-common.ps1"

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }

    Stop-FliqDev -AllInstances
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    Copy-Item -LiteralPath 'target\release\fliq.exe' -Destination $consoleExe -Force
    Copy-Item -LiteralPath 'target\release\fliqw.exe' -Destination $windowExe -Force
} finally {
    Pop-Location
}

Invoke-FliqRegistration register

# WScript creates the link but does not expose the AppUserModelID property.
if (-not ('FliqDevShortcut' -as [type])) {
    Add-Type -Path "$PSScriptRoot\FliqDevShortcut.cs"
}
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $windowExe
$link.WorkingDirectory = $installDir
$link.Arguments = ''
$link.Save()
[FliqDevShortcut]::SetAppId($shortcut, 'fliQ.fliQ')
Write-Host "Installed fliQ (dev) in $installDir"
