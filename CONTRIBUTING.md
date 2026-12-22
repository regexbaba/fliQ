# Contributing to fliQ

Use stable Rust, edition 2021, on x86_64-pc-windows-msvc. See the [build instructions](README.md#build-on-windows).

Write code, comments, commits and documentation in English. Keep changes within the current phase. Use typed errors in the library and anyhow in the binaries. Avoid `unwrap()` and `expect()` outside tests.

Unit test every public function. Include fixture-based tests for conversions when added. Keep fixtures at or below 1 MB. Never commit secrets or generated binaries. Keep dependencies compatible with MIT, Apache-2.0, BSD, Zlib or ISC.

Leave the original logo and icon untouched. Derive other sizes and formats by script.

Record changes in the [Unreleased section](CHANGELOG.md#unreleased) during each task. Keep existing release notes intact.

Development and test profiles use reduced debug information. Set `CARGO_PROFILE_DEV_DEBUG=2` when you need full debug information for workspace code. Before archiving or moving the checkout, finish any active build, close processes running from `target/` and run `cargo clean` from the project root. The next build regenerates the build directory. Keep distributable packages in `dist/` and never store personal files under `target/`.

Run `cargo fmt` before submitting. All checks must pass.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Generated files

Run `cargo run --example gen-docs` after editing assets/formats.json. The documentation task uses the crate's existing dependencies and keeps the two shipping binaries separate. The README uses the transparent wordmarks in `assets/fliq-light.svg` and `assets/fliq-dark.svg`. The original artwork is in `assets/logo.jpeg`. CI runs the task with `-- --check`.

Install cargo-about 0.9.3 and run `.\scripts\check-licenses.ps1` from the repository root. Commit the generated THIRD_PARTY_LICENSES.md. Review license changes before updating dependencies. CI runs `.\scripts\check-licenses.ps1 -Check` for all Windows x64 workspace members. Use `-Offline` with a populated Cargo cache. The release job stops if the report differs or a dependency requires an unapproved license. Keep THIRD-PARTY-NOTICES.txt and THIRD_PARTY_LICENSES.md with each distribution.

The project stays MIT. See about.toml for the individual IJG and Unicode exceptions. The MPL-2.0 exception covers only the unchanged Tauri dependencies `option-ext`, `cssparser`, `cssparser-macros`, `dtoa-short` and `selectors`. The generated report includes their license and versioned source archive links. Verify each archive against Cargo.lock when updating these dependencies. Revisit the notices before shipping patched sources.

To exercise the Windows portable format catalog, use Python 3.10+ with Pillow and put FFmpeg, ffprobe, Pandoc, Typst and LibreOffice on PATH. Provide a test HEIC file and a cache containing the pinned FFmpeg and PDFium packs. The test verifies the copied tools and uses temporary inputs without registering Explorer menus.

```powershell
python tests/windows-formats.py .\target\release\fliq.exe "$env:LOCALAPPDATA\fliQ" .\sample.heic
```

For Windows packaging, run `cargo build --workspace --locked --release` and `.\scripts\package.ps1 -Tag v0.3.0-beta.2` with Inno Setup 6 available. Use the tag matching Cargo.toml. Pass `-OutputDirectory` to keep a local build separate from release artifacts. Packaging checks the ZIP against the built executables and license files. The hosted release test also checks the installed binaries, Start shortcut, notification identity, upgrade and removal.

## Submit to WinGet

After publication, download the release installer, compare its SHA-256 with SHA256SUMS.txt and set InstallerSha256 to the verified digest. Use the manifests from main after this update. Check the version, user scope, product code and download URL. Run validation before opening a community repository pull request.

```powershell
winget validate --manifest .\manifests\f\fliQ\fliQ\0.1.0
wingetcreate submit --prtitle "New version: fliQ.fliQ version 0.1.0" .\manifests\f\fliQ\fliQ\0.1.0
```

Follow [WinGet Create authentication instructions](https://github.com/microsoft/winget-create/blob/main/doc/submit.md) when prompted. Record the pull request and update the README once the package is listed.

## Suggested good first issues

Apply the `good first issue` label to small, reproducible tasks such as these.

- Add a CLI example for several files with spaces in their names.
- Add a tiny fixture for an unusual EXIF orientation and assert the output corners.
- Verify one Explorer menu alias on Windows 10 and document its exact menu order.
