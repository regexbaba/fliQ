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
ARCH="${ARCH:-amd64}"
FLIQ_BIN="${FLIQ_BIN:-$REPO_ROOT/target/release/fliq}"
# Only include a GUI binary explicitly selected by the packager.
FLIQ_SETTINGS_BIN="${FLIQ_SETTINGS_BIN:-}"
if [[ -n "$FLIQ_SETTINGS_BIN" && ! -f "$FLIQ_SETTINGS_BIN" ]]; then
    echo "error: requested settings binary is missing" >&2
    exit 1
fi
[[ "$ARCH" =~ ^[a-zA-Z0-9_+-]+$ ]] || { echo "Invalid architecture" >&2; exit 1; }
OUT_DIR="${OUT_DIR:-$REPO_ROOT/dist}"
PACKAGE_FILE="$OUT_DIR/fliq_${VERSION}_${ARCH}.deb"

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "error: dpkg-deb is required to build a .deb package" >&2
    exit 1
fi

if [[ ! -f "$FLIQ_BIN" ]]; then
    echo "error: fliq binary not found at $FLIQ_BIN" >&2
    echo "hint: run 'cargo build --release --locked -p fliq --bin fliq' first" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
STAGE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/fliq-deb-stage.XXXXXX")"
trap 'rm -rf "$STAGE_DIR"' EXIT
chmod 0755 "$STAGE_DIR"

install -d -m 0755 \
    "$STAGE_DIR/DEBIAN" \
    "$STAGE_DIR/usr/bin" \
    "$STAGE_DIR/usr/share/applications" \
    "$STAGE_DIR/usr/share/pixmaps" \
    "$STAGE_DIR/usr/share/doc/fliq"

install -m 0755 "$FLIQ_BIN" "$STAGE_DIR/usr/bin/fliq"

DEPENDS="libc6, libgcc-s1"
if [[ -n "$FLIQ_SETTINGS_BIN" ]]; then
    DEPENDS+=", libgtk-3-0, libwebkit2gtk-4.1-0"
    install -m 0755 "$FLIQ_SETTINGS_BIN" "$STAGE_DIR/usr/bin/fliq-settings"
    install -m 0644 "$SCRIPT_DIR/fliq.desktop" "$STAGE_DIR/usr/share/applications/fliq.desktop"
fi
install -m 0644 "$REPO_ROOT/assets/icon.png" "$STAGE_DIR/usr/share/pixmaps/fliq.png"

for doc_file in README.md THIRD-PARTY-NOTICES.txt THIRD_PARTY_LICENSES.md; do
    if [[ -f "$REPO_ROOT/$doc_file" ]]; then
        install -m 0644 "$REPO_ROOT/$doc_file" "$STAGE_DIR/usr/share/doc/fliq/$doc_file"
    fi
done

cat > "$STAGE_DIR/usr/share/doc/fliq/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: fliQ
Upstream-Contact: fliQ contributors <https://github.com/regexbaba/fliQ>
Source: https://github.com/regexbaba/fliQ

Files: *
Copyright: 2026-2027 fliQ contributors
License: MIT

License: MIT
 Permission is hereby granted, free of charge, to any person obtaining a copy
 of this software and associated documentation files (the "Software"), to deal
 in the Software without restriction, including without limitation the rights
 to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 copies of the Software, and to permit persons to whom the Software is
 furnished to do so, subject to the following conditions:
 .
 The above copyright notice and this permission notice shall be included in all
 copies or substantial portions of the Software.
 .
 THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 SOFTWARE.
EOF
chmod 0644 "$STAGE_DIR/usr/share/doc/fliq/copyright"

INSTALLED_SIZE="$(du -sk "$STAGE_DIR/usr" | awk '{print $1}')"

cat > "$STAGE_DIR/DEBIAN/control" <<EOF
Package: fliq
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_SIZE}
Depends: $DEPENDS
Suggests: pandoc, libreoffice
Maintainer: fliQ contributors <regexbaba@users.noreply.github.com>
Homepage: https://github.com/regexbaba/fliQ
Description: Fast right-click file converter
 fliQ converts images, spreadsheets, and documents directly from your file
 manager context menu or command line without overwriting original files.
 .
 Run 'fliq register' in your user session to enable Nautilus, KDE Dolphin,
 or Nemo context-menu integration.
EOF
chmod 0644 "$STAGE_DIR/DEBIAN/control"

cat > "$STAGE_DIR/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e

if [ "$1" = "configure" ]; then
    cat <<'MSG'
fliQ has been installed.
To enable right-click context menus in Nautilus, KDE Dolphin, or Nemo,
run the following command as your regular user:

  fliq register

MSG
fi
EOF
chmod 0755 "$STAGE_DIR/DEBIAN/postinst"

cat > "$STAGE_DIR/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e

if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
    cat <<'MSG'
Note: per-user file manager context menus are stored in each user's home directory.
Run 'fliq unregister' as your regular user before removal to clean them up.
MSG
fi
EOF
chmod 0755 "$STAGE_DIR/DEBIAN/prerm"

dpkg-deb --build --root-owner-group "$STAGE_DIR" "$PACKAGE_FILE"
echo "Built Debian package: $PACKAGE_FILE"

if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$PACKAGE_FILE"
fi
