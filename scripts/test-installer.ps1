# Runs only on a disposable Windows account in GitHub Actions.
param([Parameter(Mandatory)][string]$Tag)
$ErrorActionPreference = 'Stop'
if ($env:TEST_RUNNER -ne 'github-hosted') { throw 'Requires a GitHub-hosted runner.' }
$version = $Tag.Substring(1)
$app = "$env:LOCALAPPDATA\Programs\fliQ"
$classes = 'HKCU:\Software\Classes\SystemFileAssociations'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$extensions = 'webp','png','jpg','jpeg','jfif','gif','bmp','tif','tiff','ico'
$media = 'mp4','mov','mkv','avi','webm','wav','flac','m4a','ogg','mp3','md','docx','odt','pptx','xlsx','pdf','csv','svg','heic','heif','avif'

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

function Invoke-Worker([string[]]$Arguments) {
    $process = Start-Process "$app\fliqw.exe" -WindowStyle Hidden -ArgumentList $Arguments -Wait -PassThru
    if ($process.ExitCode) { throw "fliqw $Arguments exited with $($process.ExitCode)" }
}

# Earlier releases need only their entry and menus. The build under test needs everything.
function Assert-Installation([string]$Expected, [switch]$Earlier) {
    $entries = @(Get-ChildItem $uninstall | Get-ItemProperty | Where-Object DisplayName -Like 'fliQ*')
    if ($entries.Count -ne 1 -or $entries[0].DisplayVersion -ne $Expected) { throw 'Unexpected Apps and Features entry' }
    $expectedExtensions = $extensions
    if (!$Earlier) {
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
    if ($env:SIGN_THUMBPRINT -and !$Earlier) {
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

    foreach ($file in 'README.md','THIRD_PARTY_LICENSES.md','assets\fliq-light.svg','assets\fliq-dark.svg','assets\windows-explorer-webp-to-png.gif','assets\custom-window.png','assets\resize-window.png') {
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
# Settings a user may have saved. Releases ignore the keys they do not know.
Set-Content -LiteralPath $config -Encoding ascii -Value @'
jpeg_quality = 77
notifications = false

[[profiles]]
id = "custom-upgrade"
name = "Blog cover"
format = "webp"
width = 40
height = 40
quality = 80
'@
$settings = (Get-FileHash $config).Hash
$history = "$env:LOCALAPPDATA\fliQ\activity\history.json"
$releases = @(
    @{ Version = '0.0.1-preview'; Hash = '7A25051D4EA3CFE7EE183B4FD72CF8A5EDC4B2332237A1A8BA5E6588D0E1E98B' }
    @{ Version = '0.1.0'; Hash = '0144FD061515CDBFAA98365DE43D4A16177A832EC0AFCB4790DFB2B3F5959758' }
    @{ Version = '0.3.0-beta.5'; Hash = '45004971DC3F85421AAF5C5A710A304A94BE91FCFEF8C0297A076770155F7E98'; History = $true }
    @{ Version = '0.3.0-beta.6'; Hash = '288A508FB199A8203A000B10C284165F70708852D17C169857B8E09A4070340D'; History = $true }
    @{ Version = '0.3.0-beta.7'; Hash = '017CF19C27F52D262FBF72C53F4AD57712489BE613EE44D63A0A98D5F478BAA6'; History = $true }
    @{ Version = '0.3.0-beta.8'; Hash = '3C69A313E274BBB5CFD8FD1639511A6FE81C04C484AA370C462BB064C86BBD77'; History = $true }
    @{ Version = '0.3.0-beta.9'; Hash = '595D857685FB130DBC5219FC93752517AADBDACB4C9621AE1905B9672E7FAFBC'; History = $true }
)
foreach ($release in $releases) {
    $old = $release.Version
    $file = "fliq-$old-setup-x64.exe"
    Invoke-WebRequest "https://github.com/regexbaba/fliQ/releases/download/v$old/$file" -OutFile "$env:RUNNER_TEMP\$file"
    if ((Get-FileHash "$env:RUNNER_TEMP\$file").Hash -ne $release.Hash) { throw "Unexpected checksum for $file" }
    $before = "$env:RUNNER_TEMP\before $old.webp"
    $after = "$env:RUNNER_TEMP\after $old.webp"
    Copy-Item tests\fixtures\sample.webp $before
    Copy-Item tests\fixtures\sample.webp $after
    Invoke-SilentSetup "$env:RUNNER_TEMP\$file"
    try {
        Assert-Installation $old -Earlier
        Invoke-Worker 'convert', ('"' + $before + '"'), '--to', 'png'
        if (!(Test-Path "$env:RUNNER_TEMP\before $old.png")) { throw "Conversion with $old failed" }
        $recorded = (Get-FileHash $history).Hash
        Invoke-SilentSetup "$PWD\dist\fliq-$version-setup-x64.exe"
        Assert-Installation $version
        if ((Get-FileHash $history).Hash -ne $recorded) { throw "Upgrade from $old changed the history" }
        Invoke-Worker 'profile', '--id', 'custom-upgrade', ('"' + $after + '"')
        if (!(Test-Path "$env:RUNNER_TEMP\after $old-Blog-cover.webp")) { throw "The profile was lost after $old" }
        $names = Get-Content -LiteralPath $history -Raw
        if (!$names.Contains("after $old.webp")) { throw "No history after the upgrade from $old" }
        if ($release.History -and !$names.Contains("before $old.webp")) { throw "The upgrade from $old lost its history" }
        if ((Get-FileHash $config).Hash -ne $settings) { throw "Upgrade from $old changed settings" }
    } finally {
        Invoke-SilentSetup "$app\unins000.exe"
    }
}
Assert-SettingsRemoved
if (Test-Path 'HKCU:\Software\Classes\fliq-open') { throw 'Folder action handler left behind' }
foreach ($ext in ($extensions + $media)) {
    if (Test-Path "$classes\.$ext\shell\fliQ") { throw "Menu left behind for .$ext" }
}
