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
