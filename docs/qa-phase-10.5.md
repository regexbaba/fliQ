# Phase 10.5 verification

Windows 11 x64 build 26100, 2026-12-18 through 2026-12-19. Tests used an extracted local 0.1.0 development ZIP, temporary application data and WebView2 profiles, and an isolated named pipe. The setup executable was built but never run. The published v0.1.0 and clean VM checklist remain separate.

| Check | Observed result |
| --- | --- |
| Settings in WebView2 | Passed. Changed JPEG quality, notifications, thread count and language. Dragged a target, disabled GIF, reset order, moved a target with the keyboard, saved and reopened. |
| Turkish UI | Passed. Checked the search message, image group, action chip and search accessibility label. |
| Mocked browser | Passed. Covers errors, history reset, draft preservation and a simulated registration request. |
| Portable CLI | Passed. Checked signatures for 42 image conversions and skipped seven matching formats. Checked JPEG, PNG and WebP compression and stripping. Rust tests additionally verify decoding and metadata behavior. |
| File safety | Passed. Read-only WebP input with spaces and Turkish characters beyond 260 characters. Original and existing PNG unchanged, numbered output created. |
| Background worker | Passed. 50 separate launches, duplicate paths in each request, one reporting process and 50 PNG outputs. Notifications were disabled. |
| Shell bridge | Passed. The separate activation test loaded the DLL and invoked the worker without COM registration. |
| Package and licenses | Passed. Checked the ZIP against release files and verified the workspace license report. |

The earlier 10.4 ZIP reproduced an English empty-search message in Turkish and an order reset that re-enabled disabled formats. The corrected ZIP passed the live UI test three times in the final run.

## Repeat on Windows

Use Node 22, Edge and WebView2. FLIQ_WINDOWS_BIN selects the extracted folder with all three executables and defaults to target/release. Only use trusted builds. The test connects to a temporary loopback debugging endpoint belonging to its own WebView2 profile.

~~~powershell
$ui = Join-Path $env:TEMP ([guid]::NewGuid().ToString())
npm install --prefix $ui --no-save --ignore-scripts --no-audit --no-fund playwright@1.58.2
$env:NODE_PATH = "$ui\node_modules"
$env:FLIQ_BROWSER_CHANNEL = 'msedge'
$env:FLIQ_WINDOWS_BIN = "$ui\portable"
Expand-Archive -LiteralPath dist\phase-10.5\fliq-0.1.0-portable-x64.zip -DestinationPath $env:FLIQ_WINDOWS_BIN
node --test --test-concurrency=1 tests/settings-ui.cjs tests/windows-live.cjs
~~~

## Pending checks

- On Linux and macOS run `python3 tests/unix-menus.py /path/to/fliq` on disposable runners. It registers twice in a temporary home, exercises the generated Nautilus script or Finder shell command and checks cleanup. macOS registration requests a services rescan.
- Verify real menu discovery in Finder, Nautilus, Dolphin and Nemo. Test AppImage and Flatpak on Linux.
- On clean Windows 10 and 11 accounts run the [installer checklist](qa-v0.1.md), including upgrade, Start shortcut, registration, Explorer selections, notification actions, OneDrive sync and uninstall. The modern menu requires a trusted package.
- Live external converter and codec checks depend on installed tools and packs. They are outside the portable image smoke test.
