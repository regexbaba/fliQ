#requires -Version 5.1
param([string]$ShellPackage)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\dev-common.ps1"

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    cargo build --workspace --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed.' }

    Stop-FliqDev
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    if ($ShellPackage) {
        Copy-Item -LiteralPath 'target\release\fliq_shell.dll' -Destination $installDir -Force
    }
    Copy-Item -LiteralPath 'target\release\fliq.exe' -Destination $consoleExe -Force
    Copy-Item -LiteralPath 'target\release\fliqw.exe' -Destination $windowExe -Force
    Copy-Item -LiteralPath 'target\release\fliq-settings.exe' -Destination $settingsExe -Force
    Copy-Item -LiteralPath 'LICENSE','THIRD_PARTY_LICENSES.md','THIRD-PARTY-NOTICES.txt' -Destination $installDir -Force
} finally {
    Pop-Location
}

Invoke-FliqRegistration register
if ($ShellPackage) {
    & "$PSScriptRoot\register-shell.ps1" -InstallDir $installDir -PackagePath $ShellPackage
}

# WScript creates the link but does not expose the AppUserModelID property.
if (-not ('FliqDevShortcut' -as [type])) {
    Add-Type -Path "$PSScriptRoot\FliqDevShortcut.cs"
}
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = $settingsExe
$link.WorkingDirectory = $installDir
$link.Arguments = ''
$link.Save()
[FliqDevShortcut]::SetAppId($shortcut, 'fliQ.fliQ')
Write-Host "Installed fliQ (dev) in $installDir"
