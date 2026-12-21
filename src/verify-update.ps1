# Embedded by updates.rs. All paths are passed separately, never interpolated into code.
$ErrorActionPreference = 'Stop'
function Get-TrustedSigner([string]$Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    $cert = $signature.SignerCertificate
    if ($signature.Status -ne 'Valid' -or $signature.SignatureType -ne 'Authenticode' -or
        !$cert -or !$signature.TimeStamperCertificate -or $cert.Subject -eq $cert.Issuer) {
        throw 'Expected a trusted, timestamped Authenticode signature.'
    }
    return [Convert]::ToBase64String($cert.RawData)
}
try {
    $current = Get-TrustedSigner $env:FLIQ_CURRENT_EXE
    if ($env:FLIQ_SETUP_EXE) {
        $signer = Get-TrustedSigner $env:FLIQ_SETUP_EXE
        $info = (Get-Item -LiteralPath $env:FLIQ_SETUP_EXE).VersionInfo
        if ($signer -cne $current -or $info.ProductName.TrimEnd() -cne 'fliQ' -or
            $info.FileDescription.TrimEnd() -cne 'fliQ Setup' -or $info.ProductVersion.TrimEnd() -cne $env:FLIQ_SETUP_VERSION) {
            throw 'Unexpected publisher, product or version.'
        }
    }
    exit 0
} catch {
    exit 1
}
