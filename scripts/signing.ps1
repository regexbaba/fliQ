#requires -Version 5.1
# Use only a preselected production certificate in the current user's store.
function Get-FliqSigningOptions {
    param(
        [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint,
        [Parameter(Mandatory)][uri]$TimestampUrl,
        [string]$SdkBin
    )
    if ($TimestampUrl.Scheme -ne 'https' -or $TimestampUrl.UserInfo -or
        $TimestampUrl.AbsoluteUri -match '["$]') { throw 'Use an HTTPS timestamp service.' }
    $certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$Thumbprint" -ErrorAction Stop
    if (!$certificate.HasPrivateKey -or $certificate.Subject -eq $certificate.Issuer -or
        $certificate.NotBefore -gt (Get-Date) -or $certificate.NotAfter -lt (Get-Date) -or
        !(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object Thumbprint -EQ $Thumbprint)) {
        throw 'A current, non-self-signed code signing certificate with a private key is required.'
    }
    if (!$SdkBin) {
        $sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
            Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
        if (!$sdk) { throw 'Install Windows SDK SignTool or provide -SdkBin.' }
        $SdkBin = $sdk.DirectoryName
    }
    $tool = (Get-Item -LiteralPath "$SdkBin\signtool.exe" -ErrorAction Stop).FullName
    if ($tool.Contains('$')) { throw 'Unsupported SignTool path.' }
    $argsList = @('sign','/fd','SHA256','/sha1',$certificate.Thumbprint,'/tr',$TimestampUrl.AbsoluteUri,'/td','SHA256')
    $inno = '/Sfliq=$q{0}$q sign /fd SHA256 /sha1 {1} /tr $q{2}$q /td SHA256 $f' -f $tool,$certificate.Thumbprint,$TimestampUrl.AbsoluteUri
    return @{ Tool=$tool; Arguments=$argsList; Thumbprint=$certificate.Thumbprint; Inno=$inno }
}

function Assert-FliqSignature {
    param([string]$Path, [hashtable]$Signing)
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or $signature.SignatureType -ne 'Authenticode' -or
        !$signature.TimeStamperCertificate -or $signature.SignerCertificate.Thumbprint -ne $Signing.Thumbprint) {
        throw "Untrusted, untimestamped or unexpected signature on $Path."
    }
}

function Set-FliqSignature {
    param([string]$Path, [hashtable]$Signing)
    $parameters = $Signing.Arguments
    & $Signing.Tool @parameters $Path
    if ($LASTEXITCODE -ne 0) { throw "Signing failed for $Path." }
    Assert-FliqSignature $Path $Signing
}
