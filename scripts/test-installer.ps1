# Runs only on a disposable Windows account in GitHub Actions.
$ErrorActionPreference = 'Stop'
if ($env:TEST_RUNNER -ne 'github-hosted') { throw 'Requires a GitHub-hosted runner.' }
$version = $env:GITHUB_REF_NAME.Substring(1)
$app = "$env:LOCALAPPDATA\Programs\fliQ"
$classes = 'HKCU:\Software\Classes\SystemFileAssociations'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$extensions = 'webp','png','jpg','jpeg','jfif','gif','bmp','tif','tiff','ico'
$media = 'mp4','mov','mkv','avi','webm','wav','flac','m4a','ogg','mp3','md','docx','odt','pptx','xlsx','pdf','csv','svg','heic','heif'

$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'fliQ.lnk'

function Assert-SettingsRemoved {
    if ((Test-Path "$app\fliq-settings.exe") -or (Test-Path $shortcut)) {
        throw 'Uninstall left Settings or its shortcut behind.'
    }
}

function Invoke-SilentSetup([string]$File) {
    $process = Start-Process -FilePath $File -WindowStyle Hidden -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS' -Wait -PassThru
    if ($process.ExitCode) { throw "$File exited with $($process.ExitCode)" }
}

function Assert-Installation([string]$Expected) {
    $entries = @(Get-ChildItem $uninstall | Get-ItemProperty | Where-Object DisplayName -Like 'fliQ*')
    if ($entries.Count -ne 1 -or $entries[0].DisplayVersion -ne $Expected) { throw 'Unexpected Apps and Features entry' }
    $expectedExtensions = $extensions
    if ($Expected -ne "0.0.1-preview") {
        $expectedExtensions += $media
        if (!(Test-Path $shortcut)) { throw 'Missing fliQ shortcut.' }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
        if ($link.TargetPath -ne "$app\fliq-settings.exe") { throw 'Unexpected shortcut target.' }
        $folder = (New-Object -ComObject Shell.Application).NameSpace((Split-Path $shortcut))
        if ($folder.ParseName('fliQ.lnk').ExtendedProperty('System.AppUserModel.ID') -cne 'fliQ.fliQ') {
            throw 'Unexpected shortcut AppUserModelID.'
        }
        foreach ($binary in 'fliq.exe','fliqw.exe','fliq-settings.exe') {
            if ((Get-FileHash "$app\$binary").Hash -ne (Get-FileHash "target\release\$binary").Hash) {
                throw "Installed $binary differs from the release build."
            }
        }
    }
    if ($env:SIGN_THUMBPRINT -and $Expected -ne '0.0.1-preview') {
        . "$PSScriptRoot\signing.ps1"
        $signing = @{Thumbprint=$env:SIGN_THUMBPRINT}
        $env:FLIQ_CURRENT_EXE = "$app\fliq-settings.exe"
        $env:FLIQ_SETUP_EXE = "$PWD\dist\fliq-$version-setup-x64.exe"
        $env:FLIQ_SETUP_VERSION = $version
        & powershell.exe -NoProfile -NonInteractive -Command (Get-Content "$PSScriptRoot\..\src\verify-update.ps1" -Raw)
        if ($LASTEXITCODE) { throw 'The updater rejected the signed release.' }
        foreach ($file in 'fliq.exe','fliqw.exe','fliq-settings.exe','unins000.exe') {
            Assert-FliqSignature "$app\$file" $signing
        }
    }
    foreach ($ext in $expectedExtensions) {
        if (!(Test-Path "$classes\.$ext\shell\fliQ")) { throw "Missing menu for .$ext" }
    }
}

Invoke-SilentSetup "$PWD\dist\fliq-$version-setup-x64.exe"
try {
    Assert-Installation $version
    $protocol = (Get-Item 'HKCU:\Software\Classes\fliq-open\shell\open\command').GetValue('')
    if ($protocol -cne ('"' + $app + '\fliqw.exe" reveal "%1"')) { throw 'Unexpected folder action handler' }
    $command = (Get-Item "$classes\.webp\shell\fliQ\shell\01_png\command").GetValue('')
    if ($command -cne ('"' + $app + '\fliqw.exe" convert "%1" --to png')) { throw 'Unexpected WebP command' }
    $sample = "$env:RUNNER_TEMP\test image.webp"
    Copy-Item tests\fixtures\sample.webp $sample
    $result = Start-Process "$app\fliqw.exe" -WindowStyle Hidden -ArgumentList ('convert "' + $sample + '" --to png') -Wait -PassThru
    if ($result.ExitCode -or !(Test-Path "$env:RUNNER_TEMP\test image.png")) { throw 'Conversion failed' }

    foreach ($file in 'README.md','THIRD_PARTY_LICENSES.md','assets\fliq-light.svg','assets\fliq-dark.svg','assets\windows-explorer-webp-to-png.gif') {
        if (!(Test-Path "$app\$file")) { throw "Missing installed file $file" }
    }
    $config = "$env:APPDATA\fliQ\config.toml"
    $logs = "$env:LOCALAPPDATA\fliQ\logs\fliq.log"
    $settings = (Get-FileHash $config).Hash
    if (!(Test-Path $logs)) {
        New-Item -ItemType Directory -Force (Split-Path $logs) | Out-Null
        Set-Content -LiteralPath $logs -Value 'Silent uninstall retention test'
    }
    $logHash = (Get-FileHash $logs).Hash
    $retained = @{}
    foreach ($path in @("$env:APPDATA\fliQ\usage.json", "$env:LOCALAPPDATA\fliQ\activity\history.json")) {
        if (!(Test-Path -LiteralPath $path)) {
            New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
            Set-Content -LiteralPath $path -Value '{}' -Encoding ascii
        }
        $retained[$path] = (Get-FileHash -LiteralPath $path).Hash
    }
} finally {
    Invoke-SilentSetup "$app\unins000.exe"
}
Assert-SettingsRemoved
if ((Get-FileHash $config).Hash -ne $settings -or (Get-FileHash $logs).Hash -ne $logHash) {
    throw 'Silent uninstall changed settings or logs'
}

foreach ($path in $retained.Keys) {
    if ((Get-FileHash -LiteralPath $path).Hash -ne $retained[$path]) {
        throw "Silent uninstall changed $path"
    }
}
$preview = "$env:RUNNER_TEMP\preview.exe"
Invoke-WebRequest https://github.com/regexbaba/fliQ/releases/download/v0.0.1-preview/fliq-0.0.1-preview-setup-x64.exe -OutFile $preview
if ((Get-FileHash $preview).Hash -ne '7A25051D4EA3CFE7EE183B4FD72CF8A5EDC4B2332237A1A8BA5E6588D0E1E98B') {
    throw 'Unexpected preview checksum'
}
Invoke-SilentSetup $preview
try {
    Assert-Installation '0.0.1-preview'
    Invoke-SilentSetup "$PWD\dist\fliq-$version-setup-x64.exe"
    Assert-Installation $version
    if ((Get-FileHash $config).Hash -ne $settings) { throw 'Upgrade changed settings' }
} finally {
    Invoke-SilentSetup "$app\unins000.exe"
}
Assert-SettingsRemoved
if (Test-Path 'HKCU:\Software\Classes\fliq-open') { throw 'Folder action handler left behind' }
foreach ($ext in ($extensions + $media)) {
    if (Test-Path "$classes\.$ext\shell\fliQ") { throw "Menu left behind for .$ext" }
}
