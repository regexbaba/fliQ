#requires -Version 5.1
param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$Compiler = 'ISCC.exe'
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Unable to read Cargo metadata.' }
    $version = ($metadata | ConvertFrom-Json).packages[0].version
    if ($Tag -cne "v$version") { throw "Tag $Tag does not match Cargo version $version." }

    $changelog = Get-Content -LiteralPath CHANGELOG.md -Raw -Encoding UTF8
    $pattern = '(?ms)^## \[' + [regex]::Escape($version) + '\][^\r\n]*\r?\n(.*?)(?=^## |\z)'
    $notes = [regex]::Match($changelog, $pattern).Groups[1].Value.Trim()
    if (!$notes) { throw "Missing changelog section for $version." }

    $dist = New-Item -ItemType Directory -Force -Path dist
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

    & $Compiler "/DAppVersion=$version" installer\fliq.iss
    if ($LASTEXITCODE -ne 0 -or !(Test-Path $setup)) { throw 'Inno Setup failed.' }

    $note = 'Keep both executables together. From this folder run fliq register (PowerShell: .\fliq.exe register). Before moving or deleting this folder, run fliq unregister.'
    [IO.File]::WriteAllText("$dist\PORTABLE.txt", $note, $utf8)
    $media = New-Item -ItemType Directory -Force -Path "$dist\portable\assets"
    Copy-Item -LiteralPath 'assets\logo.png','assets\right-click.gif' -Destination $media -Force
    Compress-Archive -LiteralPath @('target\release\fliq.exe','target\release\fliqw.exe','README.md','LICENSE','THIRD-PARTY-NOTICES.txt','THIRD_PARTY_LICENSES.md',"$dist\PORTABLE.txt",$media.FullName) -DestinationPath $zip -Force
    $checksums = foreach ($file in $setup, $zip) {
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()
        "$hash  $([IO.Path]::GetFileName($file))"
    }
    [IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($checksums -join [char]10) + [char]10, $utf8)
} finally {
    Pop-Location
}
