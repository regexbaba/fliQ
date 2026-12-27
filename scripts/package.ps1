#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$Compiler = 'ISCC.exe',
    [string]$ShellPackage,
    [string]$OutputDirectory = 'dist',
    [string]$SigningThumbprint,
    [uri]$TimestampUrl,
    [string]$SdkBin
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    . "$PSScriptRoot\signing.ps1"
    $signing = $null
    if ($SigningThumbprint -or $TimestampUrl) {
        if (!$SigningThumbprint -or !$TimestampUrl) { throw 'Supply both SigningThumbprint and TimestampUrl.' }
        $signing = Get-FliqSigningOptions -Thumbprint $SigningThumbprint -TimestampUrl $TimestampUrl -SdkBin $SdkBin
    }
    $metadata = cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Unable to read Cargo metadata.' }
    $version = (($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'fliq').version
    if ($Tag -cne "v$version") { throw "Tag $Tag does not match Cargo version $version." }

    $changelog = Get-Content -LiteralPath CHANGELOG.md -Raw -Encoding UTF8
    $pattern = '(?ms)^## \[' + [regex]::Escape($version) + '\][^\r\n]*\r?\n(.*?)(?=^## |\z)'
    $notes = [regex]::Match($changelog, $pattern).Groups[1].Value.Trim()
    if (!$notes) { throw "Missing changelog section for $version." }

    $dist = New-Item -ItemType Directory -Force -Path $OutputDirectory
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [IO.File]::WriteAllText("$dist\release-notes.md", $notes, $utf8)
    $prefix = "fliq-$version"
    $setup = "$dist\$prefix-setup-x64.exe"
    $zip = "$dist\$prefix-portable-x64.zip"
    foreach ($binary in 'fliq.exe','fliqw.exe') {
        $info = (Get-Item "target\release\$binary").VersionInfo
        if ($info.ProductVersion -cne $version -or $info.OriginalFilename -cne $binary) {
            throw "Stale or missing version information in $binary."
        }
    }

    $settings = (Get-Item 'target\release\fliq-settings.exe').VersionInfo
    if ($settings.ProductVersion -cne $version -or $settings.FileDescription -cne 'fliQ Settings' -or
        $settings.CompanyName -cne 'fliQ contributors') {
        throw 'Stale or missing version information in fliq-settings.exe.'
    }
    $defines = @("/DAppVersion=$version", "/O$dist")
    if ($ShellPackage) {
        $msix = (Get-Item -LiteralPath $ShellPackage).FullName
        $signature = Get-AuthenticodeSignature -FilePath $msix
        $publisher = ([xml](Get-Content installer\AppxManifest.xml -Raw)).Package.Identity.Publisher
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -cne $publisher -or
            $signature.SignerCertificate.Issuer -eq $signature.SignerCertificate.Subject) {
            throw 'The shell MSIX must have a trusted signature matching the publisher.'
        }
        $defines += "/DShellPackage=$msix"
    }
    if ($signing) {
        foreach ($binary in 'fliq.exe','fliqw.exe','fliq-settings.exe','fliq_shell.dll') {
            Set-FliqSignature "target\release\$binary" $signing
        }
        $defines += @('/DProductionSigning', $signing.Inno)
    }
    & $Compiler @defines installer\fliq.iss
    if ($LASTEXITCODE -ne 0 -or !(Test-Path $setup)) { throw 'Inno Setup failed.' }

    if ($signing) { Assert-FliqSignature $setup $signing }
    # Inno pads the PE version strings with trailing spaces.
    $setupInfo = (Get-Item -LiteralPath $setup).VersionInfo
    if ($setupInfo.ProductName.TrimEnd() -cne 'fliQ' -or $setupInfo.FileDescription.TrimEnd() -cne 'fliQ Setup' -or
        $setupInfo.ProductVersion.TrimEnd() -cne $version) { throw 'Unexpected setup product or version.' }

    $note = 'Keep all three executables together. Open fliq-settings.exe to change preferences. From this folder run fliq register (PowerShell: .\fliq.exe register). Before moving or deleting this folder, run fliq unregister.'
    [IO.File]::WriteAllText("$dist\PORTABLE.txt", $note, $utf8)
    $media = New-Item -ItemType Directory -Force -Path "$dist\portable-$version\assets"
    Copy-Item -LiteralPath 'assets\fliq-light.svg','assets\fliq-dark.svg','assets\windows-explorer-webp-to-png.gif','assets\custom-window.png','assets\resize-window.png' -Destination $media -Force
    Compress-Archive -LiteralPath @('target\release\fliq.exe','target\release\fliqw.exe','target\release\fliq-settings.exe','README.md','LICENSE','THIRD-PARTY-NOTICES.txt','THIRD_PARTY_LICENSES.md',"$dist\PORTABLE.txt",$media.FullName) -DestinationPath $zip -Force
    & "$PSScriptRoot\test-portable.ps1" -Archive $zip
    $checksums = foreach ($file in $setup, $zip) {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
        "$hash  $([IO.Path]::GetFileName($file))"
    }
    [IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($checksums -join [char]10) + [char]10, $utf8)
} finally {
    Pop-Location
}
