#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InstallDir,
    [string]$PackagePath,
    [switch]$Unregister,
    [switch]$Repair
)
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Version.Build -lt 22000) { return }
$root = (Get-Item -LiteralPath $InstallDir).FullName
$owner = Join-Path $env:LOCALAPPDATA 'fliQ\shell-owner.txt'
$installed = @(Get-AppxPackage -Name 'fliQ.Shell' | Where-Object Publisher -CEQ 'CN=fliQ contributors')
if ($installed.Count -gt 1) { throw 'Multiple fliQ shell identities. Resolve the conflict before continuing.' }
$ours = (Test-Path -LiteralPath $owner) -and ((Get-Content -LiteralPath $owner -Raw -Encoding UTF8).Trim() -eq $root)
if ($Unregister) {
    if (!$ours) { return }
    if ($installed.Count) { Remove-AppxPackage -Package $installed[0].PackageFullName }
    Remove-Item -LiteralPath $owner
    return
}
foreach ($name in 'fliqw.exe','fliq_shell.dll') {
    if (!(Test-Path -LiteralPath (Join-Path $root $name) -PathType Leaf)) { throw "Missing $name." }
}
if ($installed.Count -and !$ours) { throw 'Another installation owns the fliQ shell identity.' }
if ($Repair) {
    if (!$installed.Count) { throw 'Install the signed package before repairing registration.' }
    # Re-register the installed manifest, never an unsigned development layout.
    $manifest = Join-Path $installed[0].InstallLocation 'AppxManifest.xml'
    Add-AppxPackage -Register -Path $manifest -DisableDevelopmentMode -ExternalLocation $root
} else {
    if (!$PackagePath) { $PackagePath = Join-Path $root 'fliQ.msix' }
    $package = (Get-Item -LiteralPath $PackagePath).FullName
    $signature = Get-AuthenticodeSignature -FilePath $package
    if (!$signature.SignerCertificate -or $signature.SignerCertificate.Subject -cne 'CN=fliQ contributors') {
        throw 'The shell package is unsigned or has an unexpected publisher.'
    }
    # Deployment verifies the package signature and trust chain.
    Add-AppxPackage -Path $package -ExternalLocation $root
}
if (!(Get-AppxPackage -Name 'fliQ.Shell' | Where-Object Publisher -CEQ 'CN=fliQ contributors')) {
    throw 'Could not confirm the registered fliQ shell identity.'
}
New-Item -ItemType Directory -Force (Split-Path $owner) | Out-Null
Set-Content -LiteralPath $owner -Value $root -Encoding UTF8
