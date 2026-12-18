#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../../.." && pwd)"

read_cargo_version() {
    awk -F'"' '
        /^\[package\]/ { in_pkg = 1; next }
        /^\[/ { in_pkg = 0 }
        in_pkg && /^version[[:space:]]*=/ { print $2; exit }
    ' "$REPO_ROOT/Cargo.toml"
}

VERSION="${VERSION:-$(read_cargo_version)}"
VERSION="${VERSION#v}"
[[ "$VERSION" =~ ^[0-9][0-9A-Za-z.+~-]*$ ]] || { echo "Invalid package version" >&2; exit 1; }
ARCH="${ARCH:-x86_64}"
FLIQ_BIN="${FLIQ_BIN:-$REPO_ROOT/target/release/fliq}"
# Only include a GUI binary explicitly selected by the packager.
FLIQ_SETTINGS_BIN="${FLIQ_SETTINGS_BIN:-}"
if [[ -n "$FLIQ_SETTINGS_BIN" && ! -f "$FLIQ_SETTINGS_BIN" ]]; then
    echo "error: requested settings binary is missing" >&2
    exit 1
fi
[[ "$ARCH" =~ ^[a-zA-Z0-9_+-]+$ ]] || { echo "Invalid architecture" >&2; exit 1; }
APPIMAGETOOL="${APPIMAGETOOL:-appimagetool}"
OUT_DIR="${OUT_DIR:-$REPO_ROOT/dist}"
OUTPUT_IMAGE="$OUT_DIR/fliQ-${VERSION}-${ARCH}.AppImage"

if ! command -v "$APPIMAGETOOL" >/dev/null 2>&1; then
    echo "error: '$APPIMAGETOOL' not found in PATH" >&2
    echo "hint: install appimagetool or set APPIMAGETOOL=/path/to/appimagetool" >&2
    exit 1
fi

if [[ ! -f "$FLIQ_BIN" ]]; then
    echo "error: fliq binary not found at $FLIQ_BIN" >&2
    echo "hint: run 'cargo build --release --locked -p fliq --bin fliq' first" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
APPDIR="$(mktemp -d "$OUT_DIR/fliq-appdir.XXXXXXXX")"
trap 'rm -rf -- "$APPDIR"' EXIT
chmod 0755 "$APPDIR"
install -d -m 0755 \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/pixmaps"

install -m 0755 "$FLIQ_BIN" "$APPDIR/usr/bin/fliq"

if [[ -n "$FLIQ_SETTINGS_BIN" ]]; then
    install -m 0755 "$FLIQ_SETTINGS_BIN" "$APPDIR/usr/bin/fliq-settings"
    sed '/^TryExec=/d; s/^Exec=.*/Exec=fliq --settings/' \
        "$REPO_ROOT/packaging/linux/deb/fliq.desktop" > "$APPDIR/fliq.desktop"
else
    cat > "$APPDIR/fliq.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=fliQ
Exec=fliq --help
Icon=fliq
Terminal=true
NoDisplay=true
Categories=Utility;
EOF
fi

install -m 0755 "$SCRIPT_DIR/AppRun" "$APPDIR/AppRun"
install -m 0644 "$APPDIR/fliq.desktop" "$APPDIR/usr/share/applications/fliq.desktop"
install -m 0644 "$REPO_ROOT/assets/icon.png" "$APPDIR/fliq.png"
install -m 0644 "$REPO_ROOT/assets/icon.png" "$APPDIR/usr/share/pixmaps/fliq.png"
ln -sf "fliq.png" "$APPDIR/.DirIcon"

ARCH="$ARCH" "$APPIMAGETOOL" "$APPDIR" "$OUTPUT_IMAGE"
echo "Built AppImage: $OUTPUT_IMAGE"

if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$OUTPUT_IMAGE"
fi
