<p align="center"><img src="assets/logo.png" alt="fliQ" width="360"></p>

# fliQ

Right-click images in Windows Explorer to convert, compress or remove metadata. fliQ works locally, keeps your originals and writes each result beside its source.

![Illustrated right-click flow from a WebP file through the fliQ menu to a new PNG](assets/right-click.gif)

## Install

Choose one installation method for Windows 10 or 11 x64.

### Installer

Download [fliq-0.1.0-setup-x64.exe](https://github.com/regexbaba/fliQ/releases/download/v0.1.0/fliq-0.1.0-setup-x64.exe). Setup installs for your user under `%LOCALAPPDATA%\Programs\fliQ` and registers the classic Explorer menu. Run a newer installer to upgrade in place.

### Portable ZIP

Extract [the portable ZIP](https://github.com/regexbaba/fliQ/releases/download/v0.1.0/fliq-0.1.0-portable-x64.zip) to a permanent folder. In that folder, run `.\fliq.exe register` from PowerShell. The CLI works without registration.

### WinGet

The package is pending submission to the community repository. Once it is listed, run:

```powershell
winget install --id fliQ.fliQ --exact --scope user
```

### SmartScreen and download verification

Version 0.1.0 is unsigned. Microsoft Defender SmartScreen may warn about an unknown publisher. Download only from the [GitHub release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0). Compare the output below with the matching entry in [SHA256SUMS.txt](https://github.com/regexbaba/fliQ/releases/download/v0.1.0/SHA256SUMS.txt). Stop if the source or checksum differs.

```powershell
Get-FileHash -Algorithm SHA256 .\fliq-0.1.0-setup-x64.exe
```

### Uninstall

In **Settings → Apps**, select **fliQ → Uninstall**. You can choose whether to delete settings and logs separately. Both are kept by default and during silent removal.
For portable installations run `.\fliq.exe unregister` before deleting or moving the folder.

## Supported formats

Explorer offers these common targets. The CLI accepts every pair of the seven formats. Matching formats are skipped.

<!-- formats:start -->
| Input | Extensions | Explorer conversions | Other actions |
| --- | --- | --- | --- |
| BMP | .bmp | PNG, JPEG, WebP | — |
| GIF | .gif | PNG, JPEG, WebP | — |
| ICO | .ico | PNG | — |
| JPEG | .jpg, .jfif, .jpeg | PNG, WebP, ICO | Compress, Remove metadata |
| PNG | .png | JPEG, WebP, ICO | Compress, Remove metadata |
| TIFF | .tiff, .tif | PNG, JPEG, WebP | — |
| WebP | .webp | PNG, JPEG, GIF, ICO | Compress, Remove metadata |
<!-- formats:end -->

## Explorer menu

Keep both executables together. Run `fliq register` to enable the menu for the current user.
Right-click an image and choose **fliQ**. On Windows 11, first choose **Show more options**.
Run `fliq unregister` from the same directory before moving or removing the binaries.

The windowless executable logs errors to `%LOCALAPPDATA%\fliQ\logs\fliq.log`.
It keeps the active file and two backups, up to 1 MiB each.

## Explorer batches

Explorer may start one process per selected file. One per-user worker accepts requests over a local named pipe. It waits 300 ms after the last request, skips duplicate file and target pairs in pending or active work, and processes the batch on a Rayon pool limited to the available logical processors. New requests can queue during conversion. The worker exits after three idle seconds.

Each batch has one summary notification. Batches larger than 20 also show progress.
**Open folder** selects the first successful output in Explorer. The installer and developer installation provide the `fliQ.fliQ` Start menu shortcut for notifications. If you use an older portable registration, run `.\fliq.exe register` again to add the per-user `fliq-open:` handler. Without a registered application identity, Windows may not show notifications.

To support clicks after the worker exits, fliQ stores the first output path under a random identifier in `%LOCALAPPDATA%\fliQ\actions`. Links expire after seven days. Expired records are removed when the next folder action is created. Unregistering removes the handler owned by this installation.

## Convert files

```powershell
fliq convert photo.jpg "second photo.webp" --to png
```

Supported formats are PNG, JPEG (jpg or jpeg), WebP, GIF, BMP, TIFF (tif or tiff) and ICO.
The CLI checks file signatures first and warns when it falls back to the extension.
It skips matching formats and keeps originals. Outputs go beside each input, with suffixes from (1) through (999) when needed.

JPEG uses quality 90 and a white background. WebP uses lossy quality 85 by default.
ICO files include 16, 32, 48 and 256 pixel frames with transparent padding. The largest frame uses PNG compression. GIF input uses only the first frame.
The command exits with 0 on success or 1 if any file fails. Invalid command syntax returns 2.
The console runs its own parallel conversions without the Explorer queue. It reports results in argument order.

## Compress and remove metadata

```powershell
fliq compress photo.jpeg picture.png image.webp
fliq strip photo.jpeg picture.png image.webp
```

These actions are also available after the conversion options in the Explorer menu for JPEG, PNG and WebP.
Compression creates a `-compressed` copy only if it saves at least 3%. Otherwise the CLI reports `already optimised`.
JPEG compression applies EXIF orientation and uses MozJPEG. PNG optimisation is lossless. WebP compression preserves lossless mode or uses quality 80 for lossy input. Animated WebP compression is unsupported.

The **Remove location & metadata** action writes a `-clean` copy without re-encoding pixels.
It removes EXIF (including GPS), XMP and IPTC metadata and keeps ICC profiles.
Removing the JPEG orientation tag can change how viewers display the image. fliQ logs a warning in that case.

## Configuration

The first image operation creates `%APPDATA%\fliQ\config.toml` with these defaults.

```toml
jpeg_quality = 90
webp_quality = 85
webp_lossless = false
compress_jpeg_quality = 82
max_threads = 0
notifications = true
```

JPEG quality accepts 1–100 and WebP quality accepts 0–100. Set `max_threads` to zero for all available logical processors or a positive limit. Set `notifications = false` to disable progress and summary toasts.
Unknown keys are ignored. Invalid settings fall back to defaults and are logged. If the TOML syntax is invalid, the entire file is ignored until corrected. Changes to worker limits and notifications take effect when the next worker starts.

## FAQ

**Where is the menu on Windows 11?** Right-click an image and choose **Show more options** or press **Shift+F10**.

**Where did the output go?** Look next to the input. If `photo.png` already exists, fliQ tries `photo (1).png` and continues through `(999)`.

**Why is there no compressed copy?** fliQ skips results that save less than 3%. Check the CLI output or the log for errors.

**Does removing metadata hide everything in a picture?** It removes embedded location and descriptive metadata. Visible content, the filename and the original file remain unchanged.

**Which environments have been tested?** See the [v0.1 QA record](https://github.com/regexbaba/fliQ/blob/main/docs/qa-v0.1.md). Fresh Windows 10 and 11 VM tests are pending.

## Build on Windows

Install stable Rust through rustup and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Use the x86_64-pc-windows-msvc host.

```powershell
cargo build --release
.\target\release\fliq.exe --help
cargo test
```

The console binary is `fliq.exe`. The windowless binary is `fliqw.exe`.

To regenerate the multi-size Windows icon from the original square mark, run `.\scripts\make-icon.ps1`.
To package a release, build both binaries and run `.\scripts\package.ps1 -Tag v0.1.0 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'` with the tag matching Cargo.toml and CHANGELOG.md.

Run `.\scripts\dev-install.ps1` to install both binaries and a Start menu shortcut for the current user. Run `.\scripts\dev-uninstall.ps1` to remove them.

[MIT license](LICENSE)

This software is based in part on the work of the Independent JPEG Group. See [third-party notices](THIRD-PARTY-NOTICES.txt) and [dependency licenses](THIRD_PARTY_LICENSES.md).
