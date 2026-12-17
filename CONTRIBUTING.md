# Contributing to fliQ

Use stable Rust, edition 2021, on x86_64-pc-windows-msvc. See the [build instructions](README.md#build-on-windows).

Write code, comments, commits and documentation in English. Keep changes within the current phase. Use typed errors in the library and anyhow in the binaries. Avoid `unwrap()` and `expect()` outside tests.

Unit test every public function. Include fixture-based tests for conversions when added. Keep fixtures at or below 1 MB. Never commit secrets or generated binaries. Keep dependencies compatible with MIT, Apache-2.0, BSD, Zlib or ISC.

Leave the original logo and icon untouched. Derive other sizes and formats by script.

Run `cargo fmt` before submitting. All checks must pass.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Generated files

Run `cargo run --example gen-docs` after editing assets/formats.json. The documentation task uses the crate's existing dependencies and keeps the two shipping binaries separate. Pass `-- --logo` only to derive assets/logo.png from logo.jpeg. CI runs the task with `-- --check`.

Install cargo-about 0.9.3 and run `.\scripts\check-licenses.ps1` from the repository root. Commit the generated THIRD_PARTY_LICENSES.md. Review license changes before updating dependencies. See about.toml for the crate-specific IJG and Unicode notices. Keep THIRD-PARTY-NOTICES.txt with each distribution.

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
