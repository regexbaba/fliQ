# Windows 11 context menu

The x64 workspace builds fliq_shell.dll beside fliqw.exe. The signed sparse MSIX contains identity metadata and three icons derived from assets/icon.png. The executable and DLL stay in the external installation directory. The built-in Windows 10 fallback and portable installs use the existing HKCU registration. A classic-only install on Windows 11 still uses **Show more options**.

## How the extension works

The package declares a desktop4 context menu with a desktop5 file verb, backed by a COM surrogate. The root fliQ command uses GetState and GetTitle to collect the current file extensions. EnumSubCommands returns a snapshot of the common operations in first-file order. Unsupported selections, folders and selections with no shared operation are hidden. The menu reads an embedded copy of assets/formats.json. The worker still checks file content.

Invoke validates the supplied IShellItemArray again. One fliqw.exe receives all absolute paths, via regular arguments or one JSON message on standard input for large selections. The queue's 1 MiB request limit still applies. The DLL resolves the worker relative to its own loaded module. The windows 0.101 dependency exposes the implement macro through windows-core/proc-macros.

See Microsoft's [Explorer integration guide](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer), [ExplorerCommandVerb sample](https://github.com/microsoft/Windows-classic-samples/blob/main/Samples/Win7Samples/winui/shell/appshellintegration/ExplorerCommandVerb/ExplorerCommandVerb.cpp) and [class factory sample](https://github.com/microsoft/Windows-classic-samples/blob/main/Samples/Win7Samples/winui/shell/appshellintegration/ExplorerCommandVerb/dll.cpp).

## Build and test without registration

Use x64 Windows PowerShell 5.1, the Windows SDK with MakeAppx and SignTool, and stable Rust with MSVC. Run from the repository root.

~~~powershell
cargo build --workspace --release --locked
cargo test --workspace --locked --all-targets
cargo test --locked -p fliq-shell --test activation -- --ignored
.\scripts\build-shell-package.ps1 -Development
~~~

The activation test loads the release DLL directly and sends two real Shell selections to an isolated worker. It does not install an MSIX or change Explorer settings.

The development script creates or reuses a non-exportable, three-month code-signing key in CurrentUser\My with friendly name **fliQ local development only**. It produces dist\shell\fliQ-dev.msix and a public fliQ-dev.cer. It does not grant trust. The optional -SdkBin argument selects an x64 Windows SDK bin directory.

## Optional live test on a dedicated Windows 11 account

Only proceed if you intend to trust your own development certificate. Verify the certificate thumbprint and compare it with the package signer. Do not import certificates from arbitrary downloads. Follow [Microsoft's per-user trust instructions](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps) for the public certificate you built. If policy rejects it, leave the classic fallback in place.

~~~powershell
Get-AuthenticodeSignature .\dist\shell\fliQ-dev.msix | Format-List Status,SignerCertificate
Get-PfxCertificate .\dist\shell\fliQ-dev.cer | Format-List Subject,Thumbprint
.\scripts\dev-install.ps1 -ShellPackage .\dist\shell\fliQ-dev.msix
Get-AppxPackage -Name fliQ.Shell
~~~

The first installation uses Add-AppxPackage -Path with the signed MSIX and -ExternalLocation with the directory containing both binaries and the DLL. The [Add-AppxPackage reference](https://learn.microsoft.com/en-us/powershell/module/appx/add-appxpackage) describes a separate -Register parameter set for an existing manifest. To repair a registration owned by this installation, use the installed manifest with -Register -DisableDevelopmentMode -ExternalLocation.

~~~powershell
.\scripts\register-shell.ps1 -InstallDir "$env:LOCALAPPDATA\Programs\fliQ-dev" -Repair
~~~

1. Open a fresh Explorer window and right-click a WebP file. Check that fliQ appears in the first menu and offers **Convert to PNG**.
2. Select JPEG and PNG files. Check the shared WebP, ICO, compress and strip commands. Select an unsupported file or a directory and verify that fliQ is hidden.
3. Convert 50 files and confirm one invocation, one batch summary and intact originals. Check filenames with spaces and Turkish characters.
4. Run .\scripts\dev-uninstall.ps1. Confirm that Get-AppxPackage -Name fliQ.Shell returns nothing and the menu disappears. If you opted into certificate trust, remove only the test certificate with the matching thumbprint from Trusted People. Remove its personal signing key when retired.
5. On Windows 10 check that the classic menu works without sparse registration.

**Pending live verification.** Direct COM tests do not establish Explorer's call order for GetState, GetTitle and EnumSubCommands, Windows' menu placement or shell cache refresh. The installed-manifest repair path and surrogate DLL release during upgrades also need live tests. Windows controls the exact placement of each app's entry.

## Production signing and packaging

Use a trusted code-signing certificate or an approved signing service. Keep Identity Publisher in installer/AppxManifest.xml, the msix publisher in installer/fliqw.manifest and the publisher check in scripts/register-shell.ps1 aligned with the exact certificate subject. Rebuild the workspace after changing them. Keep the package name, application ID and COM CLSID stable. Increase the numeric Cargo version for package upgrades. Preview suffixes do not create a separate MSIX version.

- **Own certificate.** Run .\scripts\build-shell-package.ps1 -Thumbprint $thumbprint -TimestampUrl $timestampUrl using a certificate from CurrentUser\My and the issuer's RFC 3161 service. The script signs with SHA-256. See [Microsoft's SignTool guide](https://learn.microsoft.com/en-us/windows/msix/package/sign-app-package-using-signtool).
- **SignPath.** Run .\scripts\build-shell-package.ps1 -ForExternalSigning. Submit dist\shell\fliQ.unsigned.msix through the approved [MSIX signing configuration](https://docs.signpath.io/artifact-configuration/reference) and return the signed file as dist\shell\fliQ.msix. Keep keys and service credentials outside the repository. No signing service is configured by default.

Sign the external EXEs and DLL separately. Verify the returned MSIX and build the installer with the signed package.

~~~powershell
signtool verify /pa /v .\dist\shell\fliQ.msix
.\scripts\package.ps1 -Tag $releaseTag -ShellPackage .\dist\shell\fliQ.msix
~~~

Sign the installer before publishing final checksums. The release workflow consumes dist\shell\fliQ.msix when supplied by a production signing step. Without that input it explicitly warns and packages only the classic menu. Never distribute the development certificate or unsigned input as a release.
