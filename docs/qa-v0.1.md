# fliQ 0.1.0 verification

Fresh Windows 10 and 11 VMs were unavailable. Every pending cell requires a separate run on that OS. Record the build from winver, date, installer SHA-256, tester and evidence when changing a cell. Use a fresh standard account and disposable local files. Restore a clean snapshot before testing the preview upgrade.

| Scenario and expected result | Windows 10 x64 | Windows 11 x64 |
| --- | --- | --- |
| Verify the release checksum. Install without elevation. Check the shortcut, both executables and optional README checkbox. | Pending | Pending |
| Right-click WebP, choose fliQ and convert to PNG. Use Show more options on Windows 11. Check all menu entries and aliases against the README. | Pending | Pending |
| Run all 49 ordered pairs of PNG, JPEG, WebP, GIF, BMP, TIFF and ICO. Reopen all 42 conversions and verify seven matching-format skips. | Pending | Pending |
| Repeat conversion. Check numbered output and original hashes. | Pending | Pending |
| Select 50 WebP files in Explorer. Verify one worker, progress, 50 PNGs, one summary, Open folder and idle exit. | Pending | Pending |
| Compress JPEG, PNG and WebP. Check orientation, at least 3% savings or no output. | Pending | Pending |
| Strip GPS-tagged copies of all three formats. Check identical decoded pixels, ICC retention and absent EXIF, XMP and IPTC. | Pending | Pending |
| Convert İğdır Çeşme şü ö.webp with spaces. Verify spelling and output. | Pending | Pending |
| Convert a file with an absolute path over 260 characters. Record CLI and Explorer results separately. | Pending | Pending |
| Convert a read-only input in a writable directory. Check attributes and original bytes. | Pending | Pending |
| Convert a locally available OneDrive file. Confirm source and result sync to another client. | Pending | Pending |
| Install 0.0.1-preview, then upgrade. Verify one Apps entry, settings retention and functioning menus. | Pending | Pending |
| Uninstall accepting defaults. Verify config and logs survive. Repeat with explicit deletion and check unrelated files survive. | Pending | Pending |
| Verify no fliQ verbs under HKCU\Software\Classes\SystemFileAssociations, no fliq-open handler or Start shortcut and no menu after refresh. | Pending | Pending |

## Separate automated evidence

- Windows build 26100, existing developer account. All 48 tests passed with `cargo test --locked --all-targets`, covering the conversion matrix, actions, config, CLI, worker and generated table. The worker tests use subprocesses and isolated sessions. They do not exercise interactive notification delivery.
- The [release workflow](https://github.com/regexbaba/fliQ/actions/runs/50112543224) passed silent install, conversion, upgrade from the published preview and uninstall checks on a disposable GitHub-hosted Windows runner. Interactive choices remain pending.
- The local release CLI converted read-only WebP inputs with Turkish characters and spaces at 84 and 298 characters under a OneDrive directory. Both originals were byte-identical after conversion. Sync was unavailable.
- Both published files matched SHA256SUMS.txt and the ZIP passed its integrity check. The installer SHA-256 is `0144fd061515cdbfaa98365de43d4a16177a832ec0afcb4790dfb2b3f5959758`.
