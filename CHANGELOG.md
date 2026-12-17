# Changelog

All notable changes to fliQ are documented here using [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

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
