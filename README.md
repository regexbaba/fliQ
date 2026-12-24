<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/fliq-dark.svg">
    <img src="assets/fliq-light.svg" alt="fliQ" width="240">
  </picture>
</p>

# fliQ

**Convert files directly in Windows File Explorer.** After setup, right-click a WebP image in its folder and choose **fliQ → Convert to PNG**. On Windows 11, choose **Show more options** first if fliQ is hidden. You never need to open a separate app or import files.

![Windows 11 File Explorer illustration showing a right-click on lake.webp, Show more options, fliQ, Convert to PNG, and lake.png beside the original](assets/windows-explorer-webp-to-png.gif)

fliQ works locally and saves each result next to the original. Convert images, videos, audio and documents, combine images into a PDF, compress images or remove metadata.

## Install

**Public beta v0.3.0-beta.6** for Windows x64. Prefer the [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) if you do not want to test beta features.

### Test the Windows beta

Try a conversion on copies of your files. On Windows 11, right-click a file and choose **Show more options → fliQ**. Check the output, try a batch and review the Operation center in Settings. Windows 10 feedback is especially welcome.

[Share beta feedback](https://github.com/regexbaba/fliQ/issues/new?template=beta_feedback.yml) · [Report a bug](https://github.com/regexbaba/fliQ/issues/new?template=bug_report.yml) · [Request a feature](https://github.com/regexbaba/fliQ/issues/new?template=feature_request.yml)

Reports are public. English and Turkish are welcome. Remove private information, file paths and usernames before posting. No files are required.


Choose one installation method for Windows 10 or 11 x64.

### Installer

Download [fliq-0.3.0-beta.6-setup-x64.exe](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.6/fliq-0.3.0-beta.6-setup-x64.exe). Setup installs for your user under `%LOCALAPPDATA%\Programs\fliQ` and registers the classic Explorer menu. Run a newer installer to upgrade in place.

### Portable ZIP

Extract [the portable ZIP](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.6/fliq-0.3.0-beta.6-portable-x64.zip) to a permanent folder. In that folder, run `.\fliq.exe register` from PowerShell. The CLI works without registration.

### WinGet

Use the installer or ZIP above for this beta. The stable package is pending submission to the community repository. Once it is listed, run:

```powershell
winget install --id fliQ.fliQ --exact --scope user
```

### SmartScreen and download verification

Version 0.3.0-beta.6 is unsigned. Microsoft Defender SmartScreen may warn about an unknown publisher. Download only from the [GitHub release](https://github.com/regexbaba/fliQ/releases/tag/v0.3.0-beta.6). Compare the output below with the matching entry in [SHA256SUMS.txt](https://github.com/regexbaba/fliQ/releases/download/v0.3.0-beta.6/SHA256SUMS.txt). Stop if the source or checksum differs.

```powershell
Get-FileHash -Algorithm SHA256 .\fliq-0.3.0-beta.6-setup-x64.exe
```

### Checking for Windows updates

Open **Settings → Updates → Check now** to check the public GitHub releases. **Check automatically** is off by default. When enabled, opening Settings checks at most once every 24 hours. The toggle takes effect immediately. The choice, last attempt and last available version are stored separately in `%APPDATA%\fliQ\updates.json`. A check sends the current version as part of the user agent. It sends no conversion history or file names.

Stable builds look for newer stable versions. Beta and preview builds also see newer prereleases. Settings looks at the 30 most recent releases, ignores drafts and compares semantic versions. A dot on Updates indicates a newer version.

**Update** requires confirmation and launches the normal Windows setup wizard. The installer must match the expected release, size and GitHub SHA-256 digest. Both the installed Settings executable and the downloaded installer must have valid, timestamped Authenticode signatures from the same non-self-signed certificate. The installer must also carry the expected fliQ product name, description and version. Save your edits and close Settings when setup starts.

Portable and unsigned copies use the **Releases** link for manual upgrades. Use the same link if the publisher rotates the signing certificate or a release lacks verifiable metadata. Do not run a download that fails verification.

### Report a problem from Settings

**Settings → Report a problem** opens the public GitHub bug form in your browser. The fliQ version, installation type and Windows version shown there are filled in for you. Choose the release channel yourself. fliQ adds no file names, paths, history or logs. Nothing is posted until you complete and submit the form with your GitHub account. For a security vulnerability, follow the [security policy](https://github.com/regexbaba/fliQ/blob/main/SECURITY.md) instead.

### Uninstall

In **Settings → Apps**, select **fliQ → Uninstall**. You can separately remove settings including usage counts, operation history including undo records, and diagnostic logs. All three are kept by default and during silent removal. Removing history leaves converted files and recovery backups in place.
For portable installations run `.\fliq.exe unregister` before deleting or moving the folder.

## Supported formats

Explorer offers these common targets. The CLI accepts every pair of the seven image formats. Matching formats are skipped.

<!-- formats:start -->
| Input | Extensions | Explorer conversions | Other actions |
| --- | --- | --- | --- |
| AVI | .avi | MP4 | Extract audio, Compress video, Fit video to size |
| BMP | .bmp | PNG, JPEG, WebP, PDF | Combine into PDF |
| CSV | .csv | XLSX | — |
| DOCX | .docx | PDF | — |
| FLAC | .flac | MP3, WAV, OGG | — |
| GIF | .gif | PNG, JPEG, WebP, PDF | Combine into PDF |
| HEIC | .heic, .heif | JPEG, PNG, WebP, PDF | Resize, Fit file size, Combine into PDF |
| ICO | .ico | PNG | Combine into PDF |
| JPEG | .jpg, .jfif, .jpeg | PNG, WebP, ICO, PDF | Compress, Resize, Fit file size, Remove metadata, Combine into PDF |
| M4A | .m4a | MP3, WAV, FLAC | — |
| Markdown | .md | HTML, PDF, DOCX | — |
| MKV | .mkv | MP4 | Extract audio, Compress video, Fit video to size |
| MOV | .mov | MP4 | Extract audio, Compress video, Fit video to size |
| MP3 | .mp3 | WAV, OGG | — |
| MP4 | .mp4 | MP3, GIF, WebM, MOV | Extract audio, Compress video, Fit video to size |
| ODT | .odt | PDF | — |
| OGG | .ogg | MP3, WAV, FLAC | — |
| PDF | .pdf | PNG, JPEG | Merge PDFs, Split PDF, Extract PDF pages |
| PNG | .png | JPEG, WebP, ICO, PDF | Compress, Resize, Fit file size, Remove metadata, Combine into PDF |
| PPTX | .pptx | PDF | — |
| SVG | .svg | PNG, JPEG, ICO, PDF | Combine into PDF |
| TIFF | .tiff, .tif | PNG, JPEG, WebP, PDF | Combine into PDF |
| WAV | .wav | MP3, FLAC, OGG | — |
| WebM | .webm | MP4, MP3 | Extract audio, Compress video, Fit video to size |
| WebP | .webp | PNG, JPEG, GIF, ICO, PDF | Compress, Resize, Fit file size, Remove metadata, Combine into PDF |
| XLSX | .xlsx | PDF, CSV, JSON | — |
<!-- formats:end -->

## Video and audio

Video and audio support is available in this beta. Re-register the menu after a portable upgrade. Image jobs never need FFmpeg.

fliQ uses an FFmpeg that is already on the computer when it is version 7 or newer, has `ffprobe.exe` beside it and includes the needed encoders. It looks in the usual folders and on `PATH`, including WinGet, Scoop and Chocolatey. Such a copy is not checked against a hash. Otherwise the first Explorer media job asks to download an optional ~80 MB [Win64 LGPL build](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45). Choose **Download** to proceed. If notifications are unavailable, run the CLI in a terminal and answer the prompt there. Declining or timing out keeps the pack uninstalled. The downloader uses Windows curl and tar. Downloads go to a staging directory in `%LOCALAPPDATA%\fliQ\ffmpeg`. The archive and runtime files must match the SHA-256 digests embedded from assets/formats.json. A changed cache is rejected. With fliQ closed, remove the affected hash directory and retry to download a clean copy.

```powershell
.\fliq.exe convert "home movie.mkv" --to mp4
.\fliq.exe convert "home movie.mp4" --to gif
.\fliq.exe extract-audio "home movie.mp4"
.\fliq.exe compress-video --quality balanced "home movie.mp4"
.\fliq.exe fit-video --kb 25000 "home movie.mp4"
.\fliq.exe convert recording.wav --to mp3
```

**Compress video** writes an H.264 MP4 with the first video track and optional AAC audio. Choose `small`, `balanced` or `high` in Settings or with `--quality`. The Windows video pack targets approximately 35%, 55% or 75% of the source bitrate respectively. Only savings of at least 3% produce a `-compressed.mp4` copy. Extra audio tracks and subtitles are omitted. Originals remain in place.

**Fit video to size** accepts 1–10,000,000 decimal KB. The default is 25,000 KB (25 MB). It budgets for audio when present, measures the encoded file, and retries at lower bitrates up to three times. It skips inputs already within the limit. If the target cannot be met, no oversized `-fitted.mp4` copy is published.

**Extract audio** creates an MP3 copy. The first video and audio streams are used. Additional tracks and subtitles are omitted. Compatible H.264 or HEVC video with AAC or no audio is copied into MP4 or MOV without re-encoding. The summary labels copied streams **remuxed (lossless)**. H.264 encoding tries NVIDIA, Intel, AMD and then OpenH264. The bundled OpenH264 encoder accepts up to 9,437,184 pixels per frame. An 8K source needs a compatible hardware encoder or a stream-copy path. fliQ does not reduce the resolution automatically. GIF conversion creates a palette first and uses it in a second pass at up to 15 fps and 720 pixels wide.

After installing the video and PDFium packs, run `cargo test -p fliq --lib real_video_limit_and_collision -- --ignored` and `cargo test -p fliq --lib merge_split_and_extract -- --ignored` to verify size limits, media streams, page order and output collisions.

For Explorer jobs with notifications enabled, choose **Cancel** on the progress notification to stop that conversion. fliQ removes unfinished output and keeps the source. For a local end-to-end test after installing the pack, run `cargo test --test media -- --include-ignored`.

## Documents, HEIC and SVG

Document, PDF, spreadsheet, SVG and HEIC support is available in this beta. Re-register the menu after a portable upgrade.

- **Markdown** uses [Pandoc](https://pandoc.org/installing.html) with Lua support for HTML, DOCX and PDF. PDF export also needs a PDF engine such as Typst. fliQ uses Pandoc's sandbox and replaces image references with their descriptions before export. Raw markup and YAML metadata are disabled to prevent documents from supplying renderer instructions.
- **Office documents** use [LibreOffice](https://www.libreoffice.org/download/download-libreoffice/) in headless mode for DOCX, ODT, PPTX and XLSX to PDF. Each conversion uses a separate profile.
- Install external tools separately. If a tool is missing, fliQ provides its download link. External conversions run in a private temporary directory with a 120-second timeout. fliQ publishes the completed file beside the original. To exercise both tools with long paths and real files, put Pandoc on PATH, install a PDF engine and LibreOffice, then run `cargo test -p fliq --test external_documents -- --ignored`.
- **PDF tools** use the same PDFium runtime as rendering. Merge at least two PDFs in CLI argument order or by file name from Explorer. Split writes one file per page under `<stem>-split`. Extract copies pages in the requested order, including repeats. Enter a comma-separated selection such as `3,1-2` in Settings or pass `--pages`. Page numbering starts at 1. The default selection is the first page. The output limit is 65,535 pages. These tools copy PDF pages without rasterizing them. Document-level bookmarks, signatures and interactive forms may not carry over. Check the output before sharing.
- **PDF to images**: Converting `pdf` to PNG or JPEG renders pages into a `<stem>-pages\` folder beside the source using an on-demand ~4 MB hash-verified [PDFium](https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F8206) build cached in `%LOCALAPPDATA%\fliQ\pdfium`. For a local end-to-end test after installing the pack, run `cargo test --test documents -- --include-ignored`.
- **Spreadsheets**: `csv` ↔ `xlsx` and `xlsx` → `json` conversions are built in. They operate on the first worksheet, preserve leading zeros in text values and avoid formula injection in both directions. Text that a spreadsheet program would run as a formula gets a leading apostrophe in the CSV. CSV files may use commas, semicolons or tabs. In files with semicolons, `12,50` is a number and `1.250` stays text because it is ambiguous. UTF-8, UTF-16 and, on Windows, the regional encoding are read. CSV output follows the decimal symbol of Windows: `;` and `12,5` where it is a comma, otherwise `,` and `12.5`.
- **Multipage TIFF**: Conversion to PDF keeps every page. Other image formats write one picture per page into a `<stem>-pages\` folder. Previews and masks stored in the file are left out.
- **SVG**: `svg` → PNG, JPEG, ICO and PDF conversions are built in and render drawings with `resvg` at 2× their default size.
- **HEIC / HEIF**: `heic` and `heif` → JPEG, PNG, WebP and PDF (plus **Resize**, **Fit file size** and **Image profiles**) decode through Windows WIC when the codec is available. If it is missing, install **HEIF Image Extensions** from the [Microsoft Store](https://apps.microsoft.com/detail/9pmmsr1cgpwg) and retry.
- **Combine into PDF**: Multi-select images in Explorer and choose **Combine into PDF** (or run `fliq combine-pdf ...`) to write one PDF with one page per image, sorted by filename. For a single image, choose **Convert to PDF**. The result of combining is named after the first image, such as `page1-combined.pdf`. JPEG photos keep their original data and quality. Location and other metadata are left out. Pages fit A4 unless an image states a print resolution. Numbers in names count by value, so `page 2` comes before `page 10`. Pages are written incrementally to a temporary file. The finished PDF appears only after every image succeeds.

```powershell
.\fliq.exe convert notes.md --to html
.\fliq.exe convert report.docx --to pdf
.\fliq.exe convert manual.pdf --to png
.\fliq.exe convert data.csv --to xlsx
.\fliq.exe convert logo.svg --to png
.\fliq.exe convert photo.heic --to jpg
.\fliq.exe combine-pdf page1.jpg page2.png diagram.svg
.\fliq.exe merge-pdf cover.pdf report.pdf
.\fliq.exe split-pdf manual.pdf
.\fliq.exe extract-pages --pages "1,3-5" manual.pdf
```

## Explorer menu

**Windows 11 development builds** can show fliQ directly in the modern context menu with a signed identity package. See [Windows 11 shell setup and signing](docs/windows-11-shell.md). The beta installer and the portable registration command use the classic menu.


Keep the converter and worker together. Run `fliq register` to enable the menu for the current user.
Right-click a supported file and choose **fliQ**. For the classic fallback on Windows 11, first choose **Show more options**.
Run `fliq unregister` from the same directory before moving or removing the binaries.

The windowless executable logs errors to `%LOCALAPPDATA%\fliQ\logs\fliq.log`.
It keeps the active file and two backups, up to 1 MiB each.

## Explorer batches

### Operation center on Windows

Open **Settings → Operations** or choose **Details** in a notification to follow Explorer batches. Progress counts finished tasks, including failures, cancelled files and skips. A merge or combine operation counts as one task. Expand a batch to inspect file names, results and errors. Animated files that kept only their first frame are counted and marked. After a batch stops, **Retry unfinished files** runs its failed, cancelled and interrupted files again with your current settings, so you can close a locked file or change a limit first. Results appear as a new batch. **Undo all listed** moves every listed result of a finished batch to the Recycle Bin after one confirmation. The panel refreshes while visible. If the worker is closed or Windows shuts down, files that were running or waiting are listed as interrupted the next time fliQ or this panel opens. They run again only when you ask. Console conversions are outside this history.

**Undo** is available for eligible single-file outputs after a batch stops. Confirm to move the created file to the Recycle Bin, where you can restore it. The original file is never touched. On a drive without a Recycle Bin, such as a network drive, fliQ appends `.fliq-undo` to the name instead and never deletes the file or overwrites an existing one. Undo checks file identity and SHA-256 and refuses edits, replacements and hard links. Skipped inputs and folders of rendered or split PDF pages have no undo action.

The worker stores up to 20 recent batches in `%LOCALAPPDATA%\fliQ\activity\history.json`. Counts cover every task. File details, retries and undo receipts cover the first 100 tasks in each batch. History can include output paths, the paths of unfinished files and error messages. Requests that have not finished are kept in a `queue-` file in the same folder, which the worker removes when it ends. **Clear history** forgets inactive batches and their undo actions without deleting files, backups or usage counts.

### Queue behavior

Explorer may start one process per selected file. One per-user worker accepts requests over a local named pipe. Single files wait up to 300 ms for others. A request that already holds several files starts at once. For **Combine into PDF** and **Merge PDF**, classic Explorer sends individual files. The worker groups them by folder and action until one second passes without a new file. Separate selections made within that second may be combined. A selection supplied in one multi-file request stays separate. The worker skips duplicate file and target pairs for ordinary conversions and processes batches on a Rayon pool limited to the available logical processors. New requests can queue during conversion. The worker exits after three idle seconds.

Each batch has one summary notification. Batches larger than 20 also show progress.
**Open folder** selects the first successful output in Explorer. The installer and developer installation provide the `fliQ.fliQ` Start menu shortcut for notifications. If you use an older portable registration, run `.\fliq.exe register` again to add the per-user `fliq-open:` handler. Without a registered application identity, Windows may not show notifications.

To support clicks after the worker exits, fliQ stores the first output path under a random identifier in `%LOCALAPPDATA%\fliQ\actions`. Links expire after seven days. Expired records are removed when the next folder action is created. Unregistering removes the handler owned by this installation.

## Convert files

```powershell
fliq convert photo.jpg "second photo.webp" --to png
```

Built-in raster image formats are PNG, JPEG (jpg or jpeg), WebP, GIF, BMP, TIFF (tif or tiff) and ICO. See [Supported formats](#supported-formats) for the full list including video, audio, documents, PDFs, spreadsheets, SVG and HEIC.
The CLI checks file signatures first and warns when it falls back to the extension.
It skips matching formats and keeps originals. Outputs go beside each input, with suffixes from (1) through (999) when needed.

JPEG uses quality 90 and a white background. WebP uses lossy quality 85 by default.
ICO files include 16, 32, 48 and 256 pixel frames with transparent padding. The largest frame uses PNG compression.

Converting between GIF, WebP and PNG keeps an animation with its timing, repeat count and transparency. GIF allows 256 colours per frame, so detailed frames lose some colour.

Other formats and PDF cannot hold an animation, so they receive only the first frame. The same happens when a later frame is damaged. fliQ says so each time: the CLI prints a warning, and on Windows the notification and the Operation center report it. The original keeps its animation. fliQ reports a JPEG that ends early, as after an interrupted download, in the same places, because part of the picture may be missing. A warning does not change the exit code.

The command exits with 0 on success or 1 if any file fails. Invalid command syntax returns 2.
The console runs its own parallel conversions without the Explorer queue. It reports results in argument order.

### Error codes

Each failure ends with a code that names its cause, such as `FQ-103` for a file that another program keeps open. The [error code page](https://fliqconvert.vercel.app/en/errors) explains every code and how to fix it. In the Operation center, the code beside a failed file opens its explanation. A notification shows the code when all failures in the batch share it. The list is kept in `assets/errors.json`.

Messages follow the language setting. The log and `--help` stay in English. Text from Windows, FFmpeg or another tool is shown as received.

## Image profiles

Select one or more JPEG, HEIC or static PNG or WebP files in Windows Explorer and choose a profile under fliQ. Each profile applies orientation, fits the image without cropping or enlarging, and writes a new copy without the original metadata. Only the colour profile stays, so that colours look the same. JPEG uses a white background for transparency. Existing files are preserved.

| Profile | Output | Maximum dimensions | Quality |
| --- | --- | --- | --- |
| Web | WebP | 1920 px wide | 80 |
| Email | JPEG | 1280 × 1280 px | 75 |
| Social media | JPEG | 1080 × 1350 px | 85 |

In **Settings → Conversion → Image profiles**, add up to four custom profiles. Choose a name, output format, maximum width and height, and quality. PNG is lossless. **Save** also refreshes the classic Explorer menu if this copy registered it. The modern Explorer menu reads saved profiles when opened.

The CLI also supports profiles. Use the saved ID from the corresponding `[[profiles]]` entry in `config.toml` for a custom profile. Each output name includes the profile, for example `photo-web.webp`. A custom profile adds its name, so **Blog cover** creates `photo-Blog-cover.webp`. Spaces and most punctuation become hyphens.

```text
fliq profile --id web photo.jpg
fliq profile --id email photo.png scan.webp
fliq profile --id social portrait.jpg
```

## Compress and remove metadata

```powershell
fliq compress photo.jpeg picture.png image.webp
fliq resize --size 3840x2160 photo.jpeg
fliq resize --size 50% picture.png image.webp
fliq fit-size --kb 500 photo.jpeg picture.png image.webp
fliq strip photo.jpeg picture.png image.webp
```

These actions are also available after the conversion options in the Explorer menu for JPEG, PNG and WebP; **Resize** and **Fit file size** are also available for HEIC / HEIF.
**Resize** and **Fit file size** work on JPEG, HEIC and static PNG or WebP files. HEIC photos are saved as JPEG (with the `-resized` or `-fitted` suffix). Both keep the original and write a numbered sibling if the output name already exists. Re-register the menu after upgrading. Set the menu defaults in Settings, or omit the CLI options to use the same defaults.

- Resize fits the oriented image inside a width × height box without cropping or enlarging. Choose 3840x2160, 1920x1080, 1280x720, a custom box (1–65535 per side) or 1–100%. The output suffix is `-resized`.
- Fit file size uses decimal KB (500, 1000 and 5000 correspond to 500 KB, 1 MB and 5 MB). Enter 1–1000000 KB. Files already within the limit are skipped. JPEG, HEIC and WebP use lossy quality 45–95 (HEIC writes JPEG). PNG stays PNG. If necessary, the long edge decreases in steps down to 320 pixels. Smaller inputs keep their dimensions. An unreachable limit returns an error without creating an oversized file. The output suffix is `-fitted`.
- These operations re-encode pixels and may remove metadata. Animated PNG and WebP are rejected to protect their frames.

Compression creates a `-compressed` copy only if it saves at least 3%. Otherwise the CLI reports `already optimised`.
JPEG compression applies EXIF orientation and uses MozJPEG. PNG optimisation is lossless. WebP compression preserves lossless mode or uses quality 80 for lossy input. Converting a screenshot, logo or chart to WebP tries both modes and keeps the smaller file, so text stays sharp. Photos use the quality setting. Animated WebP compression is unsupported.

The **Remove location & metadata** action writes a `-clean` copy without re-encoding pixels.
It removes EXIF (including GPS), XMP and IPTC metadata and keeps ICC profiles.
Only the orientation stays, in an EXIF block that holds nothing else, so that photos do not turn on their side.

## Configuration

The first operation creates `%APPDATA%\fliQ\config.toml` (or the platform configuration directory under `fliQ/config.toml`) with these defaults.

```toml
jpeg_quality = 90
webp_quality = 85
webp_lossless = false
compress_jpeg_quality = 82
resize = "1920x1080"
target_kb = 1000
video_quality = "balanced"
video_target_kb = 25000
pdf_pages = "1"
performance_mode = "balanced"
max_threads = 0
notifications = true
language = "en"
adaptive_ordering = true
```

JPEG quality accepts 1–100 and WebP quality accepts 0–100. Set `max_threads` to zero for automatic scheduling or a positive number to lower the profile’s thread budget. Set `notifications = false` to disable progress and summary toasts. Set `language` to `"en"` (English) or `"tr"` (Turkish). A new file starts with the language of Windows if it is one of these, otherwise with English. Set `adaptive_ordering = false` to keep the configured format order fixed.

**Resource usage** controls the worker pool and codec thread requests. Older configurations use Balanced.

| `performance_mode` | Logical CPU budget | Available RAM budget on Windows | Encoder thread request ceiling |
| --- | ---: | ---: | ---: |
| `eco` | 1/3 | 1/3 | 1 |
| `balanced` (default) | 1/2 | 1/2 | 2 |
| `performance` | all | 3/4 | 4 |

The conversion worker targets 600 MB (600,000,000 bytes) per process tree. Still JPEG, PNG, WebP, BMP, TIFF and HEIC pictures run side by side as long as their estimated memory fits the RAM budget above, up to one per budgeted CPU and 128 MiB of that budget. A picture that needs more than the budget, animations, media and PDF run individually. A batch of large photos can therefore use more than 600 MB when enough RAM is free. Separate CLI invocations have independent budgets.

On Windows, fliQ normally requests one decoder thread. NVIDIA H.264 conversions above 2.1 and up to 8.4 megapixels use the P2 preset with no B-frames and up to two decoder threads for most sources. MPEG-4 Part 2 inputs on this path can use up to five decoder threads, subject to available CPU, RAM and the configured thread limit. Eco mode requests one. This does not change filter or encoder thread limits. This overlaps decoding and encoding without increasing the four-surface queue. To offset the size increase from disabling B-frames, these conversions use a constant quality target of 24 instead of 23. This is a small lossy quality tradeoff. File size depends on the footage. Stream copy and video compression retain their own settings.

When converting H.264, HEVC, VP9 or AV1 video to H.264, fliQ first tries to decode and encode on the NVIDIA GPU without copying frames through system memory. This applies to progressive 8-bit 4:2:0 video with at least as many pixels as 1280×720, at most 4096 pixels per side, even dimensions and no rotation or cropping metadata. Encoder settings and file contents stay the same as with software decoding. Damaged video can look different where frames are repaired. If the GPU cannot decode the input, fliQ tries the software decoder and the other encoders as before.

fliQ checks its own working set plus the active FFmpeg encoder approximately every 10 ms. At 520 MB it stops that attempt and tries the next compatible encoder when available. If all compatible encoders fail, fliQ reports any memory stop even when a later encoder is unavailable. Failed attempts leave no partial output. For large frames, NVIDIA encoding uploads YUV frames to CUDA and reduces queued frames. This can increase file size and use GPU memory. Reduced buffering and serial execution can slow batches. The target is not an OS-enforced ceiling. Native allocations, brief spikes between samples, other helpers and in-process image or PDF processing can exceed it.

Performance mode also tries hardware H.264 for video compression (NVIDIA, Intel, AMD), falling back to software on encoder errors. Output size and quality may vary by encoder. Ordinary video conversion retains its existing hardware preference.

To compare runs with Python 3 and `psutil`, install the optional pack for your input and run `python scripts/benchmark-resources.py target/release/fliq.exe sample.mp4 --copies 4 --mode balanced --max-mb 600 --max-seconds 20`. Add `--to mov` to measure conversion or use `sample.pdf --to jpg` for page export. The script uses temporary input copies and settings. It prints a JSON result and exits with an error if measured RAM or elapsed time exceeds either optional threshold. Timing covers the CLI process through exit, excluding preparation of test copies. The time check runs after completion and never interrupts conversions. Actual time varies with media duration, codecs, hardware and load. Compare output counts as well as time. Sampled process-tree RSS can count shared pages twice and excludes dedicated GPU memory. CPU time and process I/O counters can miss short-lived children. I/O includes cached reads and writes.

To compare two builds on images, run `python scripts/benchmark-images.py old/fliq.exe new/fliq.exe photo.jpg=webp art.png=compress`. It alternates between the builds and reports time, CPU time, peak memory and whether the output bytes match. Pillow is optional and only compares pixels when the bytes differ.

`hidden_actions` leaves actions out of the right-click menu of every file type, for example `hidden_actions = ["strip", "combine"]`. It accepts `compress`, `resize`, `fit-size`, `strip`, `combine`, `profile` (all image profiles), `extract` (audio), `compress-video`, `fit-video`, `merge-pdf`, `split-pdf` and `extract-pages`. In Settings, use **Right-click menu → Actions in the menu**. The CLI commands keep working.

An optional `[formats]` table customizes which conversion targets appear and in what order for each source extension (for example, `webp = ["ico", "png"]`). Omitted extensions keep all built-in targets in their default order.

Conversion counts for adaptive ordering are stored locally in `usage.json` next to `config.toml` with zero telemetry — nothing ever leaves your machine.

Unknown keys are ignored. Invalid settings fall back to defaults and are logged. If the TOML syntax is invalid, the entire file is ignored until corrected. Changes to worker limits and notifications take effect when the next worker starts.

## Settings app, adaptive ordering and languages

- **Windows beta**. After setup, open **fliQ** from Start. The developer shortcut is **fliQ (dev)**. In the portable ZIP, keep all three executables together and open `fliq-settings.exe`. The settings window needs the Microsoft Edge WebView2 Runtime. Close it before upgrading. The published v0.1.0 packages predate this window.
- **Settings desktop UI (`fliq-settings`)**. Drag a target by its grip, use the arrow buttons or press Alt+Up/Down on a focused row. Switching between English and Turkish previews the language. New installations use the dark theme and start in Turkish when Windows is in Turkish, otherwise in English. **Theme** also offers light and the Windows setting. **Reset usage history** clears counts immediately and keeps pending edits. **Save** writes the draft to `config.toml` and refreshes the file manager menus when a change affects them. **Install or repair the menu** registers this copy again.
- **Optional tools (Windows)**. Open **Tools and updates** to check FFmpeg and PDFium or see their installation folders. **Already on this computer** means that no download is needed. PDFium counts only when it is the same file that fliQ would download. **Install** downloads a missing tool from the pinned source and shows the progress. Use **Check again** to verify the local files against the built-in SHA-256 hashes. If verification fails, check folder permissions and move the affected folder aside while conversions are idle, then check again. These actions leave unsaved settings intact.
- Keep the settings executable next to `fliqw.exe` on Windows or `fliq` on Linux and macOS. For AppImage installations, keep the original image at the registered path. Re-register after moving it.
- For an optional UI regression test with Node.js, Playwright and Chromium available, run `node --test tests/settings-ui.cjs`. Set `FLIQ_BROWSER_CHANNEL=msedge` to use installed Edge. The test loads the local UI with a simulated Tauri bridge and leaves the real settings and menus untouched.
- **Adaptive ordering** counts successful conversions by detected source format and requested target. Skipped files, failed jobs and actions such as compression do not count. After five conversions from one source, the most-used enabled target moves to the front. Ties follow the configured order. Set `adaptive_ordering = false` to stop counting and use your configured order. Saving in Settings applies changes to static menus. After editing `config.toml` by hand, run `fliq register`.
- CLI and Explorer workers serialize updates and history resets using `usage.lock` beside `usage.json`. The empty lock file remains after a reset. Counts stay on this machine.
- Changes in the winning target and history resets refresh existing menus from this installation. Running a conversion never registers a new menu. Classic Explorer reorders existing verbs for each extension, including aliases. The modern menu reads the counts directly. Finder and Linux share commands across extensions, so promoted targets share priority there. KDE uses the action list order. Finder, Nemo and Nautilus use numbered names for promoted commands, subject to the file manager’s sorting preferences.
- **Localization (`fluent-bundle`)**: Menus, the Settings UI, Windows notifications and CLI messages ship with English (`en`) and Turkish (`tr`) Fluent translations. Localized menu labels are applied when running `fliq register` and loaded dynamically by the Windows 11 Explorer shell extension.

## macOS and Linux (development build)

- **macOS**: `fliq register` generates Finder Quick Action `.workflow` bundles in `~/Library/Services` (tagged with `FliqManaged` so `fliq unregister` removes only fliQ-owned workflows) using your configured formats, adaptive ordering, and language. See [ADR 0001](docs/adr/0001-macos-finder-integration.md) for the evaluation of Finder Quick Actions versus a Finder Sync Extension.
- **Linux**: `fliq register` installs Nautilus scripts (`~/.local/share/nautilus/scripts/fliQ/`), a KDE Plasma / Dolphin service menu (`~/.local/share/kio/servicemenus/fliq.desktop`), and Nemo actions (`~/.local/share/nemo/actions/fliq-*.nemo_action`), and `fliq unregister` removes only fliQ-managed files. Packaging scripts and manifests for `.deb`, AppImage, and Flatpak are provided under `packaging/linux/`.

Unix menus omit video, audio and HEIC/HEIF operations that require Windows. Native PDF rendering requires a system PDFium library. Install Pandoc and LibreOffice separately for document conversions. Nautilus scripts use local file arguments, including names with newlines. Re-register after upgrading to refresh old launchers. If a personal file or symbolic link blocks registration, inspect the reported path before moving the conflicting item. Keep personal files outside generated workflows.

### Local Linux packages

Build from the repository root on Linux with stable Rust. Install dpkg-deb for Debian packages and appimagetool for AppImages.

~~~sh
cargo build --release --locked -p fliq --bin fliq
bash scripts/test-linux-packaging.sh
bash packaging/linux/deb/build-deb.sh
bash packaging/linux/appimage/build-appimage.sh
~~~

Packages appear in `dist/`. The Debian and AppImage scripts default to the CLI. For local GUI testing, build `fliq-settings` separately and set `FLIQ_SETTINGS_BIN` to its absolute path when invoking either script. The GUI requires GTK 3 and WebKitGTK 4.1 on the host. The CLI AppImage shows help when launched without arguments. A GUI AppImage opens settings with no arguments or with `--settings`. Run `fliq unregister` or invoke the AppImage with `unregister` before removing a native installation.

The Flatpak contains only the CLI. Install Flatpak, flatpak-builder, the Freedesktop 25.08 platform and SDK, and the matching rust-stable SDK extension. Run `bash packaging/linux/flatpak/build-flatpak.sh`. Cargo fetches locked sources on the host before the offline build. After installing the bundle, run `flatpak run io.github.regexbaba.fliQ --help`. The sandbox grants access to Pictures, Documents and Downloads by default. Use a native installation for host menus and external document tools.

## FAQ

**Where is the menu on Windows 11?** Right-click an image and choose **Show more options** or press **Shift+F10**.

**Where did the output go?** Look next to the input. If `photo.png` already exists, fliQ tries `photo (1).png` and continues through `(999)`.

**Why is there no compressed copy?** fliQ skips results that save less than 3%. Check the CLI output or the log for errors.

**Does removing metadata hide everything in a picture?** It removes embedded location and descriptive metadata. Visible content, the filename and the original file remain unchanged.

**Which environments have been tested?** See the [v0.1 QA record](https://github.com/regexbaba/fliQ/blob/main/docs/qa-v0.1.md). Fresh Windows 10 and 11 VM tests are pending. Every push tests the installer, upgrades from earlier releases and removal on a disposable Windows computer at GitHub.

## Code signing policy

Current releases are unsigned. Stable releases after v0.1.0 require a production signature, and the release workflow stops without one. fliQ intends to apply to the [SignPath Foundation](https://signpath.org/), which provides free code signing for open source projects. No certificate has been issued, so treat any copy that claims a fliQ signature as untrusted until this section says otherwise.

- **What will be signed**: only binaries that GitHub Actions builds from a tagged commit in this repository. Bundled third-party files keep their own signatures.
- **Roles**: [regexbaba](https://github.com/regexbaba) maintains the source, reviews outside contributions and approves each release.
- **Privacy**: fliQ contacts other systems only when you ask it to. That covers update checks (automatic checks are off by default), optional tool downloads and pages you open in the browser. Conversions stay on your computer.

## Build on Windows

Install stable Rust through rustup and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Use the x86_64-pc-windows-msvc host.

```powershell
cargo build --release
.\target\release\fliq.exe --help
cargo test
```

The workspace builds `fliq.exe`, `fliqw.exe` and the Windows 11 COM extension `fliq_shell.dll`.

To regenerate the multi-size Windows icon from the original square mark, run `.\scripts\make-icon.ps1`.
To package a release, build the release workspace and run `.\scripts\package.ps1 -Tag v0.3.0-beta.6 -Compiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'` with the tag matching Cargo.toml and CHANGELOG.md.

### Signing a Windows release

For a local signed build, supply `-SigningThumbprint` and `-TimestampUrl` to `scripts/package.ps1`. Use the 40-character thumbprint of a production code-signing certificate with a private key in `Cert:\CurrentUser\My` and an HTTPS RFC 3161 timestamp service. The Windows SDK supplies SignTool. Pass `-SdkBin` to override its directory. Packaging signs and verifies the three executables and shell DLL before creating the ZIP. Inno Setup signs setup and the uninstaller. The final hashes cover the finished artifacts. The development MSIX certificate is ineligible.

The GitHub release job requires signing for stable tags. For an exportable production certificate, configure repository secrets `FLIQ_SIGN_PFX_BASE64` and `FLIQ_SIGN_PFX_PASSWORD` and variables `FLIQ_SIGN_THUMBPRINT` and `FLIQ_TIMESTAMP_URL`. Keep private keys out of the repository and protect release tags. The hosted runner imports the certificate for the signing step. Partial configuration fails the job. A beta or preview with all four values absent can still be built unsigned. Hardware-backed keys can be used locally through the Windows certificate store.

### Development shortcuts

Run `.\scripts\dev-install.ps1` to install both binaries and a Start menu shortcut for the current user. Run `.\scripts\dev-uninstall.ps1` to remove them.

[MIT license](LICENSE)

This software is based in part on the work of the Independent JPEG Group. See [third-party notices](THIRD-PARTY-NOTICES.txt) and [dependency licenses](THIRD_PARTY_LICENSES.md).
