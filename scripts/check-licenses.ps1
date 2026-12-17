# Run from the repository root.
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
cargo fetch --locked
if ($LASTEXITCODE) { throw 'Dependency fetch failed.' }
cargo about generate --locked --offline --fail about.hbs -o THIRD_PARTY_LICENSES.md
if ($LASTEXITCODE) { throw 'License check failed. Review about.toml and dependency notices.' }

$report = Join-Path $PWD 'THIRD_PARTY_LICENSES.md'
[IO.File]::WriteAllText($report, [IO.File]::ReadAllText($report).TrimEnd() + [char]10, [Text.UTF8Encoding]::new($false))
