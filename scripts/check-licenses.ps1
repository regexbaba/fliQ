# Run from the repository root.
param([switch]$Check, [switch]$Offline)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -eq 'true') {
    $name = 'cargo-about-0.9.3-x86_64-pc-windows-msvc'
    $archive = "$env:RUNNER_TEMP\$name.tar.gz"
    Invoke-WebRequest "https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/$name.tar.gz" -OutFile $archive
    if ((Get-FileHash $archive).Hash -ne '9E2942533EF1C592C4A70BDB384CAE1550A3F5FC9AE40379B6662E3D2F16FE02') {
        throw 'Unexpected cargo-about checksum.'
    }
    tar -xzf $archive -C $env:RUNNER_TEMP
    if ($LASTEXITCODE) { throw 'Unable to extract cargo-about.' }
    $env:Path = "$env:RUNNER_TEMP\$name;$env:Path"
}
if (!$Offline) {
    cargo fetch --locked
    if ($LASTEXITCODE) { throw 'Dependency fetch failed.' }
}
$report = Join-Path $PWD 'THIRD_PARTY_LICENSES.md'
$temp = [IO.Path]::GetTempFileName()
try {
    cargo about generate --workspace --locked --offline --fail about.hbs -o $temp
    if ($LASTEXITCODE) { throw 'Workspace license check failed. Review about.toml and dependency notices.' }
    $content = [IO.File]::ReadAllText($temp).Replace([string][char]13, '').TrimEnd() + [char]10
    foreach ($crate in 'fliq','fliq-settings','fliq-shell','tauri','wry','windows','winreg') {
        if ($content -cnotmatch "(?m)^- $crate ") { throw "License report is missing $crate." }
    }
    foreach ($crate in 'option-ext','cssparser','cssparser-macros','dtoa-short','selectors') {
        if (!$content.Contains("https://static.crates.io/crates/$crate/$crate-")) {
            throw "Missing source archive link for $crate."
        }
    }
    if ($Check) {
        if ([IO.File]::ReadAllText($report).Replace([string][char]13, '') -cne $content) {
            throw 'Stale license report. Run scripts/check-licenses.ps1 and commit THIRD_PARTY_LICENSES.md.'
        }
    } else {
        [IO.File]::WriteAllText($report, $content, [Text.UTF8Encoding]::new($false))
    }
} finally {
    Remove-Item -LiteralPath $temp -Force
}
