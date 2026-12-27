<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/fliq-dark.svg">
    <img src="assets/fliq-light.svg" alt="fliQ" width="240">
  </picture>
</p>

# fliQ

**Convert, resize and shrink files from the right-click menu of Windows.** Right-click a file, choose **fliQ** and pick what you need. The result appears next to the original, which stays as it was.

Pictures, videos, music, PDFs, documents and spreadsheets work the same way, one file or hundreds at once. Everything happens on your computer. fliQ is free, open source and written in Rust.

![Windows 11 File Explorer illustration showing a right-click on lake.webp, Show more options, fliQ, Convert to PNG, and lake.png beside the original](assets/windows-explorer-webp-to-png.gif)

[Install](#install) · [Resize a picture](#resize-a-picture) · [Supported formats](#supported-formats) · [Command line](#command-line) · [Guide](https://github.com/regexbaba/fliQ/blob/main/docs/guide.md) · [Changelog](https://github.com/regexbaba/fliQ/blob/main/CHANGELOG.md) · [Website](https://fliqconvert.vercel.app/en)

## What it does

**Resize pictures**

- Type a width, a height or a percentage and see the new size and file size before you start.
- Crop or stretch a picture into another shape, or place it on a color, on its own general color or on a transparent background.
- Save it as JPEG, PNG or WebP and keep it below a file size, all in one step.

**Convert and clean up pictures**

- Convert between JPEG, PNG, WebP, GIF, BMP, TIFF and ICO. Open HEIC, AVIF and SVG.
- Compress a picture, or fit it into a file size such as 500 KB.
- Remove the location and other metadata without touching the pixels.
- Combine pictures into one PDF.

**Prepare pictures and videos for social media**

- Turn them into 9:16, 4:5, 3:4, 2:3, 1:1, 16:9, 4:3 or 3:2 in the size to publish, such as 1080 × 1920 for Reels, TikTok and Shorts.
- Crop what does not fit, or show the whole picture in front of a blurred copy, white or black.

**Video and audio**

- Convert MP4, MOV, MKV, AVI and WebM, make a GIF, or save the sound as MP3.
- Compress a video or fit it into a size limit.
- Convert between MP3, M4A, WAV, FLAC and OGG.

**PDF and documents**

- Merge, split and compress PDFs, pull out pages, or save the pages as pictures.
- Add a password, or remove one that you know.
- Save the text of a PDF, a scan or a photo as a text file.
- Convert Word, PowerPoint, Excel, OpenDocument, Markdown and CSV files.

## Resize a picture

Right-click a JPEG, PNG, WebP, HEIC or AVIF file and choose **fliQ → Resize…**.

![The Resize window for a photo of 1600 × 1000 pixels. It becomes a square of 1000 × 1000 pixels on a white background, saved as WebP. The preview shows the sizes before and after.](assets/resize-window.png)

1. Type a width or a height. The other side follows. **Percentage** makes the picture smaller or larger, up to 400%.
2. To set both sides yourself, turn off **Keep proportions** and choose what happens to a picture of another shape.
3. If you like, choose another format or a file size limit.
4. Check the preview and choose **Start**. The result is a copy such as `holiday-1000x1000.webp`.

Select several pictures to give all of them the same settings. For the size you use most, the menu also has a quick **Resize** entry that asks nothing. Its size is in the settings of fliQ.

## Set other options for one job

**fliQ → Custom…** opens the same window with everything that fits the selected files: social media formats, size, file size, PDF pages, passwords or text. File size limits for WhatsApp, Discord and mail are ready to pick. Your saved settings stay as they are.

![The Custom window with the picture formats 9:16, 4:5, 3:4, 2:3, 1:1, 16:9, 4:3 and 3:2, their sizes, and a preview of the photo](assets/custom-window.png)

## Install

**Public beta v0.3.0-beta.9** for Windows 10 and 11 x64. The [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) converts pictures only.

### Installer

Download [fliq-0.3.0-beta.9-setup-x64.exe](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.9/fliq-0.3.0-beta.9-setup-x64.exe) and run it. It installs for your user, without administrator rights. To upgrade, run a newer installer. Your settings and history stay.

### Portable ZIP

Extract [the portable ZIP](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.9/fliq-0.3.0-beta.9-portable-x64.zip) to a permanent folder and run `.\fliq.exe register` there to add the menu. Run `.\fliq.exe unregister` before you move or delete the folder.

### If Windows shows a warning

Version 0.3.0-beta.9 is unsigned, so Microsoft Defender SmartScreen may warn about an unknown publisher. Download only from the [GitHub release](https://github.com/regexbaba/fliQ/releases/tag/v0.3.0-beta.9). Compare the output below with [SHA256SUMS.txt](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.9/SHA256SUMS.txt), and stop if it differs.

```powershell
Get-FileHash -Algorithm SHA256 .\fliq-0.3.0-beta.9-setup-x64.exe
```

### Extra tools

Most pictures, spreadsheets and SVG drawings need nothing else. The other files use these tools:

| For | Tool | How you get it |
| --- | --- | --- |
| Video and audio | FFmpeg | fliQ uses a suitable copy on your computer, or offers a download of about 80 MB |
| Everything that opens a PDF | PDFium | fliQ offers a download of about 4 MB |
| HEIC photos | HEIF Image Extensions | [Microsoft Store](https://apps.microsoft.com/detail/9pmmsr1cgpwg) |
| Word, PowerPoint, Excel and OpenDocument to PDF | LibreOffice | [libreoffice.org](https://www.libreoffice.org/download/download-libreoffice/) |
| Markdown | Pandoc, and for PDF an engine such as Typst | [pandoc.org](https://pandoc.org/installing.html) |

fliQ asks before it downloads anything and checks each download against a built-in SHA-256 hash.

### Uninstall

In Windows, open **Settings → Apps** and choose **fliQ → Uninstall**. Converted files always stay. Settings, history and logs stay unless you choose to remove them.

## Use it

1. Select one or more files in File Explorer.
2. Right-click them and choose **fliQ**. On Windows 11, choose **Show more options** first or press **Shift+F10**.
3. Pick a format or an action. The result appears in the same folder.

If a name is taken, fliQ adds a number instead of overwriting the file. A notification shows the result and opens the folder.

Open **fliQ** from the Start menu for the rest:

- **Operations** follows running jobs, runs failed or interrupted files again and moves unwanted results to the Recycle Bin.
- **Conversion** sets the quality, sizes and your own image profiles, such as a blog cover.
- **Right-click menu** hides actions you never use and changes the order of the formats.
- **Tools and updates** installs FFmpeg and PDFium and looks for a new version of fliQ.

The app is available in English and Turkish.

## Supported formats

The menu offers these conversions. The command line also accepts every pair of PNG, JPEG, WebP, GIF, BMP, TIFF and ICO.

<!-- formats:start -->
| Input | Extensions | Explorer conversions | Other actions |
| --- | --- | --- | --- |
| AVI | .avi | MP4 | Extract audio, Compress video, Fit video to size, Custom |
| AVIF | .avif | JPEG, PNG, WebP, PDF | Resize, Resize window, Fit file size, Combine into PDF, Extract text, Custom |
| BMP | .bmp | PNG, JPEG, WebP, PDF | Combine into PDF, Extract text |
| CSV | .csv | XLSX | — |
| DOCX | .docx | PDF | — |
| FLAC | .flac | MP3, M4A, WAV, OGG | — |
| GIF | .gif | PNG, JPEG, WebP, PDF | Combine into PDF |
| HEIC | .heic, .heif | JPEG, PNG, WebP, PDF | Resize, Resize window, Fit file size, Combine into PDF, Extract text, Custom |
| ICO | .ico | PNG | Combine into PDF |
| JPEG | .jpg, .jfif, .jpeg | PNG, WebP, ICO, PDF | Compress, Resize, Resize window, Fit file size, Remove metadata, Combine into PDF, Extract text, Custom |
| M4A | .m4a | MP3, WAV, FLAC | — |
| Markdown | .md | HTML, PDF, DOCX | — |
| MKV | .mkv | MP4 | Extract audio, Compress video, Fit video to size, Custom |
| MOV | .mov | MP4 | Extract audio, Compress video, Fit video to size, Custom |
| MP3 | .mp3 | M4A, WAV, OGG | — |
| MP4 | .mp4 | MP3, GIF, WebM, MOV | Extract audio, Compress video, Fit video to size, Custom |
| ODT | .odt | PDF | — |
| OGG | .ogg | MP3, M4A, WAV, FLAC | — |
| PDF | .pdf | PNG, JPEG | Merge PDFs, Split PDF, Extract PDF pages, Compress PDF, Extract text, Custom |
| PNG | .png | JPEG, WebP, ICO, PDF | Compress, Resize, Resize window, Fit file size, Remove metadata, Combine into PDF, Extract text, Custom |
| PPTX | .pptx | PDF | — |
| SVG | .svg | PNG, JPEG, ICO, PDF | Combine into PDF |
| TIFF | .tiff, .tif | PNG, JPEG, WebP, PDF | Combine into PDF, Extract text |
| WAV | .wav | MP3, M4A, FLAC, OGG | — |
| WebM | .webm | MP4, MP3 | Extract audio, Compress video, Fit video to size, Custom |
| WebP | .webp | PNG, JPEG, GIF, ICO, PDF | Compress, Resize, Resize window, Fit file size, Remove metadata, Combine into PDF, Extract text, Custom |
| XLSX | .xlsx | PDF, CSV, JSON | — |
<!-- formats:end -->

Good to know:

- fliQ reads AVIF, HEIC and SVG but does not write them.
- GIF, WebP and PNG keep their animation when converted to each other. Other formats get the first frame, and fliQ says so.
- **Extract text** uses the text recogniser of Windows and the languages installed there.
- PDF tools copy pages without turning them into pictures. Bookmarks, signatures and forms may not carry over.

## Command line

Everything in the menu also works in a terminal. Open one in the folder of fliQ, which is `%LOCALAPPDATA%\Programs\fliQ` after setup. Add `--help` to any command for its options.

```powershell
# Pictures
.\fliq.exe convert photo.heic scan.webp --to jpg
.\fliq.exe resize --size 1920x1080 photo.jpg
.\fliq.exe resize --exact 1200x photo.jpg
.\fliq.exe resize --exact 1000x1000 --shape "#ffffff" --to webp photo.jpg
.\fliq.exe fit-size --kb 500 photo.jpg
.\fliq.exe strip photo.jpg

# Ready to publish
.\fliq.exe aspect --ratio 9:16 photo.jpg clip.mp4
.\fliq.exe aspect --ratio 4:5 --fill blur photo.jpg

# Video and audio
.\fliq.exe convert "home movie.mkv" --to mp4
.\fliq.exe compress-video --quality balanced clip.mp4
.\fliq.exe fit-video --kb 25000 clip.mp4
.\fliq.exe extract-audio clip.mp4

# PDF and documents
.\fliq.exe merge-pdf cover.pdf report.pdf
.\fliq.exe extract-pages --pages "1,3-5" manual.pdf
.\fliq.exe compress-pdf manual.pdf
.\fliq.exe lock-pdf contract.pdf
.\fliq.exe extract-text scan.jpg manual.pdf
.\fliq.exe convert data.csv --to xlsx
```

The exit code is 0 on success, 1 if a file fails and 2 for an invalid command. Each error has a code such as `FQ-103`, which the [error code page](https://fliqconvert.vercel.app/en/errors) explains. The [guide](https://github.com/regexbaba/fliQ/blob/main/docs/guide.md) covers every action, setting and limit.

## Privacy

Your files never leave your computer. There is no account and no telemetry. fliQ goes online only to look for updates, to download a tool or to open a page, and only when you ask it to. Automatic update checks are off until you turn them on. PDF passwords are never written to the settings, the history or the log.

## macOS and Linux

Both can be built from source and are still in development. They add fliQ to Finder, Nautilus, Nemo and Dolphin. Video, audio, HEIC and text extraction need Windows. See [macOS and Linux](https://github.com/regexbaba/fliQ/blob/main/docs/guide.md#macos-and-linux-development-build) in the guide.

## FAQ

**Where is the menu on Windows 11?** Right-click a file and choose **Show more options**, or press **Shift+F10**. Unsigned apps cannot appear in the short menu.

**Why is there no compressed copy?** The file was already small. fliQ keeps a copy only if it saves at least 3%.

**Can it open a PDF when I forgot the password?** No. It only removes a password that you enter.

**Does removing metadata hide everything in a picture?** It removes the location and the descriptive data. What the picture shows and its file name stay the same.

**Which systems have been tested?** Every push tests the installer, upgrades and removal on a clean Windows computer at GitHub. Feedback from Windows 10 is especially welcome.

## Feedback

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Request a feature](https://github.com/regexbaba/fliQ/issues/new?template=feature_request.yml)

English and Turkish are welcome. Reports are public, so remove private information, file paths and names first. For a security problem, follow the [security policy](https://github.com/regexbaba/fliQ/blob/main/SECURITY.md) instead.

## Code signing policy

Current releases are unsigned. Stable releases after v0.1.0 require a production signature, and the release workflow stops without one. fliQ intends to apply to the [SignPath Foundation](https://signpath.org/), which provides free code signing for open source projects. No certificate has been issued, so treat any copy that claims a fliQ signature as untrusted until this section says otherwise.

- **What will be signed**: only binaries that GitHub Actions builds from a tagged commit in this repository. Bundled third-party files keep their own signatures.
- **Roles**: [regexbaba](https://github.com/regexbaba) maintains the source, reviews outside contributions and approves each release.
- **Privacy**: fliQ contacts other systems only when you ask it to. That covers update checks (automatic checks are off by default), optional tool downloads and pages you open in the browser. Conversions stay on your computer.

## Build on Windows

Install stable Rust through rustup and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Use the x86_64-pc-windows-msvc host.

```powershell
cargo build --workspace --release
.\target\release\fliq.exe --help
cargo test --workspace
```

The conversion engine, command line, menu extension (`fliq_shell.dll`) and the back end of the settings app are written in Rust. The settings window itself is plain HTML, CSS and JavaScript in Tauri.

To package a release, build the release workspace and run `.\scripts\package.ps1 -Tag v0.3.0-beta.9 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'` with the tag matching Cargo.toml and CHANGELOG.md. For a development install with a Start menu shortcut, run `.\scripts\dev-install.ps1`, and `.\scripts\dev-uninstall.ps1` to remove it. `.\scripts\make-icon.ps1` builds the Windows icon from the original mark. See [CONTRIBUTING.md](https://github.com/regexbaba/fliQ/blob/main/CONTRIBUTING.md) for the checks and [signing a release](https://github.com/regexbaba/fliQ/blob/main/docs/guide.md#signing-a-windows-release) for certificates.

[MIT license](LICENSE)

This software is based in part on the work of the Independent JPEG Group. See [third-party notices](THIRD-PARTY-NOTICES.txt) and [dependency licenses](THIRD_PARTY_LICENSES.md).
