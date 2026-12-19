# Changelog

Project changes to fliQ are documented here using [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.2.0-preview.2] - 2026-12-20

This unsigned Windows x64 preview adds image profiles, resizing, video compression and PDF page tools. Install the setup executable for the classic Explorer menu, or extract the portable ZIP and run `.\fliq.exe register` from that folder. On Windows 11, choose **Show more options** if necessary.

Check the SHA-256 of your download against `SHA256SUMS.txt`. The [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) remains available. Video and PDF operations may prompt for optional local tools.

### Added

- Add Web, Email and Social media profiles to the CLI and both Windows Explorer menus. Save up to four custom JPEG, PNG or WebP profiles in English or Turkish Settings. Apply orientation, resize and re-encode without source metadata while preserving originals and existing outputs.
- Compress videos to H.264 MP4 on Windows with three quality levels or a measured decimal KB limit. Preserve optional audio and publish only qualifying outputs without overwriting source files.
- Merge PDF files, split into individual pages and extract ordered page ranges through the shared PDFium engine. Stage outputs and preserve existing files and directories.
- Add video and PDF commands to the CLI, compatible shell menus and bilingual Settings. Update the generated format table and test batch dispatch, menu visibility, presets, size budgeting, real H.264/AAC output, PDF page order, collisions and settings persistence.
- Resize static JPEG, PNG and WebP images by percentage or bounding box and fit them to a decimal KB limit with measured output sizes, bounded quality and resolution, and collision-safe sibling files.
- Expose both commands in the CLI, classic and modern shell menus, and English and Turkish Settings. Keep distinct size requests separate in the worker queue.
- Refresh the generated format table and cover image limits, menu dispatch, queue behavior and Settings persistence in tests.

### Changed

- Reuse parsed translations across Explorer commands and share the locale handling code between the Windows extension and the application. Prepare conversion settings once per CLI batch and validate built-in profiles without allocating the entire preset list for each file.
- Move the original artwork into assets and remove the unused raster wordmark and its generator. Verify the README and its three illustrations when packaging portable builds.
- Use transparent light and dark theme wordmarks and a new GIF filename to avoid stale README previews. Include the new assets in the installer, portable ZIP and installer checks.
- Redraw the README animation in Windows 11 File Explorer and clarify the classic context menu path, showing the converted PNG beside its WebP source.

### Tests and packaging

- Test that a modified built-in profile cannot pass worker validation.
- Update workspace versions, the dependency license report and Windows download links for preview.2.
- Cover profile validation, dimensions, transparency, metadata, filename collisions, Explorer commands, queue deduplication, Settings drafts and a WebView2 round trip through the Windows batch worker. Invoke the Web profile through the actual Explorer DLL using a selectable build directory.
- Retry WebView2 port reads during startup when the file is locked or only partially written. Cover transient locks, incomplete lines, fallback paths and unexpected I/O errors.
- Isolate the Unix menu test executable from the configuration directory to avoid a name collision on case-insensitive macOS volumes.
- Enable WebView2 loopback debugging for fliq-settings.exe during the hosted Windows CI test, remove the temporary override afterward, and report process and profile diagnostics on startup timeout.

## [0.2.0-preview.1] - 2026-12-18

This Windows x64 preview includes the latest conversion engine and the new Settings window. Choose the installer for the Explorer menu or extract the portable ZIP and run `.\fliq.exe register` from that folder. Keep all three executables together.

### Before installing

- This is an unsigned preview. Verify the download against `SHA256SUMS.txt`. The [stable v0.1.0 release](https://github.com/regexbaba/fliQ/releases/tag/v0.1.0) remains available.
- On Windows 11, use **Show more options**. The production-signed modern menu is not included.
- Settings requires WebView2. Some conversions require optional downloads, codecs, Pandoc or LibreOffice. See the [requirements](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/README.md).
- Clean Windows 10 and 11 desktop checks, interactive notifications, OneDrive sync and some external converters remain pending. Linux and macOS integrations are experimental and provided as source only.

### Added

- Windows 11 modern Explorer context menu shell extension (`fliq-shell`, `IExplorerCommand` with sparse MSIX identity package) alongside the classic HKCU registry fallback.
- Video and audio conversion pipeline (`mkv`, `mp4`, `mov`, `avi`, `webm`, `wav`, `flac`, `m4a`, `ogg`, `mp3`) via an on-demand SHA-256-verified FFmpeg build, including lossless remuxing, hardware-accelerated H.264 with OpenH264 fallback, palette-based GIF export, `extract-audio`, and toast cancellation.
- Document, PDF, spreadsheet, SVG, and HEIC conversions (`md`, `docx`, `odt`, `pptx`, `xlsx`, `csv`, `pdf`, `svg`, `heic`/`heif`), built-in `csv`/`xlsx`/`json` and `resvg` SVG rendering, on-demand hash-verified PDFium page export, external Pandoc and LibreOffice integration with 120-second process-tree timeout, Windows WIC HEIC decoding, and multi-image `combine-pdf`.
- `fliq-settings` Tauri 2 desktop Settings app for editing `config.toml` (quality sliders, per-extension enabled format toggles and drag-to-reorder, notifications, adaptive ordering, EN/TR language switcher, and Re-register menu).
- Local adaptive menu ordering stored in `usage.json` next to `config.toml` (zero telemetry), promoting the most-used target to the top after 5 conversions per source extension and toggleable via `adaptive_ordering`.
- Fluent (`fluent-bundle`) localization in English (`en`) and Turkish (`tr`) for context menus and the Settings UI, configured via `language` in `config.toml`.
- macOS Finder integration via `fliq register` / `fliq unregister` generating `FliqManaged` Finder Quick Action `.workflow` bundles in `~/Library/Services`, with architectural rationale in [ADR 0001](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/docs/adr/0001-macos-finder-integration.md).
- Linux file manager integration via `fliq register` / `fliq unregister` for Nautilus scripts, KDE Plasma / Dolphin service menus (`.desktop`), and Nemo actions (`.nemo_action`), plus `.deb`, AppImage, and Flatpak packaging scripts and manifests under `packaging/linux/`.
- Linux cross-platform clippy and test CI job in `.github/workflows/ci.yml`.
- Windows WebView2 and portable conversion tests, native Linux and macOS menu checks, and the [phase 10.5 verification record](https://github.com/regexbaba/fliQ/blob/v0.2.0-preview.1/docs/qa-phase-10.5.md).

### Changed

- Align workspace versions, Windows package metadata and download links for v0.2.0-preview.1.
- Include Settings in Windows installer, portable and developer builds. The Start shortcut opens Settings. Audit all three workspace members and include source links for the five approved MPL-2.0 dependencies.
- Default Linux packages to CLI builds. Debian and AppImage accept an explicitly selected Settings binary.
- Reduce development and test build size by limiting debug information for workspace crates and omitting it for third-party crates. Ignore generated Tauri schemas, document the cleanup procedure and require updates to this log. Cleared the local Cargo build directory after verification while retaining packaged builds in `dist/`.
- Stream XLSX output to the temporary file and serialize spreadsheet JSON one row at a time. Remove redundant CSV buffering. Verified byte-identical JSON and CSV exports against the phase 10.5 build on a 10,000-row sheet.
- Reuse WebP input bytes during compression and write the encoded buffer directly. Skip unnecessary RGBA conversion for opaque JPEG inputs and share white compositing with PDF export.
- Parse extensions using the existing format aliases and reuse an open file for signature, SVG and Office checks. Extend regression tests for aliases, long SVG prologues and transparency.

### Fixed

- Keep license report generation reproducible across Windows and Unix checkouts.
- Verify queue option retention, folder grouping and platform-specific error reporting. Test the pinned PDFium DLL cache on Windows and provision WebView2 for hosted UI checks.
- Preserve disabled targets when resetting menu order and translate the remaining Turkish settings labels.
- Protect existing Finder workflows and Linux launchers during registration and cleanup. Pass file names as separate arguments and omit unsupported Windows-only actions on Unix.
- Keep adaptive menu updates local to registered installations and count conversions using the detected source format.

## [0.1.0] - 2026-12-17

### Added

- Explorer sends work to one per-user worker. It groups requests over 300 ms, skips duplicate jobs and exits after three idle seconds.
- Batch notifications show a summary, an Open folder action for successful outputs and progress for more than 20 files.
- Compress JPEG, PNG and WebP copies. Keep the result only when it saves at least 3%.
- Remove EXIF, XMP and IPTC data from JPEG, PNG and WebP copies without re-encoding pixels. Keep ICC profiles.
- Configure image quality, lossless WebP, parallelism and notifications in `%APPDATA%\fliQ\config.toml`.
- Include an illustrated guide, dependency notices and WinGet manifests. Setup can open the README. Uninstall keeps settings and logs by default.

### Changed

- The console processes files in parallel and reports individual results.
- ICO output now includes 16, 32, 48 and 256 pixel frames.

### Fixed

- Write completed files in directories beyond the traditional Windows path length limit.

### Known limitations and verification

- **Fresh Windows 10 and 11 VM testing is pending.** Interactive Explorer menus, notification behavior, OneDrive sync, upgrade and uninstall prompts still need manual verification. See the [QA checklist](https://github.com/regexbaba/fliQ/blob/main/docs/qa-v0.1.md).
- Packages are unsigned. SmartScreen may warn when you open the installer. WinGet catalog publication is pending.
- Windows 11 uses Show more options. GIF conversion takes the first frame. Removing JPEG orientation data can change how a viewer displays the image.

## [0.0.1-preview] - 2026-12-16

### Added

- Convert PNG, JPEG, WebP, GIF, BMP, TIFF and ICO images from the command line or the classic Windows Explorer menu.
- Preserve the original file and choose a numbered output name when a destination already exists.
- Install for the current Windows user or use the portable ZIP. Both packages target Windows x64.
- Verify downloads with SHA256SUMS.txt.

### Known limitations

- On Windows 11, open **Show more options** to find fliQ.
- GIF conversion uses only the first frame.
- This preview is unsigned. Windows may display a SmartScreen warning.
- The installer and Explorer integration still need manual testing on a clean Windows account.
