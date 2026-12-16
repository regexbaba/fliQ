$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (-not (Test-Path -LiteralPath 'assets\icon.png' -PathType Leaf)) {
        throw 'The original assets/icon.png is required.'
    }
    cargo run --locked --example make-icon
    if ($LASTEXITCODE -ne 0) { throw 'Icon generation failed.' }
} finally {
    Pop-Location
}
