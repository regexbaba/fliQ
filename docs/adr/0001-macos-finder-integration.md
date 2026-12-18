# ADR-0001: macOS Finder Integration Strategy

- **Status:** Accepted
- **Date:** 2026-12-17
- **Deciders:** fliQ maintainers
- **Target Module:** `src/shell/macos.rs`

## Context

fliQ provides right-click file conversion directly inside native desktop file managers:

- **Windows 11 / 10:** Sparse MSIX package + `IExplorerCommand` COM shell extension (`fliq-shell`, documented in `docs/windows-11-shell.md`) with an HKCU classic registry fallback.
- **Linux:** User-local integration files for Nautilus, KDE Dolphin, and Nemo installed via `fliq register`.

For macOS Finder, the Phase 10 spike evaluated two architectural approaches for surfacing fliQ conversion actions directly from Finder's context menu while preserving fliQ's single-binary Rust build, predictable `fliq register` / `fliq unregister` lifecycle, and zero-friction local installation.

## Options Considered

### Option A: Generated Finder Quick Action `.workflow` Bundles

Generate standard Automator Quick Action / Service bundles inside `~/Library/Services/` (e.g., `~/Library/Services/fliQ - Convert to PNG.workflow`):

- Each bundle contains `Contents/Info.plist` (declaring `NSServices` with Uniform Type Identifier filtering via `NSSendFileTypes` and localized menu titles) and `Contents/document.wflow` (an Automator `Run Shell Script` action invoking `fliq` with the selected file paths).
- Each generated `Info.plist` includes a custom `FliqManaged` boolean marker so `fliq unregister` and re-registration remove only fliQ-owned workflows and never touch user-authored Services.
- Titles and action sets are materialized from `assets/formats.json`, `config.formats`, local usage frequency (`adaptive_ordering`), and the active Fluent locale at registration time.

**Pros:**
- **Pure Rust implementation:** Generated directly by `fliq register` and removed cleanly by `fliq unregister` in `src/shell/macos.rs` without an Xcode project, Swift/Objective-C toolchain, or `.app` wrapper.
- **No signing or notarization blocker for local installs:** Unsigned CLI builds (Homebrew, `cargo install`, tarball releases) register and work immediately without an Apple Developer Team ID or notarization ticket.
- **No App Sandbox or directory-grant friction:** Invokes `fliq` in the user's normal execution context and works across any folder in Finder without per-directory user grants.
- **Zero resident overhead:** No persistent background daemon or extension host process; macOS spawns `fliq` on demand only when the user clicks an action.

**Cons:**
- **Flat menu structure:** Entries appear as individual items under Finder's **Quick Actions** / **Services** menu rather than inside a single nested `fliQ ▸` submenu.
- **Static UTI filtering:** Filtering is declared statically per workflow in `Info.plist`, so Finder cannot dynamically compute the multi-format target intersection of a heterogeneous selection before invocation (though `fliq` validates inputs and handles unsupported files safely at runtime).

### Option B: Finder Sync Extension (`FIFinderSync`)

Ship an App Extension (`.appex`) embedded inside a signed macOS `.app` bundle, built with Swift/Objective-C and Xcode, registered via `pluginkit`, and enabled by the user in **System Settings → Extensions**:

- Implements `FIFinderSync` (`menu(for:)`) to inspect `FIFinderSyncController.default().selectedItemURLs()` and build a dynamic menu on every right-click.

**Pros:**
- **Nested submenu:** Can present a single `fliQ ▸` submenu directly in Finder's context menu.
- **Dynamic intersection:** Mirrors Windows 11 `IExplorerCommand` by intersecting available targets across heterogeneous multi-file selections in real time.

**Cons:**
- **Heavy toolchain split:** Requires maintaining an Xcode project and Swift/Objective-C codebase alongside the Rust workspace, complicating CI and contributor workflows.
- **Mandatory signing, notarization, and `.app` wrapper:** Requires an Apple Developer Program certificate, notarization pipeline, and distribution as a full `.app` bundle; breaks simple CLI / Homebrew-only installs.
- **Mandatory App Sandbox and directory scoping:** `FIFinderSync` extensions must be sandboxed, and `FIFinderSyncController.default().directoryURLs` must explicitly declare monitored directories. Covering arbitrary Finder locations requires prompting users to grant broad roots such as `/` or `$HOME`, which conflicts with App Sandbox guidance and Mac App Store review rules.
- **Resident process & manual enablement:** Keeps an extension process alive in the background and requires users to manually enable the extension in System Settings before it appears.

### Comparison Summary

| Criterion | Option A: Quick Action `.workflow` | Option B: `FIFinderSync` `.appex` |
| --- | --- | --- |
| Build toolchain | Pure Rust (`src/shell/macos.rs`) | Rust + Xcode + Swift/Obj-C |
| Signing / notarization required locally | No | Yes (`.app` + `.appex` + Developer ID) |
| App Sandbox required | No | Yes |
| Works in any Finder folder without grants | Yes | No (`directoryURLs` scoping required) |
| Nested `fliQ ▸` submenu | No (flat Quick Actions / Services) | Yes |
| Dynamic heterogeneous intersection | No (static UTI filter per workflow) | Yes |
| Background process overhead | None | Resident extension process |
| `fliq register` / `fliq unregister` parity | Full, self-contained | Requires `.app` install + `pluginkit` + user toggle |

## Decision

Adopt **Option A (Generated Finder Quick Action `.workflow` bundles)** for fliQ v1.0, implemented in `src/shell/macos.rs`.

Option A delivers reliable Finder integration with zero toolchain fragmentation, works for both CLI and packaged macOS distributions without requiring an Apple Developer account or App Sandbox entitlements, and maintains symmetric `fliq register` / `fliq unregister` behavior across Windows, Linux, and macOS.

## Consequences

### Positive
- macOS Finder integration ships inside the existing Rust binary with deterministic unit-testable plist/workflow generation.
- `fliq unregister` cleanly removes every bundle tagged with `FliqManaged`, leaving no orphaned system state or background processes.
- Works out of the box across local disks, external drives, and arbitrary user folders.

### Tradeoffs and Mitigations
- **Flat Quick Actions menu clutter:** Generating workflows for every supported target could crowd Finder's Quick Actions menu.
  - *Mitigation:* `fliq register` respects `config.formats` (editable in `config.toml` or `fliq-settings`), generating workflows only for the formats the user keeps enabled.
- **Static ordering and localization:** Because workflow titles and presence are baked into `Info.plist`, changing language or usage patterns does not mutate menus dynamically until re-registration.
  - *Mitigation:* Registration applies the active Fluent locale and `adaptive_ordering` weights at generation time, and `fliq-settings` exposes a one-click **Re-register menu** action (`reregister_menu`) alongside `fliq register`.
- **Heterogeneous multi-file selections:** Finder may offer a workflow based on declared UTIs when mixed files are selected.
  - *Mitigation:* `fliq` validates each input file's actual type before converting and skips or reports unsupported items without modifying originals.

## Revisit Criteria

Re-evaluate Option B (`FIFinderSync`) — either as an optional companion or replacement — if any of the following occur:

1. **Signed `.app` distribution:** fliQ begins shipping a signed, notarized macOS `.app` bundle (for example, packaging `fliq` and `fliq-settings` together) or targets the Mac App Store.
2. **macOS platform deprecation:** Apple deprecates or removes Automator `.workflow` Services / Quick Actions in a future macOS release.
3. **Sustained UX pressure:** User feedback demonstrates that flat Quick Actions menu organization or the lack of real-time heterogeneous multi-file intersection remains a primary usability blocker even with `config.formats` filtering.
