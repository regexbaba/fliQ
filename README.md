![fliQ](https://github.com/regexbaba/fliQ/raw/main/logo.jpeg)

# fliQ

Convert one or more files to common formats from the Windows Explorer right-click menu.

**status: early development**

## Install

Download the Windows x64 installer or portable ZIP and `SHA256SUMS.txt` from the same [release](https://github.com/regexbaba/fliQ/releases).
Compare `Get-FileHash -Algorithm SHA256 .\<downloaded-file>` with the matching entry before opening the download.
Preview builds are unsigned. Microsoft Defender SmartScreen may warn that the publisher is unknown.
If the source or checksum is unexpected, stop and discard the download.

- **Installer** — Run the setup executable. It installs for the current user under `%LOCALAPPDATA%\Programs\fliQ` and registers the Explorer menu. Run a newer installer to upgrade in place.
- **Portable ZIP** — Extract the entire archive to a permanent folder. Open PowerShell there and run `.\fliq.exe register` to enable the menu. Use one installation at a time.

### Uninstall

For an installed copy, open **Settings → Apps → Installed apps**, select **fliQ** and choose **Uninstall**.
For a portable copy, run `.\fliq.exe unregister` from its folder before removing the folder.
User data under `%APPDATA%\fliQ` and logs under `%LOCALAPPDATA%\fliQ` are preserved.

## Explorer menu

Keep both executables together. Run `fliq register` to enable the menu for the current user.
Right-click an image and choose **fliQ**. On Windows 11, first choose **Show more options**.
Run `fliq unregister` from the same directory before moving or removing the binaries.

The windowless executable logs errors to `%LOCALAPPDATA%\fliQ\logs\fliq.log`.
It keeps the active file and two backups, up to 1 MiB each.

## Convert files

```powershell
fliq convert photo.jpg "second photo.webp" --to png
```

Supported formats are PNG, JPEG (jpg or jpeg), WebP, GIF, BMP, TIFF (tif or tiff) and ICO.
The CLI checks file signatures first and warns when it falls back to the extension.
It skips matching formats and keeps originals. Outputs go beside each input, with suffixes from (1) through (999) when needed.

JPEG uses quality 90 and a white background. WebP uses lossy quality 85 by default.
ICO fits the image into a transparent 256 by 256 square. GIF input uses only the first frame.
The command exits with 0 on success or 1 if any file fails. Invalid command syntax returns 2.

## Build on Windows

Install stable Rust through rustup and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Use the x86_64-pc-windows-msvc host.

```powershell
cargo build --release
.\target\release\fliq.exe --help
cargo test
```

The console binary is `fliq.exe`. The windowless binary is `fliqw.exe`.

To regenerate the multi-size Windows icon from the original square mark, run `.\scripts\make-icon.ps1`.
To package a release, build both binaries and run `.\scripts\package.ps1 -Tag v0.0.1-preview -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'` with the tag matching Cargo.toml and CHANGELOG.md.

Run `.\scripts\dev-install.ps1` to install both binaries and a Start menu shortcut for the current user. Run `.\scripts\dev-uninstall.ps1` to remove them.

[MIT license](LICENSE)
