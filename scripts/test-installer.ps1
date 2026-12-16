# Runs only on a disposable Windows account in GitHub Actions.
$ErrorActionPreference = 'Stop'
if ($env:TEST_RUNNER -ne 'github-hosted') { throw 'Requires a GitHub-hosted runner.' }
$version = $env:GITHUB_REF_NAME.Substring(1)
$app = "$env:LOCALAPPDATA\Programs\fliQ"
$classes = 'HKCU:\Software\Classes\SystemFileAssociations'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$extensions = 'webp','png','jpg','jpeg','jfif','gif','bmp','tif','tiff','ico'

function Invoke-SilentSetup([string]$File) {
    $process = Start-Process -FilePath $File -WindowStyle Hidden -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS' -Wait -PassThru
    if ($process.ExitCode) { throw "$File exited with $($process.ExitCode)" }
}

function Assert-Installation([string]$Expected) {
    $entries = @(Get-ChildItem $uninstall | Get-ItemProperty | Where-Object DisplayName -Like 'fliQ*')
    if ($entries.Count -ne 1 -or $entries[0].DisplayVersion -ne $Expected) { throw 'Unexpected Apps and Features entry' }
    foreach ($ext in $extensions) {
        if (!(Test-Path "$classes\.$ext\shell\fliQ")) { throw "Missing menu for .$ext" }
    }
}

Invoke-SilentSetup "$PWD\dist\fliq-$version-setup-x64.exe"
try {
    Assert-Installation $version
    $command = (Get-Item "$classes\.webp\shell\fliQ\shell\01_png\command").GetValue('')
    if ($command -cne ('"' + $app + '\fliqw.exe" convert "%1" --to png')) { throw 'Unexpected WebP command' }
    $sample = "$env:RUNNER_TEMP\test image.webp"
    Copy-Item tests\fixtures\sample.webp $sample
    $result = Start-Process "$app\fliqw.exe" -WindowStyle Hidden -ArgumentList ('convert "' + $sample + '" --to png') -Wait -PassThru
    if ($result.ExitCode -or !(Test-Path "$env:RUNNER_TEMP\test image.png")) { throw 'Conversion failed' }

    # Only the installation version changes. Never publish this test package.
    if ($version -eq '0.0.1-preview') {
        & $env:ISCC '/DAppVersion=0.0.2-preview' installer\fliq.iss
        if ($LASTEXITCODE) { throw 'Upgrade test compilation failed' }
        Invoke-SilentSetup "$PWD\dist\fliq-0.0.2-preview-setup-x64.exe"
        Assert-Installation '0.0.2-preview'
    }
} finally {
    Invoke-SilentSetup "$app\unins000.exe"
}
foreach ($ext in $extensions) {
    if (Test-Path "$classes\.$ext\shell\fliQ") { throw "Menu left behind for .$ext" }
}
