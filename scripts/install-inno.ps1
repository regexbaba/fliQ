# Installs the pinned Inno Setup compiler on a GitHub-hosted runner and sets ISCC.
$ErrorActionPreference = 'Stop'
if ($env:TEST_RUNNER -ne 'github-hosted') { throw 'Requires a GitHub-hosted runner.' }
$PSNativeCommandUseErrorActionPreference = $false
choco install innosetup -y --version=6.7.4 --allow-downgrade --no-progress
$compiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (!(Test-Path $compiler)) {
  # Use the pinned upstream compiler if the Chocolatey mirror lags.
  $setup = "$env:RUNNER_TEMP\inno.exe"
  Invoke-WebRequest https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe -OutFile $setup
  if ((Get-FileHash $setup).Hash -ne 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C') { throw 'Unexpected compiler download' }
  $dir = "$env:RUNNER_TEMP\inno6"
  $process = Start-Process $setup -WindowStyle Hidden -ArgumentList "/PORTABLE=1 /CURRENTUSER /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=$dir" -Wait -PassThru
  if ($process.ExitCode) { throw 'Inno Setup installation failed' }
  $compiler = "$dir\ISCC.exe"
}
"ISCC=$compiler" >> $env:GITHUB_ENV
exit 0
