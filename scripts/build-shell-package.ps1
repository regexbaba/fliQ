#requires -Version 5.1
[CmdletBinding(DefaultParameterSetName='Development')]
param(
    [Parameter(Mandatory,ParameterSetName='Development')][switch]$Development,
    [Parameter(Mandatory,ParameterSetName='Production')][ValidatePattern('^[a-fA-F0-9]{40}$')][string]$Thumbprint,
    [Parameter(Mandatory,ParameterSetName='Production')][uri]$TimestampUrl,
    [Parameter(Mandatory,ParameterSetName='External')][switch]$ForExternalSigning,
    [string]$SdkBin
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (!$SdkBin) {
        $sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
            Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
        if (!$sdk) { throw 'Install the Windows SDK or supply -SdkBin.' }
        $SdkBin = $sdk.DirectoryName
    }
    $dir = New-Item -ItemType Directory -Force dist\shell
    $stage = New-Item -ItemType Directory -Force target\shell-manifest
    $manifest = [xml](Get-Content installer\AppxManifest.xml -Raw)
    $publisher = $manifest.Package.Identity.Publisher
    $identity = ([xml](Get-Content installer\fliqw.manifest -Raw)).assembly.msix
    if ($identity.publisher -cne $publisher -or $identity.packageName -cne $manifest.Package.Identity.Name -or
        $identity.applicationId -cne $manifest.Package.Applications.Application.Id) { throw 'Worker and package identities differ.' }
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot read the package version.' }
    $version = ($metadata.packages | Where-Object name -eq 'fliq').version.Split('-')[0]
    $manifest.Package.Identity.Version = "$version.0"
    $manifest.Save("$stage\AppxManifest.xml")
    cargo run --locked --example make-icon -- "$stage\Assets"
    if ($LASTEXITCODE) { throw 'Cannot derive package icons.' }
    $unsigned = "$dir\fliQ.unsigned.msix"
    # List only known inputs. The external EXE and DLL are installed by Inno.
    $mapping = @('[Files]', ('"'+$stage+'\AppxManifest.xml" "AppxManifest.xml"'))
    foreach ($size in 44,50,150) { $mapping += '"'+$stage+'\Assets\'+$size+'.png" "Assets\'+$size+'.png"' }
    $mapping | Set-Content "$dir\files.txt" -Encoding Unicode
    & "$SdkBin\MakeAppx.exe" pack /o /f "$dir\files.txt" /nv /p $unsigned
    if ($LASTEXITCODE) { throw 'MakeAppx failed.' }
    if ($ForExternalSigning) {
        Write-Output $unsigned
        return
    }
    if ($Thumbprint) {
        $cert = Get-Item "Cert:\CurrentUser\My\$Thumbprint"
        if ($cert.Subject -cne $publisher) { throw 'Certificate subject must match Identity Publisher.' }
        $options = @('/tr',$TimestampUrl.AbsoluteUri,'/td','SHA256')
        $package = "$dir\fliQ.msix"
    } else {
        # Never grant trust automatically or export a private key.
        $label = 'fliQ local development only'
        $cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
            $_.Subject -ceq $publisher -and $_.FriendlyName -eq $label -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date)
        } | Select-Object -First 1
        if (!$cert) {
            $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $publisher -HashAlgorithm SHA256 `
                -KeyAlgorithm RSA -KeyLength 2048 -KeyExportPolicy NonExportable -CertStoreLocation Cert:\CurrentUser\My `
                -FriendlyName $label -NotAfter (Get-Date).AddMonths(3)
        }
        Export-Certificate -Cert $cert -FilePath "$dir\fliQ-dev.cer" -Force | Out-Null
        $options = @()
        $package = "$dir\fliQ-dev.msix"
    }
    & "$SdkBin\SignTool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint @options $unsigned
    if ($LASTEXITCODE) { throw 'MSIX signing failed.' }
    Move-Item -LiteralPath $unsigned -Destination $package -Force
    Write-Output $package
} finally {
    Pop-Location
}
