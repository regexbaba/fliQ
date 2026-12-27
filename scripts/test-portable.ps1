#requires -Version 5.1
param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Get-Item -LiteralPath $Archive).FullName)
try {
    $files = 'fliq.exe','fliqw.exe','fliq-settings.exe','LICENSE','THIRD_PARTY_LICENSES.md','THIRD-PARTY-NOTICES.txt','README.md',
        'assets/fliq-light.svg','assets/fliq-dark.svg','assets/windows-explorer-webp-to-png.gif','assets/custom-window.png','assets/resize-window.png'
    foreach ($file in $files) {
        $entries = @($zip.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq $file })
        if ($entries.Count -ne 1) { throw "Expected a single $file in the ZIP." }
        $source = if ($file.EndsWith('.exe')) { "target\release\$file" } else { $file }
        $expected = Get-FileHash -LiteralPath (Join-Path "$PSScriptRoot\.." $source)
        $stream = $entries[0].Open()
        try {
            if ((Get-FileHash -InputStream $stream).Hash -ne $expected.Hash) {
                throw "Archive content differs from $source."
            }
        } finally {
            $stream.Dispose()
        }
    }
    if (!$zip.GetEntry('PORTABLE.txt')) { throw 'Missing portable instructions.' }
} finally {
    $zip.Dispose()
}
