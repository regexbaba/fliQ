$installDir = Join-Path $env:LOCALAPPDATA 'Programs\fliQ-dev'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'fliQ (dev).lnk'
$consoleExe = Join-Path $installDir 'fliq.exe'
$windowExe = Join-Path $installDir 'fliqw.exe'

function Stop-FliqDev {
    param([switch]$AllInstances)
    Get-Process -Name fliqw -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $windowExe -or $AllInstances } |
        ForEach-Object {
            $_.Kill()
            if (-not $_.WaitForExit(5000)) { throw 'Could not stop fliqw.exe.' }
        }
}

function Invoke-FliqRegistration {
    param([ValidateSet('register', 'unregister')][string]$Command)

    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $consoleExe
    $info.Arguments = $Command
    $info.WorkingDirectory = $installDir
    $info.UseShellExecute = $false
    $info.RedirectStandardError = $true
    $process = [System.Diagnostics.Process]::Start($info)
    try {
        $message = $process.StandardError.ReadToEnd().Trim()
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) {
            throw "fliq $Command failed ($($process.ExitCode)) $message"
        }
    } finally {
        $process.Dispose()
    }
}
